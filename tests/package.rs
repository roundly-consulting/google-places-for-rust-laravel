//! The crate follows the package rules.

const DIR: &str = env!("CARGO_MANIFEST_DIR");

#[test]
fn runtime_dependencies_follow_the_policy() {
    testing_for_rust_laravel::deps::assert_runtime_deps_allowed(DIR, &["async-trait", "rsa", "p384", "p521"]);
}

#[test]
fn the_manifest_keeps_the_package_rules() {
    testing_for_rust_laravel::manifest::assert_manifest_conforms(DIR);
}

#[test]
fn every_language_has_the_same_lines() {
    testing_for_rust_laravel::lang::assert_locales_match(DIR, &["en", "sk"]);
}

#[test]
fn the_manager_reaches_every_action() {
    testing_for_rust_laravel::api::assert_manager_reaches_every_action(DIR, 13);
}

#[test]
fn the_providers_it_builds_on_come_with_it() {
    // One `cargo add` is enough: both providers and their crates are re-exported.
    let _ = google_places_for_rust_laravel::GeolocationServiceProvider;
    let _ = google_places_for_rust_laravel::HttpClientRateLimitsServiceProvider;
    let _ = google_places_for_rust_laravel::geolocation::GeolocationServiceProvider;
    let _ = google_places_for_rust_laravel::rate_limits::HttpClientRateLimitsServiceProvider;
}
