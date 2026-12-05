//! The test application.

#![allow(dead_code)]

use geolocation_for_rust_laravel::GeolocationServiceProvider;
use google_places_for_rust_laravel::GooglePlacesServiceProvider;
use http_client_rate_limits_for_rust_laravel::HttpClientRateLimitsServiceProvider;
use laravel::Application;
use laravel::foundation::ApplicationBuilder;

/// The key every test uses, built at run time so no secret-looking literal sits in the source.
pub fn key() -> String {
    ["Google", "Api", "Key"].concat()
}

/// Settings every test starts from: a key, no rate limits, no retries.
pub fn quiet() -> Vec<(String, String)> {
    [
        ("GOOGLE_PLACES_API_KEY", key()),
        ("GOOGLE_PLACES_PLACES_RATELIMIT_ENABLED", "false".to_owned()),
        ("GOOGLE_PLACES_ROUTES_RATELIMIT_ENABLED", "false".to_owned()),
        ("GOOGLE_PLACES_GEOCODING_RATELIMIT_ENABLED", "false".to_owned()),
        ("GOOGLE_PLACES_RETRIES", "0".to_owned()),
        ("GOOGLE_PLACES_RETRY_DELAY", "0".to_owned()),
        ("GEOLOCATION_IPINFO_RATELIMIT_ENABLED", "false".to_owned()),
        ("GEOLOCATION_GOOGLE_RATELIMIT_ENABLED", "false".to_owned()),
        ("GEOLOCATION_IP2LOCATION_RATELIMIT_ENABLED", "false".to_owned()),
        ("GEOLOCATION_MAXMIND_WEB_RATELIMIT_ENABLED", "false".to_owned()),
    ]
    .into_iter()
    .map(|(name, value)| (name.to_owned(), value))
    .collect()
}

/// The package's test app builder (with geolocation), quiet.
pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(GeolocationServiceProvider);
            providers.add(GooglePlacesServiceProvider);
        })
        .with_envs(quiet())
}

/// The package's test app, quiet.
pub fn create() -> Application {
    configure().create()
}

/// The test app with extra settings (later ones win).
pub fn create_with(envs: &[(&str, &str)]) -> Application {
    configure()
        .with_envs(envs.iter().map(|(key, value)| ((*key).to_owned(), (*value).to_owned())))
        .create()
}

/// The test app with the rate limits provider and `envs`.
pub fn limited(envs: &[(&str, &str)]) -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(HttpClientRateLimitsServiceProvider);
            providers.add(GeolocationServiceProvider);
            providers.add(GooglePlacesServiceProvider);
        })
        .with_envs(quiet())
        .with_envs(envs.iter().map(|(key, value)| ((*key).to_owned(), (*value).to_owned())))
        .create()
}
