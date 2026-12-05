use crate::PlacesError;
use crate::actions::support;
use crate::data::{NearbySearchQuery, Place};
use crate::transport::{Client, ResponseCache, cached};

/// Searches places around a point (`POST /v1/places:searchNearby`).
#[derive(Debug, Clone, Copy, Default)]
pub struct NearbySearch;

impl NearbySearch {
    /// The action.
    pub fn new() -> Self {
        Self
    }

    /// The places Google found, in its order.
    ///
    /// # Errors
    ///
    /// Fails on a radius outside 0 to 50 000 m or a center that isn't finite, no key, a refusal
    /// or no answer, a malformed place, or a failing cache or events.
    pub async fn execute(&self, query: NearbySearchQuery) -> Result<Vec<Place>, PlacesError> {
        query.validate()?;
        query.location.ensure_finite()?;
        let client = Client::current()?;
        let body = query.to_body();
        let cache = ResponseCache::open(&client.config, "nearbySearch", &body, query.fresh)?;
        cached(
            cache,
            support::search(&client, "nearbySearch", "places:searchNearby", &body),
            |payload| support::places("nearbySearch", &payload),
        )
        .await
    }
}
