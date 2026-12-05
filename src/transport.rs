//! How every call reaches Google: the PHP twin's `Http::baseUrl(…)->timeout(…)->connectTimeout(…)
//! ->retry(retries + 1, delay, when: ConnectionException)` inside the surface's rate-limit slot,
//! with a timeout that covers the whole response and a bounded body; and the events, errors and
//! cache that wrap it.

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use http::HeaderMap;
use http_client_rate_limits_for_rust_laravel::{Limit, RateLimit, RateLimitError, rate_limits};
use laravel::cache::Repository;
use laravel::context::Context;
use laravel::http::client::{self, Error as ClientError, PendingRequest};
use serde_json::{Value, json};
use sha1::{Digest, Sha1};

use crate::config::{RateLimitSettings, Surface};
use crate::error::{ApiFailure, status_from};
use crate::{GooglePlacesConfig, PlacesError, PlacesRequestFailed, PlacesResponseReceived, php};

/// The largest JSON answer read. A Places answer is tens of kilobytes; a bigger body is refused
/// rather than buffered (the PHP twin reads any size).
pub(crate) const MAX_JSON_BYTES: usize = 4 * 1024 * 1024;

/// The largest photo read (Google serves at most 4800 × 4800 pixels).
pub(crate) const MAX_PHOTO_BYTES: usize = 32 * 1024 * 1024;

/// The longest cache lifetime used (a longer `GOOGLE_PLACES_CACHE_TTL` is capped).
const MAX_TTL: Duration = Duration::from_hours(100 * 365 * 24);

/// Google's answer: its status, headers and body, decoded when it is JSON (as PHP's
/// `$response->json()`, `None` otherwise).
#[derive(Debug, Clone)]
pub(crate) struct Reply {
    pub status: u16,
    pub headers: HeaderMap,
    pub body: Vec<u8>,
    pub json: Option<Value>,
}

impl Reply {
    /// A `2xx` status.
    pub fn successful(&self) -> bool {
        (200..300).contains(&self.status)
    }

    /// `$response->json($key)` for a top-level key: `None` when missing or `null`.
    pub fn json_at(&self, key: &str) -> Option<&Value> {
        self.json.as_ref().and_then(|json| match json {
            Value::Object(map) => map.get(key).filter(|value| !value.is_null()),
            _ => None,
        })
    }

    /// `$response->collect($key)`: the value at `key` as a list (`[]` when missing, `[$value]`
    /// for a scalar, an object's values).
    pub fn collect(&self, key: &str) -> Vec<Value> {
        self.json_at(key).map_or_else(Vec::new, php::items)
    }

    /// The body as text (invalid UTF-8 replaced).
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    /// Google's status in the body.
    pub fn google_status(&self) -> Option<String> {
        status_from(self.json.as_ref())
    }
}

/// Why one attempt got no answer.
enum Failure {
    /// No response (the PHP twin's `ConnectionException`): retried.
    Connection(String),
    /// A body over the cap: not retried, Google is unreachable all the same.
    TooLarge(String),
    /// The request itself is invalid (a broken URL, a stray request under a fake).
    Invalid(String),
}

/// One call: the settings and key it was made with, and when it started.
pub(crate) struct Client {
    pub config: GooglePlacesConfig,
    key: Option<String>,
}

impl Client {
    /// The running application's client. Fails outside an application.
    pub fn current() -> Result<Self, PlacesError> {
        if Context::current().is_none() {
            return Err(PlacesError::NoApplication);
        }
        let config = GooglePlacesConfig::current();
        let key = config.key().map(str::to_owned);
        Ok(Self { config, key })
    }

    /// The API key; [`PlacesError::MissingApiKey`] when none is set.
    pub fn key(&self) -> Result<&str, PlacesError> {
        self.key.as_deref().ok_or(PlacesError::MissingApiKey)
    }

    /// A request with the timeouts. Redirects are never followed: the key header would travel
    /// with them to whatever host the `Location` names (the photo download follows Google's
    /// redirect itself, without the key).
    pub fn base(&self, request: PendingRequest) -> PendingRequest {
        let connect = self.config.connect_timeout();
        request
            .timeout(self.config.timeout())
            .configure_transport(move |transport| {
                transport
                    .connect_timeout(connect)
                    .redirect(client::reqwest::redirect::Policy::none())
            })
    }

    /// `{host}/{path}` (the path encoded as Guzzle does), with `query` (`rawurlencode`d).
    pub fn url(&self, surface: Surface, path: &str, query: &[(&str, String)]) -> String {
        let url = format!(
            "{}/{}",
            self.config.host(surface),
            encode_path(path.trim_start_matches('/'))
        );
        if query.is_empty() {
            return url;
        }
        let query = query
            .iter()
            .map(|(name, value)| format!("{}={}", php::rawurlencode(name), php::rawurlencode(value)))
            .collect::<Vec<_>>()
            .join("&");
        format!("{url}?{query}")
    }

    /// Sends the request `build` makes (once per attempt) inside the endpoint's rate-limit slot.
    ///
    /// A connection failure, after the retries, dispatches [`PlacesRequestFailed`] and is
    /// [`PlacesError::Unreachable`]. Any status is returned as it is.
    pub async fn send(
        &self,
        endpoint: &str,
        cap: usize,
        build: impl Fn() -> PendingRequest + Send + Sync,
    ) -> Result<Reply, PlacesError> {
        // The rate limiter, the retries and the bounded read make a large future: boxed once
        // here, so no caller's future carries it.
        Box::pin(self.send_unboxed(endpoint, cap, build)).await
    }

    async fn send_unboxed(
        &self,
        endpoint: &str,
        cap: usize,
        build: impl Fn() -> PendingRequest + Send + Sync,
    ) -> Result<Reply, PlacesError> {
        let surface = Surface::for_endpoint(endpoint);
        let outcome = match self.config.rate_limits(surface) {
            Some(settings) => {
                let limiter = limiter(surface, &settings).await?;
                let outcome = limiter
                    .handle(self.attempt_all(&build, cap))
                    .await
                    .map_err(|error| rate_limit_error(surface, error))?;
                if let Ok(reply) = &outcome {
                    limiter
                        .adapt(&reply.headers)
                        .await
                        .map_err(|error| rate_limit_error(surface, error))?;
                }
                outcome
            }
            None => self.attempt_all(&build, cap).await,
        };
        match outcome {
            Ok(reply) => Ok(reply),
            Err(Failure::Connection(reason) | Failure::TooLarge(reason)) => {
                let error = PlacesError::unreachable(&reason);
                dispatch(PlacesRequestFailed {
                    endpoint: endpoint.to_owned(),
                    http_status: 0,
                    google_status: None,
                    message: error.to_string(),
                })
                .await?;
                Err(error)
            }
            Err(Failure::Invalid(reason)) => Err(PlacesError::framework(reason)),
        }
    }

    /// Sends one request with no retry and no rate limit (the health check's probes).
    pub async fn probe(&self, request: PendingRequest) -> Result<Reply, String> {
        match self.attempt(self.base(request), MAX_JSON_BYTES).await {
            Ok(reply) => Ok(reply),
            Err(Failure::Connection(reason) | Failure::TooLarge(reason) | Failure::Invalid(reason)) => Err(reason),
        }
    }

    /// Dispatches [`PlacesResponseReceived`] for `reply`.
    pub async fn received(&self, endpoint: &str, reply: &Reply, started: Instant) -> Result<(), PlacesError> {
        dispatch(PlacesResponseReceived {
            endpoint: endpoint.to_owned(),
            http_status: reply.status,
            google_status: reply.google_status(),
            duration_ms: Some(u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)),
        })
        .await
    }

    /// Reads Google's refusal, dispatches [`PlacesRequestFailed`] and returns the error.
    pub async fn failed(&self, endpoint: &str, reply: &Reply) -> PlacesError {
        let failure = ApiFailure::from_response(reply.status, &reply.text(), reply.json.as_ref(), self.key.as_deref());
        let event = PlacesRequestFailed {
            endpoint: endpoint.to_owned(),
            http_status: reply.status,
            google_status: failure.google_status.clone(),
            message: failure.google_error_message.clone().unwrap_or_default(),
        };
        match dispatch(event).await {
            Ok(()) => PlacesError::Api(Box::new(failure)),
            Err(error) => error,
        }
    }

    async fn attempt_all(
        &self,
        build: &(impl Fn() -> PendingRequest + Send + Sync),
        cap: usize,
    ) -> Result<Reply, Failure> {
        let attempts = self.config.attempts();
        let delay = self.config.retry_delay();
        let mut attempt = 1;
        loop {
            let outcome = self.attempt(self.base(build()), cap).await;
            if !matches!(outcome, Err(Failure::Connection(_))) || attempt >= attempts {
                return outcome;
            }
            attempt += 1;
            if !delay.is_zero() {
                tokio::time::sleep(delay).await;
            }
        }
    }

    async fn attempt(&self, request: PendingRequest, cap: usize) -> Result<Reply, Failure> {
        let url = request.url().map_or_else(|_| String::new(), |url| url.to_string());
        let timeout = self.config.timeout();
        let read = async {
            let response = request.stream().await.map_err(failure)?;
            let status = response.status().as_u16();
            let headers = response.headers().clone();
            let mut body = Vec::new();
            let mut chunks = response.chunks();
            while let Some(chunk) = chunks.next().await {
                let chunk = chunk.map_err(failure)?;
                if body.len() + chunk.len() > cap {
                    return Err(Failure::TooLarge(format!(
                        "the response from {} is larger than {cap} bytes",
                        strip_query(&url)
                    )));
                }
                body.extend_from_slice(&chunk);
            }
            let json = serde_json::from_slice(&body).ok();
            Ok(Reply {
                status,
                headers,
                body,
                json,
            })
        };
        match tokio::time::timeout(timeout, read).await {
            Ok(outcome) => outcome,
            Err(_) => Err(Failure::Connection(format!(
                "the HTTP request to {} timed out after {} seconds",
                strip_query(&url),
                timeout.as_secs()
            ))),
        }
    }
}

async fn limiter(surface: Surface, settings: &RateLimitSettings) -> Result<RateLimit, PlacesError> {
    let api = rate_limits().await.map_err(|_| {
        PlacesError::Framework(
            "Google Places rate limits need HttpClientRateLimitsServiceProvider: register it, or turn the limits off \
             (GOOGLE_PLACES_<SURFACE>_RATELIMIT_ENABLED=false)."
                .to_owned(),
        )
    })?;
    let mut limiter = api
        .make(Limit::new(settings.limit, settings.per))
        .by(format!("google-places:{}:{}", surface.as_str(), settings.owner))
        .adaptive(settings.adaptive);
    if let Some(wait) = settings.max_wait {
        limiter = limiter.max_wait(wait);
    }
    if let Some(jitter) = settings.jitter {
        limiter = limiter.jitter(jitter);
    }
    Ok(limiter)
}

fn rate_limit_error(surface: Surface, error: RateLimitError) -> PlacesError {
    match error {
        RateLimitError::RateLimitExceeded { delay_ms, .. } => PlacesError::RateLimitExceeded {
            surface: surface.as_str().to_owned(),
            retry_after_seconds: u64::try_from(delay_ms.max(0)).unwrap_or(0).div_ceil(1000),
        },
        other => PlacesError::RateLimits(other),
    }
}

async fn dispatch<E: Send + Sync + 'static>(event: E) -> Result<(), PlacesError> {
    laravel::event::dispatch(event).await.map_err(PlacesError::framework)
}

fn failure(error: ClientError) -> Failure {
    match error {
        ClientError::Invalid(error) => Failure::Invalid(error.to_string()),
        other => Failure::Connection(other.to_string()),
    }
}

fn strip_query(url: &str) -> &str {
    url.split_once('?').map_or(url, |(base, _)| base)
}

/// A resource name (`places/{id}/photos/{ref}`) as a URL path, without its leading and trailing
/// `/`. A `.` or `..` segment (raw or percent-encoded) is refused: the URL parser would collapse
/// it and send the keyed request to another path on the Google host.
pub(crate) fn resource_path(name: &str) -> Result<&str, PlacesError> {
    let path = name.trim_matches('/');
    for part in path.split('/') {
        segment(part)?;
    }
    Ok(path)
}

/// One path segment, refused when it is `.` or `..` (raw or percent-encoded).
pub(crate) fn segment(part: &str) -> Result<&str, PlacesError> {
    let decoded = part.replace("%2e", ".").replace("%2E", ".");
    if decoded == "." || decoded == ".." {
        return Err(PlacesError::InvalidArgument(format!(
            "The Google resource name [{part}] may not be a '.' or '..' path segment."
        )));
    }
    Ok(part)
}

/// A URL path as Guzzle's `Uri` filters it: every byte but letters, digits, `_-.~!$&'()*+,;=:@/`
/// and a `%` that starts an escape is percent-encoded.
pub(crate) fn encode_path(path: &str) -> String {
    let bytes = path.as_bytes();
    let mut out = String::with_capacity(path.len());
    for (index, &byte) in bytes.iter().enumerate() {
        let escape = byte == b'%'
            && bytes
                .get(index + 1..index + 3)
                .is_some_and(|hex| hex.iter().all(u8::is_ascii_hexdigit));
        if byte.is_ascii_alphanumeric() || b"_-.~!$&'()*+,;=:@/".contains(&byte) || escape {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// A `GET` to `url`.
pub(crate) fn get(url: &str) -> PendingRequest {
    client::get(url.to_owned())
}

/// A `POST` of `body` as JSON (PHP's `json_encode`) to `url`.
pub(crate) fn post(url: &str, body: &Value) -> PendingRequest {
    client::post(url.to_owned()).body(php::json_encode(body), "application/json")
}

/// The PHP twin's response cache: `google-places:{endpoint}:{sha1(json_encode(params))}`, the
/// payload wrapped as `{"payload": …}`.
pub(crate) struct ResponseCache {
    store: Option<Repository>,
    key: String,
    ttl: Duration,
    fresh: bool,
}

impl ResponseCache {
    /// The cache for one lookup; off when `GOOGLE_PLACES_CACHE` is.
    pub fn open(config: &GooglePlacesConfig, endpoint: &str, params: &Value, fresh: bool) -> Result<Self, PlacesError> {
        let key = cache_key(endpoint, params);
        if !config.cache_enabled {
            return Ok(Self {
                store: None,
                key,
                ttl: Duration::ZERO,
                fresh,
            });
        }
        let manager = laravel::cache::manager();
        let store = match config.cache_store() {
            Some(name) => manager.store(name),
            None => manager.default_store(),
        }
        .map_err(PlacesError::framework)?;
        Ok(Self {
            store: Some(store),
            key,
            ttl: config.cache_ttl().min(MAX_TTL),
            fresh,
        })
    }

    /// The cached payload: `Some(null)` or `Some(array)` on a hit; anything else is a miss.
    pub async fn get(&self) -> Result<Option<Value>, PlacesError> {
        let Some(store) = &self.store else {
            return Ok(None);
        };
        if self.fresh {
            return Ok(None);
        }
        let cached = store.get::<Value>(&self.key).await.map_err(PlacesError::framework)?;
        Ok(cached.and_then(|cached| match cached {
            Value::Object(mut map) => match map.remove("payload") {
                Some(payload @ (Value::Null | Value::Array(_) | Value::Object(_))) => Some(payload),
                _ => None,
            },
            _ => None,
        }))
    }

    /// Stores `payload`.
    pub async fn put(&self, payload: &Value) -> Result<(), PlacesError> {
        let Some(store) = &self.store else {
            return Ok(());
        };
        store
            .put(&self.key, json!({"payload": payload}), self.ttl)
            .await
            .map_err(PlacesError::framework)
    }
}

/// `google-places:{endpoint}:{sha1(json_encode($params))}`.
pub(crate) fn cache_key(endpoint: &str, params: &Value) -> String {
    let digest = Sha1::digest(php::json_encode(params).as_bytes());
    format!("google-places:{endpoint}:{}", hex::encode(digest))
}

/// The query parameters as the JSON object PHP's `json_encode` makes of them.
pub(crate) fn pairs_value(pairs: &[(&str, String)]) -> Value {
    Value::Object(
        pairs
            .iter()
            .map(|(name, value)| ((*name).to_owned(), Value::String(value.clone())))
            .collect(),
    )
}

/// Runs `fetch` through the cache: a hit decodes the cached payload, a miss (or `fresh`) fetches,
/// stores and decodes.
pub(crate) async fn cached<T>(
    cache: ResponseCache,
    fetch: impl Future<Output = Result<Value, PlacesError>>,
    decode: impl FnOnce(Value) -> Result<T, PlacesError>,
) -> Result<T, PlacesError> {
    if let Some(payload) = cache.get().await? {
        return decode(payload);
    }
    let payload = fetch.await?;
    cache.put(&payload).await?;
    decode(payload)
}
