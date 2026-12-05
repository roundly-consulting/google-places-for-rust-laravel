//! Retries, statuses that are never retried, the timeout over the whole body, the body cap,
//! the per-surface rate limits, the boot checks, and the key kept out of every output.

mod common;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use google_places_for_rust_laravel::actions::TextSearch;
use google_places_for_rust_laravel::data::{DetailsQuery, GeocodingQuery, PhotoQuery, TextSearchQuery};
use google_places_for_rust_laravel::{
    GooglePlacesConfig, GooglePlacesServiceProvider, PlacesError, PlacesRequestFailed, Surface, google_places,
};
use laravel::http::client::{self, Request};
use laravel::testing::prelude::*;
use package_toolkit_for_rust_laravel::retry_after::RetryAfter;
use serde_json::json;

fn retrying() -> Application {
    common::create_with(&[("GOOGLE_PLACES_RETRIES", "2")])
}

#[laravel::test(app = retrying)]
async fn only_a_lost_connection_is_retried(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let http = client::fake().with(
        "*",
        client::sequence()
            .push(client::failed_connection())
            .push(json!({"places": []}))
            .push(client::response().status(503).body("down"))
            .push(
                client::response()
                    .status(429)
                    .header("retry-after", "7")
                    .json(json!({"error": {"status": "RESOURCE_EXHAUSTED"}})),
            ),
    );
    let api = google_places().await?;
    assert_eq!(
        api.text_search(TextSearchQuery::new("x")).await?,
        [] as [google_places_for_rust_laravel::data::Place; 0]
    );
    let unavailable = api.text_search(TextSearchQuery::new("y")).await.unwrap_err();
    assert_eq!(unavailable.code(), 503);
    let limited = api.text_search(TextSearchQuery::new("z")).await.unwrap_err();
    assert!(limited.is_rate_limited(), "{limited}");
    assert_eq!(limited.retry_after(), None);
    http.assert_sent_count(4);
    Ok(())
}

/// A server that sends its headers, then stalls mid-body.
async fn stalling_server() -> std::net::SocketAddr {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            tokio::spawn(async move {
                let mut request = [0_u8; 4096];
                let _ = socket.read(&mut request).await;
                let head = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 100\r\n\r\n{";
                let _ = socket.write_all(head.as_bytes()).await;
                // Trickle a byte now and then so no per-chunk timeout fires.
                for _ in 0..30 {
                    tokio::time::sleep(Duration::from_millis(300)).await;
                    let _ = socket.write_all(b" ").await;
                }
            });
        }
    });
    address
}

#[laravel::test]
async fn the_timeout_covers_the_response_body() -> laravel::Result<()> {
    let address = stalling_server().await;
    let app = common::create_with(&[
        ("GOOGLE_PLACES_HOST", &format!("http://{address}/v1")),
        ("GOOGLE_PLACES_TIMEOUT", "1"),
    ]);
    app.scope(async || {
        let events = laravel::event::fake();
        let started = Instant::now();
        let error = google_places()
            .await?
            .text_search(TextSearchQuery::new("x"))
            .await
            .unwrap_err();
        assert!(started.elapsed() < Duration::from_secs(5), "{:?}", started.elapsed());
        assert!(error.is_unreachable(), "{error}");
        assert!(error.to_string().contains("timed out after 1 seconds"), "{error}");
        events.assert_dispatched_where::<PlacesRequestFailed>(|event| event.http_status == 0);
        Ok::<(), laravel::Error>(())
    })
    .await
}

#[laravel::test(app = retrying)]
async fn an_oversized_body_is_refused_not_buffered_or_retried(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let huge = format!("{{\"places\":[],\"pad\":\"{}\"}}", "x".repeat(5 * 1024 * 1024));
    let http = client::fake().with("*", client::response().body(huge));
    let error = google_places()
        .await?
        .text_search(TextSearchQuery::new("x"))
        .await
        .unwrap_err();
    assert!(error.is_unreachable(), "{error}");
    assert!(error.to_string().contains("larger than 4194304 bytes"), "{error}");
    http.assert_sent_count(1);
    Ok(())
}

fn limited() -> Application {
    common::limited(&[
        ("GOOGLE_PLACES_GEOCODING_RATELIMIT_ENABLED", "true"),
        ("GOOGLE_PLACES_GEOCODING_RATELIMIT", "1"),
        ("GOOGLE_PLACES_GEOCODING_RATELIMIT_PER", "minute"),
        ("GOOGLE_PLACES_GEOCODING_RATELIMIT_MAX_WAIT", "0"),
        ("GOOGLE_PLACES_GEOCODING_RATELIMIT_JITTER", "0"),
        ("GOOGLE_PLACES_RATELIMIT_OWNER", "tenant-1"),
    ])
}

#[laravel::test(app = limited)]
async fn a_spent_surface_budget_fails_fast_with_a_retry_hint(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let http = client::fake()
        .with("*/geocode/json*", json!({"status": "ZERO_RESULTS", "results": []}))
        .with("*", json!({"places": []}));
    let api = google_places().await?;
    assert_eq!(
        api.geocode_address(GeocodingQuery::new("a")).await?,
        [] as [google_places_for_rust_laravel::data::ReverseGeocodingResult; 0]
    );
    let error = api.geocode_address(GeocodingQuery::new("b")).await.unwrap_err();
    let PlacesError::RateLimitExceeded {
        surface,
        retry_after_seconds,
    } = &error
    else {
        panic!("{error}");
    };
    assert_eq!(surface, "geocoding");
    assert!((1..=60).contains(retry_after_seconds), "{error}");
    assert_eq!(error.retry_after(), Some(Duration::from_secs(*retry_after_seconds)));
    assert_eq!(error.code(), 429);
    assert!(error.is_rate_limited());
    // The Places surface keeps its own budget (off here).
    assert_eq!(
        api.text_search(TextSearchQuery::new("x")).await?,
        [] as [google_places_for_rust_laravel::data::Place; 0]
    );
    assert_eq!(
        api.text_search(TextSearchQuery::new("y")).await?,
        [] as [google_places_for_rust_laravel::data::Place; 0]
    );
    http.assert_sent_count(3);
    Ok(())
}

#[laravel::test]
async fn rate_limits_without_their_provider_stop_the_boot() {
    let error = common::configure()
        .with_envs([("GOOGLE_PLACES_PLACES_RATELIMIT_ENABLED", "true")])
        .create()
        .boot()
        .await
        .expect_err("booting should fail")
        .to_string();
    assert!(error.contains("HttpClientRateLimitsServiceProvider"), "{error}");
}

#[laravel::test]
async fn the_package_needs_the_geolocation_provider() {
    let error = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(GooglePlacesServiceProvider);
        })
        .with_envs(common::quiet())
        .create()
        .boot()
        .await
        .expect_err("booting should fail")
        .to_string();
    assert!(error.contains("GeolocationServiceProvider"), "{error}");
}

#[laravel::test]
async fn a_blank_field_mask_stops_the_boot() {
    let error = common::configure()
        .with_config(|config, _| {
            config.section_mut::<GooglePlacesConfig>().search_field_mask = "  ".to_owned();
        })
        .create()
        .boot()
        .await
        .expect_err("booting should fail")
        .to_string();
    assert!(error.contains("GOOGLE_PLACES_FIELD_MASK_SEARCH"), "{error}");
}

#[test]
#[should_panic(expected = "GOOGLE_PLACES_TIMEOUT")]
fn a_junk_setting_stops_the_app() {
    let _ = common::create_with(&[("GOOGLE_PLACES_TIMEOUT", "abc")]);
}

#[test]
fn the_settings_read_the_php_twins_environment() {
    let app = common::create_with(&[
        ("GOOGLE_PLACES_HOST", "https://proxy.test/places/v1/"),
        ("GOOGLE_ROUTES_HOST", " "),
        ("GOOGLE_PLACES_CACHE_STORE", " "),
        ("GOOGLE_PLACES_LOG_CHANNEL", "places"),
        ("GOOGLE_PLACES_RATELIMIT_OWNER", " "),
        ("GOOGLE_PLACES_ROUTES_RATELIMIT_ENABLED", "true"),
        ("GOOGLE_PLACES_ROUTES_RATELIMIT_MAX_WAIT", "1500"),
        ("GOOGLE_PLACES_ROUTES_RATELIMIT_JITTER", "20"),
        ("GOOGLE_PLACES_RETRIES", "3"),
        ("GOOGLE_PLACES_RETRY_DELAY", "250"),
    ]);
    let config = app.config().section::<GooglePlacesConfig>().clone();
    assert_eq!(config.host(Surface::Places), "https://proxy.test/places/v1");
    assert_eq!(config.host(Surface::Routes), "https://routes.googleapis.com");
    assert_eq!(config.host(Surface::Geocoding), "https://maps.googleapis.com/maps/api");
    assert_eq!(config.cache_store(), None);
    assert_eq!(config.cache_ttl(), Duration::from_hours(24));
    assert_eq!(config.log_channel(), Some("places"));
    assert_eq!(config.attempts(), 4);
    assert_eq!(config.retry_delay(), Duration::from_millis(250));
    assert_eq!(config.timeout(), Duration::from_secs(10));
    assert_eq!(config.connect_timeout(), Duration::from_secs(5));
    assert_eq!(config.max_pages(), 5);
    assert!(config.rate_limited());
    assert_eq!(config.rate_limits(Surface::Places), None);
    let routes = config.rate_limits(Surface::Routes).unwrap();
    assert_eq!(routes.owner, "app");
    assert_eq!(routes.limit, 600);
    assert_eq!(routes.max_wait, Some(Duration::from_millis(1500)));
    assert_eq!(routes.jitter, Some(Duration::from_millis(20)));
    assert_eq!(
        [Surface::Places, Surface::Routes, Surface::Geocoding].map(Surface::as_str),
        ["places", "routes", "geocoding"]
    );
    let debug = format!("{config:?}");
    assert!(!debug.contains(&common::key()), "{debug}");
}

#[laravel::test]
async fn without_a_key_every_call_fails_and_says_so() -> laravel::Result<()> {
    let app = common::create_with(&[("GOOGLE_PLACES_API_KEY", "  ")]);
    app.scope(async || {
        let http = client::fake();
        let api = google_places().await?;
        let error = api.details(DetailsQuery::new("p")).await.unwrap_err();
        assert!(matches!(error, PlacesError::MissingApiKey), "{error}");
        assert!(matches!(
            api.photo_url(PhotoQuery::new("x")),
            Err(PlacesError::MissingApiKey)
        ));
        assert!(matches!(api.check().await, Err(PlacesError::MissingApiKey)));
        http.assert_nothing_sent();
        Ok::<(), laravel::Error>(())
    })
    .await
}

#[tokio::test]
async fn outside_an_application_the_api_fails_cleanly() {
    assert!(google_places_for_rust_laravel::google_places().await.is_err());
    let error = TextSearch::new().execute(TextSearchQuery::new("x")).await.unwrap_err();
    assert!(matches!(error, PlacesError::NoApplication), "{error}");
    assert!(GooglePlacesConfig::current().key().is_none());
}

#[laravel::test(app = common::create)]
async fn a_refusal_never_carries_the_key(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let key = common::key();
    let _http = client::fake().with(
        "*",
        client::response()
            .status(403)
            .json(json!({"error": {"status": "PERMISSION_DENIED", "message": format!("The key {key} is denied.")}})),
    );
    let events = laravel::event::fake();
    let error = google_places()
        .await?
        .geocode_address(GeocodingQuery::new("x"))
        .await
        .unwrap_err();
    for shown in [error.to_string(), format!("{error:?}")] {
        assert!(!shown.contains(&key), "{shown}");
    }
    assert!(error.is_denied());
    assert_eq!(error.google_error_message(), Some("The key ********iKey is denied."));
    events.assert_dispatched_where::<PlacesRequestFailed>(|event| !event.message.contains(&key));
    Ok(())
}

/// Captures every log line written while it is the default subscriber.
#[derive(Clone, Default)]
struct Lines(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Lines {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Lines {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().unwrap()).into_owned()
    }
}

fn logged() -> Application {
    common::create_with(&[
        ("GOOGLE_PLACES_LOGGING", "true"),
        ("GOOGLE_PLACES_LOG_CHANNEL", "places"),
        ("GOOGLE_PLACES_MAX_PAGES", "1"),
    ])
}

#[laravel::test(app = logged)]
async fn logging_writes_one_line_per_call_without_the_key(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let lines = Lines::default();
    let writer = lines.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(move || writer.clone())
        .with_ansi(false)
        .with_max_level(tracing::Level::INFO)
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);
    let key = common::key();
    let _http = client::fake().with(
        "*",
        client::sequence()
            .push(json!({"places": [], "nextPageToken": "t2"}))
            .push(
                client::response()
                    .status(403)
                    .json(json!({"error": {"status": "PERMISSION_DENIED", "message": format!("bad {key}")}})),
            ),
    );
    let api = google_places().await?;
    assert_eq!(
        api.text_search_paginated(TextSearchQuery::new("x")).all().await?,
        [] as [google_places_for_rust_laravel::data::Place; 0]
    );
    assert!(api.text_search(TextSearchQuery::new("y")).await.is_err());
    let text = lines.text();
    assert!(text.contains("google-places request"), "{text}");
    assert!(text.contains("channel=\"places\""), "{text}");
    assert!(text.contains("google-places request failed"), "{text}");
    assert!(text.contains("max-pages cap"), "{text}");
    assert!(text.contains("PERMISSION_DENIED"), "{text}");
    assert!(!text.contains(&key), "{text}");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn logging_is_off_by_default(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let lines = Lines::default();
    let writer = lines.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(move || writer.clone())
        .with_max_level(tracing::Level::INFO)
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);
    let _http = client::fake().with("*", client::sequence().push(json!({})).push(500));
    let api = google_places().await?;
    api.text_search(TextSearchQuery::new("x")).await?;
    assert!(api.text_search(TextSearchQuery::new("y")).await.is_err());
    assert!(!lines.text().contains("google-places request"), "{}", lines.text());
    Ok(())
}

#[laravel::test(app = common::create)]
async fn requests_go_to_the_right_surface(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let http = client::fake().with("*", json!({"places": []}));
    let api = google_places().await?;
    let error = api.text_search(TextSearchQuery::new("x").take(1)).await;
    assert!(error.is_ok());
    http.assert_sent(|request: &Request| request.data()["pageSize"] == 1);
    Ok(())
}

/// A server that answers every request with `head` + `body` and hands each request's raw text
/// to `seen`.
async fn recording_server(head: String, body: &'static [u8], seen: Arc<Mutex<Vec<String>>>) -> std::net::SocketAddr {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let head = head.clone();
            let seen = seen.clone();
            tokio::spawn(async move {
                let mut request = [0_u8; 8192];
                let read = socket.read(&mut request).await.unwrap_or(0);
                seen.lock()
                    .unwrap()
                    .push(String::from_utf8_lossy(&request[..read]).to_lowercase());
                let _ = socket.write_all(head.as_bytes()).await;
                let _ = socket.write_all(body).await;
            });
        }
    });
    address
}

#[laravel::test]
async fn the_photo_redirect_is_followed_without_the_key() -> laravel::Result<()> {
    let image_seen = Arc::new(Mutex::new(Vec::new()));
    let image = recording_server(
        "HTTP/1.1 200 OK\r\nContent-Type: image/jpeg\r\nContent-Length: 15\r\nConnection: close\r\n\r\n".to_owned(),
        b"RAW-IMAGE-BYTES",
        image_seen.clone(),
    )
    .await;
    let places_seen = Arc::new(Mutex::new(Vec::new()));
    let places = recording_server(
        format!(
            "HTTP/1.1 302 Found\r\nLocation: http://{image}/p/abc\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        ),
        b"",
        places_seen.clone(),
    )
    .await;
    let app = common::create_with(&[("GOOGLE_PLACES_HOST", &format!("http://{places}/v1"))]);
    app.scope(async || {
        let bytes = google_places()
            .await?
            .photo_contents(PhotoQuery::new("places/p1/photos/abc"))
            .await?;
        assert_eq!(bytes, b"RAW-IMAGE-BYTES");
        Ok::<(), laravel::Error>(())
    })
    .await?;
    let places_seen = places_seen.lock().unwrap().clone();
    assert_eq!(places_seen.len(), 1);
    assert!(places_seen[0].contains("x-goog-api-key"), "{places_seen:?}");
    let image_seen = image_seen.lock().unwrap().clone();
    assert_eq!(image_seen.len(), 1, "{image_seen:?}");
    assert!(image_seen[0].starts_with("get /p/abc "), "{image_seen:?}");
    assert!(!image_seen[0].contains("x-goog-api-key"), "{image_seen:?}");
    assert!(!image_seen[0].contains(&common::key().to_lowercase()), "{image_seen:?}");
    Ok(())
}

#[laravel::test]
async fn a_json_endpoint_never_follows_a_redirect() -> laravel::Result<()> {
    let elsewhere_seen = Arc::new(Mutex::new(Vec::new()));
    let elsewhere = recording_server(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n"
            .to_owned(),
        b"{}",
        elsewhere_seen.clone(),
    )
    .await;
    let places = recording_server(
        format!(
            "HTTP/1.1 302 Found\r\nLocation: http://{elsewhere}/x\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        ),
        b"",
        Arc::new(Mutex::new(Vec::new())),
    )
    .await;
    let app = common::create_with(&[("GOOGLE_PLACES_HOST", &format!("http://{places}/v1"))]);
    app.scope(async || {
        let error = google_places()
            .await?
            .details(DetailsQuery::new("ChIJabc123"))
            .await
            .unwrap_err();
        assert!(
            matches!(&error, PlacesError::Api(failure) if failure.status == 302),
            "{error}"
        );
        Ok::<(), laravel::Error>(())
    })
    .await?;
    assert!(elsewhere_seen.lock().unwrap().is_empty());
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_dot_segment_is_refused_before_anything_is_sent(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let http = client::fake();
    let api = google_places().await?;
    for place in ["..", ".", "%2e%2E"] {
        let error = api.details(DetailsQuery::new(place)).await.unwrap_err();
        assert!(matches!(error, PlacesError::InvalidArgument(_)), "{error}");
    }
    let error = api
        .photo_contents(PhotoQuery::new("places/p1/photos/../../../x"))
        .await
        .unwrap_err();
    assert!(matches!(error, PlacesError::InvalidArgument(_)), "{error}");
    http.assert_sent_count(0);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_place_id_stays_one_path_segment(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let http = client::fake().with("*", json!({"id": "x"}));
    let _ = google_places().await?.details(DetailsQuery::new("a?b=c/d")).await;
    http.assert_sent(|request: &Request| {
        request
            .url()
            .starts_with("https://places.googleapis.com/v1/places/a%3Fb%3Dc%2Fd")
    });
    Ok(())
}

#[laravel::test(app = common::create)]
async fn an_error_body_keeps_at_most_8_kib(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let body = format!("{{\"pad\":\"{}\"}}", "é".repeat(10 * 1024));
    let _http = client::fake().with("*", client::response().status(500).body(body));
    let error = google_places()
        .await?
        .details(DetailsQuery::new("ChIJabc123"))
        .await
        .unwrap_err();
    let PlacesError::Api(failure) = &error else {
        panic!("{error}");
    };
    assert!(failure.body.len() <= 8 * 1024, "{}", failure.body.len());
    assert!(failure.body.len() > 8 * 1024 - 4, "{}", failure.body.len());
    assert!(error.to_string().len() < 8 * 1024 + 100);
    Ok(())
}

fn with_database() -> Application {
    common::create_with(&[("DB_CONNECTION", "sqlite"), ("DATABASE_URL", "sqlite::memory:")])
}

#[laravel::test(app = with_database)]
async fn the_events_fire_at_once_even_in_a_rolled_back_transaction(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let _http = client::fake().with("*", json!({"id": "x"}));
    let events = laravel::event::fake();
    let rolled_back: laravel::Result<()> = laravel::db::transaction(async |_tx| {
        google_places().await?.details(DetailsQuery::new("ChIJabc123")).await?;
        Err(laravel::Error::msg("host rollback"))
    })
    .await;
    assert_eq!(rolled_back.unwrap_err().to_string(), "host rollback");
    events.assert_dispatched::<google_places_for_rust_laravel::PlacesResponseReceived>();
    Ok(())
}
