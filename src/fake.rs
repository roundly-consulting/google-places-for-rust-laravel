//! The test double (the PHP twin's `GooglePlacesFake`): seeded answers, recorded calls and
//! assertions, with no request ever sent. It refuses the queries the real actions refuse (too many
//! types or region codes, a radius out of range, a coordinate that isn't finite) before recording.

use std::sync::{Arc, Mutex, MutexGuard};

use package_toolkit_for_rust_laravel::async_trait;

use crate::data::{
    ApiCheckResult, AutocompletePrediction, AutocompleteQuery, DetailsQuery, Distance, DistanceMatrix, DistanceQuery,
    DistanceResult, GeocodingQuery, KeyedUrl, Location, MatrixQuery, NearbySearchQuery, PhotoQuery, Place,
    ReverseGeocodingQuery, ReverseGeocodingResult, TextSearchQuery,
};
use crate::handles::{self, PendingMatrix, PendingPhoto, PlacesSession, SearchPaginator};
use crate::{GooglePlacesApi, PlacesError, TravelMode};

/// A [`GooglePlacesApi`] that answers from seeds and records every call.
///
/// ```
/// use google_places_for_rust_laravel::data::{Place, TextSearchQuery};
/// use google_places_for_rust_laravel::{GooglePlacesApi, GooglePlacesFake};
///
/// # laravel::testing::__run(async {
/// let fake = GooglePlacesFake::new();
/// fake.with_text_search(vec![Place::new("Café Roma")]);
///
/// let places = fake.text_search(TextSearchQuery::new("coffee")).await.unwrap();
///
/// assert_eq!(places[0].name, "Café Roma");
/// fake.assert_text_searched_with(|query| query.text_query == "coffee");
/// # });
/// ```
///
/// The handles it hands out ([`session`](GooglePlacesApi::session),
/// [`matrix`](GooglePlacesApi::matrix), [`photo`](GooglePlacesApi::photo)) are bound to it, with or
/// without an application. A clone shares the seeds and the recorded calls.
#[derive(Debug, Default, Clone)]
pub struct GooglePlacesFake {
    state: Arc<Mutex<State>>,
}

#[derive(Debug, Default)]
struct State {
    autocomplete: Vec<AutocompletePrediction>,
    details: Option<Place>,
    geocode: Vec<ReverseGeocodingResult>,
    geocode_address: Vec<ReverseGeocodingResult>,
    matrix: Option<DistanceMatrix>,
    text_search: Vec<Place>,
    nearby_search: Vec<Place>,
    find_place: Option<Place>,
    distance: Option<DistanceResult>,
    photo_url: Option<String>,
    photo: Vec<u8>,
    photo_uri: Option<String>,
    check: Option<Vec<ApiCheckResult>>,
    autocomplete_calls: Vec<AutocompleteQuery>,
    details_calls: Vec<DetailsQuery>,
    geocode_calls: Vec<ReverseGeocodingQuery>,
    geocode_address_calls: Vec<GeocodingQuery>,
    matrix_calls: Vec<MatrixQuery>,
    text_search_calls: Vec<TextSearchQuery>,
    nearby_search_calls: Vec<NearbySearchQuery>,
    find_place_calls: Vec<String>,
    distance_calls: Vec<DistanceQuery>,
    photo_calls: Vec<PhotoQuery>,
    check_calls: usize,
}

impl GooglePlacesFake {
    /// A fake with nothing seeded.
    pub fn new() -> Self {
        Self::default()
    }

    /// Swaps a new fake into `app` in place of the manager, and returns it.
    pub fn install(app: &laravel::Application) -> Arc<Self> {
        let fake = Arc::new(Self::new());
        app.swap_as(Arc::clone(&fake) as Arc<dyn GooglePlacesApi>);
        fake
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        // A panicking assertion poisons the lock; the recorded state is still sound.
        self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Answers autocomplete with `predictions`.
    pub fn with_autocomplete(&self, predictions: Vec<AutocompletePrediction>) -> &Self {
        self.lock().autocomplete = predictions;
        self
    }

    /// Answers details with `place`.
    pub fn with_details(&self, place: Option<Place>) -> &Self {
        self.lock().details = place;
        self
    }

    /// Answers reverse geocoding with `results`.
    pub fn with_geocode(&self, results: Vec<ReverseGeocodingResult>) -> &Self {
        self.lock().geocode = results;
        self
    }

    /// Answers address geocoding with `results`.
    pub fn with_geocode_address(&self, results: Vec<ReverseGeocodingResult>) -> &Self {
        self.lock().geocode_address = results;
        self
    }

    /// Answers matrices with `matrix`.
    pub fn with_matrix(&self, matrix: DistanceMatrix) -> &Self {
        self.lock().matrix = Some(matrix);
        self
    }

    /// Answers text searches (and their paginators) with `places`.
    pub fn with_text_search(&self, places: Vec<Place>) -> &Self {
        self.lock().text_search = places;
        self
    }

    /// Answers nearby searches (and their paginators) with `places`.
    pub fn with_nearby_search(&self, places: Vec<Place>) -> &Self {
        self.lock().nearby_search = places;
        self
    }

    /// Answers find-place with `place`.
    pub fn with_find_place(&self, place: Option<Place>) -> &Self {
        self.lock().find_place = place;
        self
    }

    /// Answers distances with `distance`.
    pub fn with_distance(&self, distance: DistanceResult) -> &Self {
        self.lock().distance = Some(distance);
        self
    }

    /// Answers photo URLs with `url`.
    pub fn with_photo_url(&self, url: impl Into<String>) -> &Self {
        self.lock().photo_url = Some(url.into());
        self
    }

    /// Answers photo downloads with `bytes`, and photo URIs with `uri` (a fake URI by default).
    pub fn with_photo(&self, bytes: impl Into<Vec<u8>>, uri: Option<String>) -> &Self {
        let mut state = self.lock();
        state.photo = bytes.into();
        state.photo_uri = uri;
        drop(state);
        self
    }

    /// Answers the health check with `results`.
    pub fn with_check(&self, results: Vec<ApiCheckResult>) -> &Self {
        self.lock().check = Some(results);
        self
    }

    /// The autocomplete calls made.
    pub fn autocompleted(&self) -> Vec<AutocompleteQuery> {
        self.lock().autocomplete_calls.clone()
    }

    /// The details calls made.
    pub fn details_requested(&self) -> Vec<DetailsQuery> {
        self.lock().details_calls.clone()
    }

    /// Asserts an autocomplete call was made.
    ///
    /// # Panics
    ///
    /// Panics when none was.
    #[track_caller]
    pub fn assert_autocompleted(&self) {
        self.assert_autocompleted_with(|_| true);
    }

    /// Asserts an autocomplete call matching `matches` was made.
    ///
    /// # Panics
    ///
    /// Panics when none was.
    #[track_caller]
    pub fn assert_autocompleted_with(&self, matches: impl Fn(&AutocompleteQuery) -> bool) {
        assert_called("autocomplete", &self.lock().autocomplete_calls, matches);
    }

    /// Asserts a details call was made, for `place` when given.
    ///
    /// # Panics
    ///
    /// Panics when none was.
    #[track_caller]
    pub fn assert_details_requested(&self, place: Option<&str>) {
        self.assert_details_requested_with(|query| place.is_none_or(|place| query.place == place));
    }

    /// Asserts a details call matching `matches` was made.
    ///
    /// # Panics
    ///
    /// Panics when none was.
    #[track_caller]
    pub fn assert_details_requested_with(&self, matches: impl Fn(&DetailsQuery) -> bool) {
        assert_called("details", &self.lock().details_calls, matches);
    }

    /// Asserts a reverse geocoding call was made.
    ///
    /// # Panics
    ///
    /// Panics when none was.
    #[track_caller]
    pub fn assert_geocoded(&self) {
        self.assert_geocoded_with(|_| true);
    }

    /// Asserts a reverse geocoding call matching `matches` was made.
    ///
    /// # Panics
    ///
    /// Panics when none was.
    #[track_caller]
    pub fn assert_geocoded_with(&self, matches: impl Fn(&ReverseGeocodingQuery) -> bool) {
        assert_called("geocode", &self.lock().geocode_calls, matches);
    }

    /// Asserts an address geocoding call was made, for `address` when given.
    ///
    /// # Panics
    ///
    /// Panics when none was.
    #[track_caller]
    pub fn assert_address_geocoded(&self, address: Option<&str>) {
        self.assert_address_geocoded_with(|query| address.is_none_or(|address| query.address == address));
    }

    /// Asserts an address geocoding call matching `matches` was made.
    ///
    /// # Panics
    ///
    /// Panics when none was.
    #[track_caller]
    pub fn assert_address_geocoded_with(&self, matches: impl Fn(&GeocodingQuery) -> bool) {
        assert_called("geocodeAddress", &self.lock().geocode_address_calls, matches);
    }

    /// Asserts a matrix was computed.
    ///
    /// # Panics
    ///
    /// Panics when none was.
    #[track_caller]
    pub fn assert_matrix_computed(&self) {
        self.assert_matrix_computed_with(|_| true);
    }

    /// Asserts a matrix matching `matches` was computed.
    ///
    /// # Panics
    ///
    /// Panics when none was.
    #[track_caller]
    pub fn assert_matrix_computed_with(&self, matches: impl Fn(&MatrixQuery) -> bool) {
        assert_called("computeMatrix", &self.lock().matrix_calls, matches);
    }

    /// Asserts a text search was made (paginated ones included).
    ///
    /// # Panics
    ///
    /// Panics when none was.
    #[track_caller]
    pub fn assert_text_searched(&self) {
        self.assert_text_searched_with(|_| true);
    }

    /// Asserts a text search matching `matches` was made.
    ///
    /// # Panics
    ///
    /// Panics when none was.
    #[track_caller]
    pub fn assert_text_searched_with(&self, matches: impl Fn(&TextSearchQuery) -> bool) {
        assert_called("textSearch", &self.lock().text_search_calls, matches);
    }

    /// Asserts a nearby search was made (paginated ones included).
    ///
    /// # Panics
    ///
    /// Panics when none was.
    #[track_caller]
    pub fn assert_nearby_searched(&self) {
        self.assert_nearby_searched_with(|_| true);
    }

    /// Asserts a nearby search matching `matches` was made.
    ///
    /// # Panics
    ///
    /// Panics when none was.
    #[track_caller]
    pub fn assert_nearby_searched_with(&self, matches: impl Fn(&NearbySearchQuery) -> bool) {
        assert_called("nearbySearch", &self.lock().nearby_search_calls, matches);
    }

    /// Asserts a find-place call was made.
    ///
    /// # Panics
    ///
    /// Panics when none was.
    #[track_caller]
    pub fn assert_find_place_requested(&self) {
        self.assert_find_place_requested_with(|_| true);
    }

    /// Asserts a find-place call whose text matches `matches` was made.
    ///
    /// # Panics
    ///
    /// Panics when none was.
    #[track_caller]
    pub fn assert_find_place_requested_with(&self, matches: impl Fn(&str) -> bool) {
        assert_called("findPlace", &self.lock().find_place_calls, |text: &String| {
            matches(text)
        });
    }

    /// Asserts a distance was requested.
    ///
    /// # Panics
    ///
    /// Panics when none was.
    #[track_caller]
    pub fn assert_distance_requested(&self) {
        self.assert_distance_requested_with(|_| true);
    }

    /// Asserts a distance matching `matches` was requested.
    ///
    /// # Panics
    ///
    /// Panics when none was.
    #[track_caller]
    pub fn assert_distance_requested_with(&self, matches: impl Fn(&DistanceQuery) -> bool) {
        assert_called("distance", &self.lock().distance_calls, matches);
    }

    /// Asserts a photo URI or download was requested, for `name` when given.
    ///
    /// # Panics
    ///
    /// Panics when none was.
    #[track_caller]
    pub fn assert_photo_requested(&self, name: Option<&str>) {
        self.assert_photo_requested_with(|query| name.is_none_or(|name| query.name == name));
    }

    /// Asserts a photo request matching `matches` was made.
    ///
    /// # Panics
    ///
    /// Panics when none was.
    #[track_caller]
    pub fn assert_photo_requested_with(&self, matches: impl Fn(&PhotoQuery) -> bool) {
        assert_called("photo", &self.lock().photo_calls, matches);
    }

    /// Asserts the health check ran.
    ///
    /// # Panics
    ///
    /// Panics when it didn't.
    #[track_caller]
    pub fn assert_checked(&self) {
        assert!(
            self.lock().check_calls > 0,
            "Expected a check call, but none were made."
        );
    }

    /// Asserts no autocomplete call was made.
    ///
    /// # Panics
    ///
    /// Panics when one was.
    #[track_caller]
    pub fn assert_nothing_autocompleted(&self) {
        assert!(
            self.lock().autocomplete_calls.is_empty(),
            "Expected no autocomplete calls."
        );
    }

    /// Asserts no reverse geocoding call was made.
    ///
    /// # Panics
    ///
    /// Panics when one was.
    #[track_caller]
    pub fn assert_nothing_geocoded(&self) {
        assert!(self.lock().geocode_calls.is_empty(), "Expected no geocode calls.");
    }

    /// Asserts no call was made at all.
    ///
    /// # Panics
    ///
    /// Panics when one was.
    #[track_caller]
    pub fn assert_nothing_requested(&self) {
        let state = self.lock();
        let calls = state.autocomplete_calls.len()
            + state.details_calls.len()
            + state.geocode_calls.len()
            + state.geocode_address_calls.len()
            + state.matrix_calls.len()
            + state.text_search_calls.len()
            + state.nearby_search_calls.len()
            + state.find_place_calls.len()
            + state.distance_calls.len()
            + state.photo_calls.len()
            + state.check_calls;
        drop(state);
        assert_eq!(calls, 0, "Expected no Google Places calls.");
    }
}

#[track_caller]
fn assert_called<T>(name: &str, calls: &[T], matches: impl Fn(&T) -> bool) {
    assert!(!calls.is_empty(), "Expected a {name} call, but none were made.");
    assert!(
        calls.iter().any(matches),
        "Expected a {name} call matching the callback, but none were made."
    );
}

#[async_trait]
impl GooglePlacesApi for GooglePlacesFake {
    fn session(&self, token: Option<String>) -> PlacesSession {
        PlacesSession::new(token).via(Arc::new(self.clone()))
    }

    fn matrix(&self, origins: Vec<Location>, destinations: Vec<Location>) -> PendingMatrix {
        PendingMatrix::new(origins, destinations).via(Arc::new(self.clone()))
    }

    fn photo(&self, query: PhotoQuery) -> PendingPhoto {
        PendingPhoto::new(query).via(Arc::new(self.clone()))
    }

    async fn details(&self, query: DetailsQuery) -> Result<Option<Place>, PlacesError> {
        let mut state = self.lock();
        state.details_calls.push(query);
        Ok(state.details.clone())
    }

    async fn autocomplete(&self, query: AutocompleteQuery) -> Result<Vec<AutocompletePrediction>, PlacesError> {
        query.validate()?;
        query.ensure_finite()?;
        let mut state = self.lock();
        state.autocomplete_calls.push(query);
        Ok(state.autocomplete.clone())
    }

    async fn geocode(&self, query: ReverseGeocodingQuery) -> Result<Vec<ReverseGeocodingResult>, PlacesError> {
        let mut state = self.lock();
        state.geocode_calls.push(query);
        Ok(state.geocode.clone())
    }

    async fn geocode_address(&self, query: GeocodingQuery) -> Result<Vec<ReverseGeocodingResult>, PlacesError> {
        let mut state = self.lock();
        state.geocode_address_calls.push(query);
        Ok(state.geocode_address.clone())
    }

    async fn text_search(&self, query: TextSearchQuery) -> Result<Vec<Place>, PlacesError> {
        handles::check_text(&query)?;
        let mut state = self.lock();
        state.text_search_calls.push(query);
        Ok(state.text_search.clone())
    }

    async fn nearby_search(&self, query: NearbySearchQuery) -> Result<Vec<Place>, PlacesError> {
        handles::check_nearby(&query)?;
        let mut state = self.lock();
        state.nearby_search_calls.push(query);
        Ok(state.nearby_search.clone())
    }

    fn text_search_paginated(&self, query: TextSearchQuery) -> SearchPaginator {
        // An invalid query isn't recorded; its paginator fails on the first page, as the real one.
        let mut state = self.lock();
        if handles::check_text(&query).is_ok() {
            state.text_search_calls.push(query.clone());
        }
        SearchPaginator::fake_text(query, state.text_search.clone())
    }

    fn nearby_search_paginated(&self, query: NearbySearchQuery) -> SearchPaginator {
        let mut state = self.lock();
        if handles::check_nearby(&query).is_ok() {
            state.nearby_search_calls.push(query.clone());
        }
        SearchPaginator::fake_nearby(query, state.nearby_search.clone())
    }

    async fn find_place(&self, text: &str, bias: Option<Location>) -> Result<Option<Place>, PlacesError> {
        bias.map(Location::ensure_finite).transpose()?;
        let mut state = self.lock();
        state.find_place_calls.push(text.to_owned());
        Ok(state.find_place.clone())
    }

    async fn distance(&self, query: DistanceQuery) -> Result<DistanceResult, PlacesError> {
        query.ensure_finite()?;
        let mut state = self.lock();
        state.distance_calls.push(query);
        Ok(state
            .distance
            .clone()
            .unwrap_or_else(|| DistanceResult::Single(Distance::new(0, 0, TravelMode::Driving))))
    }

    async fn compute_matrix(&self, query: MatrixQuery) -> Result<DistanceMatrix, PlacesError> {
        query.ensure_finite()?;
        let mut state = self.lock();
        let answer = state.matrix.clone().unwrap_or_else(|| {
            DistanceMatrix::empty(query.origins.len(), query.destinations.len(), TravelMode::Driving)
        });
        state.matrix_calls.push(query);
        Ok(answer)
    }

    async fn photo_uri(&self, query: PhotoQuery) -> Result<String, PlacesError> {
        let mut state = self.lock();
        let uri = state.photo_uri.clone().unwrap_or_else(|| {
            format!(
                "https://lh3.googleusercontent.com/fake/{}",
                query.name.trim_start_matches('/')
            )
        });
        state.photo_calls.push(query.uri_only());
        Ok(uri)
    }

    async fn photo_contents(&self, query: PhotoQuery) -> Result<Vec<u8>, PlacesError> {
        let mut state = self.lock();
        state.photo_calls.push(PhotoQuery {
            contents: true,
            ..query
        });
        Ok(state.photo.clone())
    }

    fn photo_url(&self, query: PhotoQuery) -> Result<KeyedUrl, PlacesError> {
        let url = self.lock().photo_url.clone().unwrap_or_else(|| {
            format!(
                "https://places.googleapis.com/v1/{}/media?maxWidthPx={}&maxHeightPx={}",
                query.name, query.max_width, query.max_height
            )
        });
        Ok(KeyedUrl::new(url, String::new()))
    }

    async fn check(&self) -> Result<Vec<ApiCheckResult>, PlacesError> {
        let mut state = self.lock();
        state.check_calls += 1;
        Ok(state.check.clone().unwrap_or_else(|| {
            ["Places API (New)", "Routes API", "Geocoding API"]
                .into_iter()
                .map(|api| ApiCheckResult::new(api, true, "Reachable and authorized."))
                .collect()
        }))
    }
}
