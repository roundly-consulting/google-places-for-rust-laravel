//! The crate's error: the PHP twin's `PlacesException` and `RateLimitExceededException`.
//!
//! The messages are the PHP twin's, word for word (pinned by the `errors.json` and
//! `requests.json` goldens), and every message is redacted when the error is made. They are
//! operator-facing, so they stay English.

use std::time::Duration;

use http_client_rate_limits_for_rust_laravel::RateLimitError;
use package_toolkit_for_rust_laravel::retry_after::RetryAfter;
use serde_json::Value;

use crate::redactor::redact;
use crate::{GooglePlacesConfig, php};

/// `google.rpc.ErrorInfo` reasons about the key or the project, never the request, whichever
/// status Google files them under.
const DENIED_REASONS: [&str; 10] = [
    "API_KEY_INVALID",
    "API_KEY_EXPIRED",
    "API_KEY_SERVICE_BLOCKED",
    "API_KEY_HTTP_REFERRER_BLOCKED",
    "API_KEY_IP_ADDRESS_BLOCKED",
    "API_KEY_ANDROID_APP_BLOCKED",
    "API_KEY_IOS_APP_BLOCKED",
    "SERVICE_DISABLED",
    "BILLING_DISABLED",
    "CONSUMER_INVALID",
];

/// Statuses that mean "check the key, billing, or the enabled APIs".
const DENIED_STATUSES: [&str; 4] = [
    "PERMISSION_DENIED",
    "UNAUTHENTICATED",
    "REQUEST_DENIED",
    "OVER_DAILY_LIMIT",
];

/// A Google API's refusal: the HTTP status, the body and what Google said about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiFailure {
    /// The HTTP status (a Geocoding refusal arrives with `200`).
    pub status: u16,
    /// The response body, redacted, cut to its first 8 KiB (on a character boundary).
    pub body: String,
    /// Google's status (`error.status`, the Routes API's `[0].error.status`, or the Geocoding
    /// API's top-level `status`).
    pub google_status: Option<String>,
    /// The `google.rpc.ErrorInfo` reason (`API_KEY_INVALID`, `SERVICE_DISABLED`, …).
    pub google_reason: Option<String>,
    /// Google's message (`error.message` or `error_message`), redacted.
    pub google_error_message: Option<String>,
}

impl ApiFailure {
    /// Reads a response the way the PHP twin's `PlacesException::fromResponse` does; `key` is
    /// masked out of the body and the message.
    pub(crate) fn from_response(status: u16, body: &str, json: Option<&Value>, key: Option<&str>) -> Self {
        let error = json.and_then(error_object);
        let message = error
            .and_then(|error| php::coalesce(error, "message"))
            .or_else(|| json.and_then(|json| top_level(json, "error_message")));
        Self {
            status,
            body: truncate(redact(body, key), MAX_BODY_BYTES),
            google_status: status_from(json),
            google_reason: error.and_then(reason_from),
            google_error_message: message.and_then(Value::as_str).map(|message| redact(message, key)),
        }
    }
}

/// The most of a refusal's body an error keeps.
const MAX_BODY_BYTES: usize = 8 * 1024;

/// `text` cut to at most `max` bytes, on a character boundary.
fn truncate(mut text: String, max: usize) -> String {
    if text.len() > max {
        let end = (0..=max).rev().find(|&end| text.is_char_boundary(end)).unwrap_or(0);
        text.truncate(end);
    }
    text
}

/// Google's status in a decoded body: `error.status` (or `[0].error.status`), else the
/// top-level `status`; a status that isn't a string is none.
pub(crate) fn status_from(json: Option<&Value>) -> Option<String> {
    let json = json?;
    error_object(json)
        .and_then(|error| php::coalesce(error, "status"))
        .or_else(|| top_level(json, "status"))
        .and_then(Value::as_str)
        .map(str::to_owned)
}

/// `$response->json($key)`: an object's key (a list or a scalar has none).
fn top_level<'a>(json: &'a Value, key: &str) -> Option<&'a Value> {
    match json {
        Value::Object(map) => map.get(key).filter(|value| !value.is_null()),
        _ => None,
    }
}

/// The `google.rpc.Status` object: `{"error": {…}}`, or the Routes API's `[{"error": {…}}]`.
fn error_object(json: &Value) -> Option<&Value> {
    let error = match json {
        Value::Array(items) => items.first().filter(|first| php::is_array(first))?.get("error"),
        Value::Object(map) => map.get("error"),
        _ => None,
    }?;
    php::is_array(error).then_some(error)
}

fn reason_from(error: &Value) -> Option<String> {
    php::items(php::coalesce(error, "details").filter(|details| php::is_array(details))?)
        .iter()
        .filter(|detail| php::is_array(detail))
        .filter(|detail| {
            php::coalesce(detail, "@type")
                .and_then(|kind| php::string_cast(kind).ok())
                .is_some_and(|kind| kind.ends_with("google.rpc.ErrorInfo"))
        })
        .find_map(|detail| {
            php::coalesce(detail, "reason")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
}

/// Everything that can go wrong calling Google.
#[derive(Debug, thiserror::Error, laravel::errors::Status)]
pub enum PlacesError {
    /// No API key is configured (`GOOGLE_PLACES_API_KEY`).
    #[error("Google Places API key is missing. Set GOOGLE_PLACES_API_KEY in your environment.")]
    #[status(500)]
    MissingApiKey,
    /// Google could not be reached at all (timeout, DNS failure, refused connection, a body over
    /// the size cap or past the timeout), after the retries.
    #[error("Could not reach the Google Places API: {reason}")]
    #[status(503)]
    Unreachable {
        /// Why, redacted.
        reason: String,
    },
    /// Google answered with a failure.
    #[error("Places API request failed. Response: {}", .0.body)]
    #[status(502)]
    Api(Box<ApiFailure>),
    /// An autocomplete query asks for more primary types than Google allows.
    #[error("A maximum of {max} primary types may be requested.")]
    #[status(422)]
    TooManyPrimaryTypes {
        /// The limit (5).
        max: usize,
    },
    /// An autocomplete query asks for more region codes than Google allows.
    #[error("A maximum of {max} region codes may be requested.")]
    #[status(422)]
    TooManyRegionCodes {
        /// The limit (15).
        max: usize,
    },
    /// A nearby search radius outside Google's range.
    #[error("The search radius must be between {min} and {max} meters.")]
    #[status(422)]
    InvalidRadius {
        /// The smallest radius (0).
        min: i64,
        /// The largest radius (50 000).
        max: i64,
    },
    /// The autocomplete session already resolved its place.
    #[error(
        "This autocomplete session has already been closed by a details() call. Start a new session with google_places().session()."
    )]
    #[status(409)]
    SessionFinished,
    /// A distance has no route.
    #[error("No route exists between origin {origin} and destination {destination} (condition: {}).", .condition.as_deref().unwrap_or("UNKNOWN"))]
    #[status(422)]
    RouteNotFound {
        /// The origin's index.
        origin: i64,
        /// The destination's index.
        destination: i64,
        /// The element's condition, if it had one.
        condition: Option<String>,
    },
    /// The client-side rate limit for a surface would wait past its max wait.
    #[error("Google Places rate limit for the [{surface}] surface exceeded. Retry in {retry_after_seconds} second(s).")]
    #[status(429)]
    RateLimitExceeded {
        /// `places`, `routes` or `geocoding`.
        surface: String,
        /// Seconds until a slot frees up (rounded up).
        retry_after_seconds: u64,
    },
    /// Google's answer has a shape the PHP twin fails on (a photo without a name, a list where a
    /// string belongs).
    #[error("The Google Places API answered with a malformed {endpoint} response: {reason}")]
    #[status(502)]
    MalformedResponse {
        /// The endpoint.
        endpoint: String,
        /// What was wrong.
        reason: String,
    },
    /// A value can't be sent (a coordinate that isn't a finite number).
    #[error("{0}")]
    #[status(422)]
    InvalidArgument(String),
    /// The rate limits failed (a store down, a listener failing, the provider missing).
    #[error(transparent)]
    #[status(500)]
    RateLimits(RateLimitError),
    /// Called outside a running application.
    #[error("The Google Places API needs a running application.")]
    #[status(500)]
    NoApplication,
    /// Laravel failed (the cache, the event dispatcher, storage, the HTTP client), redacted.
    #[error("{0}")]
    #[status(500)]
    Framework(String),
}

impl PlacesError {
    /// The PHP twin's exception code: the HTTP status of a refusal, `429` for the rate limit,
    /// `0` otherwise.
    pub fn code(&self) -> u16 {
        match self {
            Self::Api(failure) => failure.status,
            Self::RateLimitExceeded { .. } => 429,
            _ => 0,
        }
    }

    /// Google's status, when Google refused the request.
    pub fn google_status(&self) -> Option<&str> {
        self.failure().and_then(|failure| failure.google_status.as_deref())
    }

    /// The `google.rpc.ErrorInfo` reason, when Google gave one.
    pub fn google_reason(&self) -> Option<&str> {
        self.failure().and_then(|failure| failure.google_reason.as_deref())
    }

    /// Google's message, redacted, when Google gave one.
    pub fn google_error_message(&self) -> Option<&str> {
        self.failure()
            .and_then(|failure| failure.google_error_message.as_deref())
    }

    /// Google's (or the client-side limiter's) rate limit: back off.
    pub fn is_rate_limited(&self) -> bool {
        matches!(self, Self::RateLimitExceeded { .. })
            || matches!(self.google_status(), Some("RESOURCE_EXHAUSTED" | "OVER_QUERY_LIMIT"))
    }

    /// The key, billing, or the enabled APIs need attention.
    pub fn is_denied(&self) -> bool {
        self.google_status()
            .is_some_and(|status| DENIED_STATUSES.contains(&status))
            || self
                .google_reason()
                .is_some_and(|reason| DENIED_REASONS.contains(&reason))
    }

    /// Google could not be reached at all.
    pub fn is_unreachable(&self) -> bool {
        matches!(self, Self::Unreachable { .. })
    }

    /// The request itself is malformed (never a key problem filed under the same status).
    pub fn is_invalid_request(&self) -> bool {
        matches!(self.google_status(), Some("INVALID_ARGUMENT" | "INVALID_REQUEST")) && !self.is_denied()
    }

    /// The refusal, when Google refused.
    pub fn failure(&self) -> Option<&ApiFailure> {
        match self {
            Self::Api(failure) => Some(failure),
            _ => None,
        }
    }

    /// An unreachable Google: `reason` with the configured key (and any credential parameter)
    /// masked.
    pub(crate) fn unreachable(reason: &str) -> Self {
        Self::Unreachable {
            reason: redact(reason, configured_key().as_deref()),
        }
    }

    /// A Laravel failure, redacted.
    pub(crate) fn framework(error: impl std::fmt::Display) -> Self {
        Self::Framework(redact(&error.to_string(), configured_key().as_deref()))
    }

    /// A response the PHP twin fails to map.
    pub(crate) fn malformed(endpoint: &str, warning: php::Warning) -> Self {
        Self::MalformedResponse {
            endpoint: endpoint.to_owned(),
            reason: warning.0,
        }
    }
}

impl From<RateLimitError> for PlacesError {
    fn from(error: RateLimitError) -> Self {
        Self::RateLimits(error)
    }
}

impl RetryAfter for PlacesError {
    fn retry_after(&self) -> Option<Duration> {
        match self {
            Self::RateLimitExceeded {
                retry_after_seconds, ..
            } => Some(Duration::from_secs(*retry_after_seconds)),
            _ => None,
        }
    }
}

/// The configured key, when the application is running and one is set.
pub(crate) fn configured_key() -> Option<String> {
    GooglePlacesConfig::current().key().map(str::to_owned)
}
