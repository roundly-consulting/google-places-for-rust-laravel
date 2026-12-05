use crate::PlacesError;
use crate::actions::support;
use crate::data::{Place, TextSearchQuery};
use crate::transport::{Client, ResponseCache, cached};

/// Searches places by text (`POST /v1/places:searchText`), one page.
#[derive(Debug, Clone, Copy, Default)]
pub struct TextSearch;

impl TextSearch {
    /// The action.
    pub fn new() -> Self {
        Self
    }

    /// The places Google found, in its order.
    ///
    /// # Errors
    ///
    /// Fails on a rating or coordinate that isn't finite, no key, a refusal or no answer, a
    /// malformed place, or a failing cache or events.
    pub async fn execute(&self, query: TextSearchQuery) -> Result<Vec<Place>, PlacesError> {
        query.ensure_finite()?;
        let client = Client::current()?;
        let body = query.to_body();
        let cache = ResponseCache::open(&client.config, "textSearch", &body, query.fresh)?;
        cached(
            cache,
            support::search(&client, "textSearch", "places:searchText", &body),
            |payload| support::places("textSearch", &payload),
        )
        .await
    }
}
