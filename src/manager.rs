//! The contract's implementation: each method runs one action.

use package_toolkit_for_rust_laravel::async_trait;

use crate::actions::{
    Autocomplete, BuildPhotoUrl, CheckApis, ComputeMatrix, FetchDetails, FetchPhotoContents, FindPlace, GeocodeAddress,
    MeasureDistance, NearbySearch, ResolvePhotoUri, ReverseGeocode, TextSearch,
};
use crate::data::{
    ApiCheckResult, AutocompletePrediction, AutocompleteQuery, DetailsQuery, DistanceMatrix, DistanceQuery,
    DistanceResult, GeocodingQuery, KeyedUrl, Location, MatrixQuery, NearbySearchQuery, PhotoQuery, Place,
    ReverseGeocodingQuery, ReverseGeocodingResult, TextSearchQuery,
};
use crate::handles::SearchPaginator;
use crate::{GooglePlacesApi, GooglePlacesConfig, PlacesError};

/// The package's API, for dependency injection. The provider registers one as the
/// [`GooglePlacesApi`] instance.
#[derive(Debug, Clone, Copy, Default)]
pub struct GooglePlacesManager;

impl GooglePlacesManager {
    /// The manager.
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl GooglePlacesApi for GooglePlacesManager {
    async fn details(&self, query: DetailsQuery) -> Result<Option<Place>, PlacesError> {
        FetchDetails::new().execute(query).await
    }

    async fn autocomplete(&self, query: AutocompleteQuery) -> Result<Vec<AutocompletePrediction>, PlacesError> {
        Autocomplete::new().execute(query).await
    }

    async fn geocode(&self, query: ReverseGeocodingQuery) -> Result<Vec<ReverseGeocodingResult>, PlacesError> {
        ReverseGeocode::new().execute(query).await
    }

    async fn geocode_address(&self, query: GeocodingQuery) -> Result<Vec<ReverseGeocodingResult>, PlacesError> {
        GeocodeAddress::new().execute(query).await
    }

    async fn text_search(&self, query: TextSearchQuery) -> Result<Vec<Place>, PlacesError> {
        TextSearch::new().execute(query).await
    }

    async fn nearby_search(&self, query: NearbySearchQuery) -> Result<Vec<Place>, PlacesError> {
        NearbySearch::new().execute(query).await
    }

    fn text_search_paginated(&self, query: TextSearchQuery) -> SearchPaginator {
        SearchPaginator::text(query, GooglePlacesConfig::current().max_pages())
    }

    fn nearby_search_paginated(&self, query: NearbySearchQuery) -> SearchPaginator {
        SearchPaginator::nearby(query, GooglePlacesConfig::current().max_pages())
    }

    async fn find_place(&self, text: &str, bias: Option<Location>) -> Result<Option<Place>, PlacesError> {
        FindPlace::new().execute(text, bias).await
    }

    async fn distance(&self, query: DistanceQuery) -> Result<DistanceResult, PlacesError> {
        MeasureDistance::new().execute(query).await
    }

    async fn compute_matrix(&self, query: MatrixQuery) -> Result<DistanceMatrix, PlacesError> {
        ComputeMatrix::new().execute(query).await
    }

    async fn photo_uri(&self, query: PhotoQuery) -> Result<String, PlacesError> {
        ResolvePhotoUri::new().execute(query.uri_only()).await
    }

    async fn photo_contents(&self, query: PhotoQuery) -> Result<Vec<u8>, PlacesError> {
        FetchPhotoContents::new().execute(query).await
    }

    fn photo_url(&self, query: PhotoQuery) -> Result<KeyedUrl, PlacesError> {
        BuildPhotoUrl::new().execute(&query)
    }

    async fn check(&self) -> Result<Vec<ApiCheckResult>, PlacesError> {
        CheckApis::new().execute().await
    }
}
