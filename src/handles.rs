//! The fluent handles the API hands out: an autocomplete session, a pending matrix, a pending
//! photo and a search paginator. A handle bound to a client (as a
//! [`GooglePlacesFake`](crate::GooglePlacesFake) binds its own) calls that client; any other
//! resolves [`google_places()`](crate::google_places) per call, so a fake swapped into the
//! container sees every call they make.

use std::fmt;
use std::sync::Arc;

use futures_util::Stream;
use futures_util::stream::{self, StreamExt};
use laravel::time::Timestamp;

use crate::actions::FetchSearchPage;
use crate::data::{
    AutocompletePrediction, AutocompleteQuery, DetailsQuery, DistanceMatrix, Location, MatrixQuery, NearbySearchQuery,
    PhotoQuery, Place, SearchPage, TextSearchQuery,
};
use crate::{GooglePlacesApi, PlacesError, TravelMode};

/// The client a handle calls: the one it was bound to (the PHP twin's handles keep the client
/// that made them), else the container's.
#[derive(Clone, Default)]
struct Client(Option<Arc<dyn GooglePlacesApi>>);

impl Client {
    async fn get(&self) -> Result<Arc<dyn GooglePlacesApi>, PlacesError> {
        match &self.0 {
            Some(api) => Ok(Arc::clone(api)),
            None => Ok(crate::google_places().await.map_err(PlacesError::framework)?.into()),
        }
    }
}

impl fmt::Debug for Client {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(if self.0.is_some() { "Bound" } else { "Container" })
    }
}

impl PartialEq for Client {
    fn eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (None, None) => true,
            (Some(a), Some(b)) => std::ptr::addr_eq(Arc::as_ptr(a), Arc::as_ptr(b)),
            _ => false,
        }
    }
}

impl Eq for Client {}

/// An autocomplete session: its predictions and the one details lookup that closes it share a
/// token, so Google bills the session once. After that lookup the session is finished.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacesSession {
    token: String,
    finished: bool,
    client: Client,
}

impl PlacesSession {
    /// A session with `token`, or a new UUID.
    pub fn new(token: Option<String>) -> Self {
        Self {
            token: token.unwrap_or_else(|| laravel::str::uuid().to_string()),
            finished: false,
            client: Client::default(),
        }
    }

    /// Sends the session's calls to `api` instead of the container's client.
    #[must_use]
    pub fn via(mut self, api: Arc<dyn GooglePlacesApi>) -> Self {
        self.client = Client(Some(api));
        self
    }

    /// The session token.
    pub fn token(&self) -> &str {
        &self.token
    }

    /// Whether the details lookup closed the session.
    pub fn is_finished(&self) -> bool {
        self.finished
    }

    /// Predictions within the session.
    ///
    /// # Errors
    ///
    /// Fails with [`PlacesError::SessionFinished`] after the details lookup, and as
    /// [`autocomplete`](crate::GooglePlacesApi::autocomplete) does.
    pub async fn autocomplete(
        &self,
        query: impl Into<AutocompleteQuery> + Send,
    ) -> Result<Vec<AutocompletePrediction>, PlacesError> {
        self.guard()?;
        self.client
            .get()
            .await?
            .autocomplete(query.into().using_session_token(self.token.clone()))
            .await
    }

    /// The details lookup that closes the session.
    ///
    /// # Errors
    ///
    /// Fails with [`PlacesError::SessionFinished`] after an earlier details lookup, and as
    /// [`details`](crate::GooglePlacesApi::details) does (the session stays open then).
    pub async fn details(&mut self, query: impl Into<DetailsQuery> + Send) -> Result<Option<Place>, PlacesError> {
        self.guard()?;
        let place = self
            .client
            .get()
            .await?
            .details(query.into().session_token(self.token.clone()))
            .await?;
        self.finished = true;
        Ok(place)
    }

    fn guard(&self) -> Result<(), PlacesError> {
        if self.finished {
            Err(PlacesError::SessionFinished)
        } else {
            Ok(())
        }
    }
}

/// A distance matrix waiting for its travel mode.
#[derive(Debug, Clone, PartialEq)]
pub struct PendingMatrix {
    origins: Vec<Location>,
    destinations: Vec<Location>,
    departure_at: Option<Timestamp>,
    fresh: bool,
    client: Client,
}

impl PendingMatrix {
    /// Every origin to every destination.
    pub fn new(origins: Vec<Location>, destinations: Vec<Location>) -> Self {
        Self {
            origins,
            destinations,
            departure_at: None,
            fresh: false,
            client: Client::default(),
        }
    }

    /// Sends the matrix to `api` instead of the container's client.
    #[must_use]
    pub fn via(mut self, api: Arc<dyn GooglePlacesApi>) -> Self {
        self.client = Client(Some(api));
        self
    }

    /// Leaving at `departure_at`.
    #[must_use]
    pub fn departing_at(mut self, departure_at: Option<Timestamp>) -> Self {
        self.departure_at = departure_at;
        self
    }

    /// Skip the cache read.
    #[must_use]
    pub fn fresh(mut self, fresh: bool) -> Self {
        self.fresh = fresh;
        self
    }

    /// By car.
    ///
    /// # Errors
    ///
    /// Fails as [`compute_matrix`](crate::GooglePlacesApi::compute_matrix) does.
    pub async fn driving(self) -> Result<DistanceMatrix, PlacesError> {
        self.travelling_by(TravelMode::Driving).await
    }

    /// On foot.
    ///
    /// # Errors
    ///
    /// Fails as [`compute_matrix`](crate::GooglePlacesApi::compute_matrix) does.
    pub async fn walking(self) -> Result<DistanceMatrix, PlacesError> {
        self.travelling_by(TravelMode::Walking).await
    }

    /// By bicycle.
    ///
    /// # Errors
    ///
    /// Fails as [`compute_matrix`](crate::GooglePlacesApi::compute_matrix) does.
    pub async fn bicycling(self) -> Result<DistanceMatrix, PlacesError> {
        self.travelling_by(TravelMode::Bicycling).await
    }

    /// By public transport.
    ///
    /// # Errors
    ///
    /// Fails as [`compute_matrix`](crate::GooglePlacesApi::compute_matrix) does.
    pub async fn transit(self) -> Result<DistanceMatrix, PlacesError> {
        self.travelling_by(TravelMode::Transit).await
    }

    /// Travelling by `mode`.
    ///
    /// # Errors
    ///
    /// Fails as [`compute_matrix`](crate::GooglePlacesApi::compute_matrix) does.
    pub async fn travelling_by(self, mode: TravelMode) -> Result<DistanceMatrix, PlacesError> {
        let query = MatrixQuery::new(self.origins, self.destinations)
            .travelling_by(mode)
            .departing_at(self.departure_at)
            .fresh(self.fresh);
        self.client.get().await?.compute_matrix(query).await
    }
}

/// A photo, ready to resolve, download or store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingPhoto {
    query: PhotoQuery,
    client: Client,
}

impl PendingPhoto {
    /// The photo `query` asks for.
    pub fn new(query: PhotoQuery) -> Self {
        Self {
            query,
            client: Client::default(),
        }
    }

    /// Sends the photo's calls to `api` instead of the container's client.
    #[must_use]
    pub fn via(mut self, api: Arc<dyn GooglePlacesApi>) -> Self {
        self.client = Client(Some(api));
        self
    }

    /// The short-lived, key-free URI.
    ///
    /// # Errors
    ///
    /// Fails as [`photo_uri`](crate::GooglePlacesApi::photo_uri) does.
    pub async fn url(&self) -> Result<String, PlacesError> {
        self.client.get().await?.photo_uri(self.query.clone()).await
    }

    /// The image bytes.
    ///
    /// # Errors
    ///
    /// Fails as [`photo_contents`](crate::GooglePlacesApi::photo_contents) does.
    pub async fn contents(&self) -> Result<Vec<u8>, PlacesError> {
        self.client.get().await?.photo_contents(self.query.clone()).await
    }

    /// Downloads the image to `path` on the storage disk `disk`, and returns the path.
    ///
    /// # Errors
    ///
    /// Fails as [`contents`](Self::contents) does, or when the disk is unknown or can't write.
    pub async fn save(&self, disk: &str, path: &str) -> Result<String, PlacesError> {
        let contents = self.contents().await?;
        laravel::storage::disk(disk)
            .map_err(PlacesError::framework)?
            .put(path, contents)
            .await
            .map_err(PlacesError::framework)?;
        Ok(path.to_owned())
    }
}

/// Where a paginator's pages come from.
#[derive(Debug, Clone, PartialEq)]
enum Source {
    Text(Box<TextSearchQuery>),
    Nearby(NearbySearchQuery),
    Fixed(Vec<Place>),
    /// A fake's page, behind the same checks the real search makes.
    FakeText(Box<TextSearchQuery>, Vec<Place>),
    FakeNearby(Box<NearbySearchQuery>, Vec<Place>),
}

/// The checks a text search makes before it reaches Google.
pub(crate) fn check_text(query: &TextSearchQuery) -> Result<(), PlacesError> {
    query.ensure_finite()
}

/// The checks a nearby search makes before it reaches Google.
pub(crate) fn check_nearby(query: &NearbySearchQuery) -> Result<(), PlacesError> {
    query.validate()?;
    query.location.ensure_finite().map(drop)
}

/// Follows a search's `nextPageToken` up to `GOOGLE_PLACES_MAX_PAGES` pages; stopping at the
/// cap with pages left logs a warning. A nearby search has one page.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchPaginator {
    source: Source,
    max_pages: u32,
    token: Option<String>,
    fetched: u32,
    done: bool,
}

impl SearchPaginator {
    /// Pages of a text search.
    pub fn text(query: TextSearchQuery, max_pages: u32) -> Self {
        Self::from_source(Source::Text(Box::new(query)), max_pages)
    }

    /// The page of a nearby search.
    pub fn nearby(query: NearbySearchQuery, max_pages: u32) -> Self {
        Self::from_source(Source::Nearby(query), max_pages)
    }

    /// One fixed page (what the fake hands out).
    pub fn fixed(places: Vec<Place>) -> Self {
        Self::from_source(Source::Fixed(places), 1)
    }

    /// The fake's text search page: `places`, once `query` passes the real search's checks.
    pub(crate) fn fake_text(query: TextSearchQuery, places: Vec<Place>) -> Self {
        Self::from_source(Source::FakeText(Box::new(query), places), 1)
    }

    /// The fake's nearby search page: `places`, once `query` passes the real search's checks.
    pub(crate) fn fake_nearby(query: NearbySearchQuery, places: Vec<Place>) -> Self {
        Self::from_source(Source::FakeNearby(Box::new(query), places), 1)
    }

    fn from_source(source: Source, max_pages: u32) -> Self {
        Self {
            source,
            max_pages: max_pages.max(1),
            token: None,
            fetched: 0,
            done: false,
        }
    }

    /// The next page, or `None` when there is none.
    ///
    /// # Errors
    ///
    /// Fails as a [`text_search`](crate::GooglePlacesApi::text_search) does; the paginator stops.
    pub async fn next_page(&mut self) -> Result<Option<Vec<Place>>, PlacesError> {
        if self.done {
            return Ok(None);
        }
        let page = match self.fetch().await {
            Ok(page) => page,
            Err(error) => {
                self.done = true;
                return Err(error);
            }
        };
        self.fetched += 1;
        let more = page.has_more();
        self.token = page.next_page_token;
        if !more {
            self.done = true;
        } else if self.fetched >= self.max_pages {
            tracing::warn!(
                target: "google_places",
                endpoint = self.endpoint(),
                max_pages = self.max_pages,
                "google-places: pagination stopped at the configured max-pages cap."
            );
            self.done = true;
        }
        Ok(Some(page.places))
    }

    /// Every page, lazily.
    pub fn pages(self) -> impl Stream<Item = Result<Vec<Place>, PlacesError>> {
        stream::unfold(self, |mut paginator| async move {
            match paginator.next_page().await {
                Ok(Some(page)) => Some((Ok(page), paginator)),
                Ok(None) => None,
                Err(error) => Some((Err(error), paginator)),
            }
        })
    }

    /// Every place across the pages, lazily.
    pub fn cursor(self) -> impl Stream<Item = Result<Place, PlacesError>> {
        self.pages().flat_map(|page| {
            let items: Vec<Result<Place, PlacesError>> = match page {
                Ok(places) => places.into_iter().map(Ok).collect(),
                Err(error) => vec![Err(error)],
            };
            stream::iter(items)
        })
    }

    /// Every place across the pages.
    ///
    /// # Errors
    ///
    /// Fails as [`next_page`](Self::next_page) does.
    pub async fn all(mut self) -> Result<Vec<Place>, PlacesError> {
        let mut places = Vec::new();
        while let Some(page) = self.next_page().await? {
            places.extend(page);
        }
        Ok(places)
    }

    fn endpoint(&self) -> &'static str {
        match self.source {
            Source::Text(_) | Source::FakeText(..) => "textSearch",
            Source::Nearby(_) | Source::FakeNearby(..) => "nearbySearch",
            Source::Fixed(_) => "search",
        }
    }

    async fn fetch(&self) -> Result<SearchPage, PlacesError> {
        match &self.source {
            Source::Text(query) => {
                check_text(query)?;
                let query = match &self.token {
                    Some(token) => (**query).clone().with_page_token(token.clone()),
                    None => (**query).clone(),
                };
                FetchSearchPage
                    .execute("textSearch", "places:searchText", &query.to_body(), true)
                    .await
            }
            Source::Nearby(query) => {
                check_nearby(query)?;
                FetchSearchPage
                    .execute("nearbySearch", "places:searchNearby", &query.to_body(), false)
                    .await
            }
            Source::Fixed(places) => Ok(fixed_page(places)),
            Source::FakeText(query, places) => check_text(query).map(|()| fixed_page(places)),
            Source::FakeNearby(query, places) => check_nearby(query).map(|()| fixed_page(places)),
        }
    }
}

fn fixed_page(places: &[Place]) -> SearchPage {
    SearchPage {
        places: places.to_vec(),
        next_page_token: None,
    }
}
