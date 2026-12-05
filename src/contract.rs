//! The package's API (the PHP twin's `PlacesClient` contract and `GooglePlaces` facade).

use package_toolkit_for_rust_laravel::async_trait;

use crate::PlacesError;
use crate::data::{
    ApiCheckResult, AutocompletePrediction, AutocompleteQuery, DetailsQuery, DistanceMatrix, DistanceQuery,
    DistanceResult, GeocodingQuery, KeyedUrl, Location, MatrixQuery, NearbySearchQuery, PhotoQuery, Place,
    ReverseGeocodingQuery, ReverseGeocodingResult, TextSearchQuery,
};
use crate::handles::{PendingMatrix, PendingPhoto, PlacesSession, SearchPaginator};

/// Google Places (New), Routes and Geocoding, as the container serves them: the
/// [`GooglePlacesManager`](crate::GooglePlacesManager), or a
/// [`GooglePlacesFake`](crate::GooglePlacesFake) in tests.
///
/// Every method that reaches Google fails with [`PlacesError`]: no key, Google refusing
/// (classified by [`is_denied`](PlacesError::is_denied),
/// [`is_rate_limited`](PlacesError::is_rate_limited), …), Google unreachable after the retries,
/// the client-side rate limit's wait running out, a malformed answer, or Laravel failing.
#[async_trait]
pub trait GooglePlacesApi: Send + Sync {
    /// A place's details; `None` when Google knows no such place (cached too).
    async fn details(&self, query: DetailsQuery) -> Result<Option<Place>, PlacesError>;

    /// Predictions for typed text. Never cached.
    async fn autocomplete(&self, query: AutocompleteQuery) -> Result<Vec<AutocompletePrediction>, PlacesError>;

    /// Addresses at a point.
    async fn geocode(&self, query: ReverseGeocodingQuery) -> Result<Vec<ReverseGeocodingResult>, PlacesError>;

    /// Places matching an address.
    async fn geocode_address(&self, query: GeocodingQuery) -> Result<Vec<ReverseGeocodingResult>, PlacesError>;

    /// One page of a text search.
    async fn text_search(&self, query: TextSearchQuery) -> Result<Vec<Place>, PlacesError>;

    /// A nearby search.
    async fn nearby_search(&self, query: NearbySearchQuery) -> Result<Vec<Place>, PlacesError>;

    /// Every page of a text search, up to `GOOGLE_PLACES_MAX_PAGES`.
    fn text_search_paginated(&self, query: TextSearchQuery) -> SearchPaginator;

    /// A nearby search as a paginator (it has one page).
    fn nearby_search_paginated(&self, query: NearbySearchQuery) -> SearchPaginator;

    /// The best match for `text`, biased to 5 km around `bias`.
    async fn find_place(&self, text: &str, bias: Option<Location>) -> Result<Option<Place>, PlacesError>;

    /// The travel distance to one destination, or to each of several.
    async fn distance(&self, query: DistanceQuery) -> Result<DistanceResult, PlacesError>;

    /// The travel distance between every origin and destination.
    async fn compute_matrix(&self, query: MatrixQuery) -> Result<DistanceMatrix, PlacesError>;

    /// A photo's short-lived, key-free URI (empty when Google sent none).
    async fn photo_uri(&self, query: PhotoQuery) -> Result<String, PlacesError>;

    /// A photo's bytes.
    async fn photo_contents(&self, query: PhotoQuery) -> Result<Vec<u8>, PlacesError>;

    /// A photo's media URL with the key in it (server-side use only).
    fn photo_url(&self, query: PhotoQuery) -> Result<KeyedUrl, PlacesError>;

    /// Whether each API is reachable and the key allowed on it.
    async fn check(&self) -> Result<Vec<ApiCheckResult>, PlacesError>;

    /// An autocomplete session with `token`, or a new one.
    fn session(&self, token: Option<String>) -> PlacesSession {
        PlacesSession::new(token)
    }

    /// A matrix from every origin to every destination, waiting for its travel mode.
    fn matrix(&self, origins: Vec<Location>, destinations: Vec<Location>) -> PendingMatrix {
        PendingMatrix::new(origins, destinations)
    }

    /// A photo, ready to resolve, download or store.
    fn photo(&self, query: PhotoQuery) -> PendingPhoto {
        PendingPhoto::new(query)
    }
}
