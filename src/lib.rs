//! Google Places for Laravel Rust: place details, autocomplete sessions, text and nearby search
//! with pagination, forward and reverse geocoding, travel distances and distance matrices, and
//! place photos, over the Places API (New), the Routes API and the Geocoding API, with
//! per-surface rate limits, an opt-in response cache, events, a health check, validation rules
//! and a `google_places` geolocation provider.
//!
//! The public API comes in three layers that run the same code:
//!
//! - [`google_places()`]: the facade stand-in, resolving the [`GooglePlacesApi`] contract
//!   from the container (a test swaps in [`GooglePlacesFake`]);
//! - [`GooglePlacesManager`]: the contract's implementation, for dependency injection;
//! - [`actions`]: the use cases themselves.
//!
//! Register [`GooglePlacesServiceProvider`] after the providers it builds on (both re-exported
//! here, so this crate is the only dependency a host adds):
//!
//! ```ignore
//! use google_places_for_rust_laravel::{
//!     GeolocationServiceProvider, GooglePlacesServiceProvider, HttpClientRateLimitsServiceProvider,
//! };
//!
//! Application::configure().with_providers(|providers| {
//!     providers.add(HttpClientRateLimitsServiceProvider);
//!     providers.add(GeolocationServiceProvider);
//!     providers.add(GooglePlacesServiceProvider);
//! });
//! ```
//!
//! Every request, cache key and mapped result is the PHP twin's, byte for byte. The API key
//! never reaches an error, an event, a log line or a `Debug` output.

use laravel::container::Inject;

pub mod actions;
mod commands;
mod config;
mod contract;
pub mod data;
mod enums;
mod error;
mod events;
mod fake;
mod geolocation_driver;
#[cfg(test)]
mod golden;
mod handles;
mod listeners;
mod manager;
mod php;
mod provider;
mod redactor;
mod rules;
mod transport;

pub use config::{GooglePlacesConfig, RateLimitSettings, Surface};
pub use contract::GooglePlacesApi;
pub use enums::{TravelMode, UnknownTravelMode};
/// Re-exported for the enums' `label()` and `options()`, so hosts need no enums line.
pub use enums_for_rust_laravel::Helpers;
pub use error::{ApiFailure, PlacesError};
pub use events::{PlacesRequestFailed, PlacesResponseReceived};
pub use fake::GooglePlacesFake;
pub use geolocation_driver::{DRIVER, GooglePlacesDriver};
/// The geolocation crate this one builds on (its provider must be registered).
pub use geolocation_for_rust_laravel as geolocation;
pub use geolocation_for_rust_laravel::GeolocationServiceProvider;
pub use handles::{PendingMatrix, PendingPhoto, PlacesSession, SearchPaginator};
/// The rate limits crate this one builds on (its provider is needed while the limits are on).
pub use http_client_rate_limits_for_rust_laravel as rate_limits;
pub use http_client_rate_limits_for_rust_laravel::HttpClientRateLimitsServiceProvider;
pub use manager::GooglePlacesManager;
pub use provider::GooglePlacesServiceProvider;
pub use redactor::{mask, redact};
pub use rules::{ValidCoordinates, ValidPlaceId};

/// The translation namespace: `google-places::validation.place_id`.
pub const NAMESPACE: &str = "google-places";

/// The package's API, as registered in the container: the manager, or a fake in tests.
///
/// # Errors
///
/// The toolkit's [`NoApplication`](package_toolkit_for_rust_laravel::app::NoApplication)
/// outside a running application (never a panic), or the container's error when the provider
/// isn't registered.
pub async fn google_places() -> laravel::Result<Inject<dyn GooglePlacesApi>> {
    package_toolkit_for_rust_laravel::app::resolve::<dyn GooglePlacesApi>().await
}

/// The cache key the PHP twin stores an answer under: `google-places:{endpoint}:{sha1}` of the
/// request parameters. Use it to forget one cached answer.
///
/// ```
/// use google_places_for_rust_laravel::cache_key;
/// use google_places_for_rust_laravel::data::TextSearchQuery;
///
/// let key = cache_key("textSearch", &TextSearchQuery::new("museums").to_body());
/// assert!(key.starts_with("google-places:textSearch:"));
/// ```
pub fn cache_key(endpoint: &str, params: &serde_json::Value) -> String {
    transport::cache_key(endpoint, params)
}
