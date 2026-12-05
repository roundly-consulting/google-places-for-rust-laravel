use std::time::Instant;

use crate::config::{FieldMask, Surface};
use crate::data::{DistanceMatrix, MatrixQuery};
use crate::transport::{self, Client, ResponseCache, cached};
use crate::{PlacesError, php};

/// Measures every origin-destination pair (the Routes API's `computeRouteMatrix`). A pair
/// without a route is an element without a distance, never an error.
#[derive(Debug, Clone, Copy, Default)]
pub struct ComputeMatrix;

impl ComputeMatrix {
    /// The action.
    pub fn new() -> Self {
        Self
    }

    /// The matrix, sorted by origin, then destination.
    ///
    /// # Errors
    ///
    /// Fails on a coordinate that isn't finite, no key, a refusal, a non-JSON answer, no answer,
    /// a malformed element, or failing cache or events.
    pub async fn execute(&self, query: MatrixQuery) -> Result<DistanceMatrix, PlacesError> {
        query.ensure_finite()?;
        let client = Client::current()?;
        let body = query.to_routes_body();
        let cache = ResponseCache::open(&client.config, "computeMatrix", &body, query.fresh)?;
        cached(
            cache,
            async {
                let key = client.key()?;
                let url = client.url(Surface::Routes, "distanceMatrix/v2:computeRouteMatrix", &[]);
                let mask = client.config.field_mask(FieldMask::Routes);
                let started = Instant::now();
                let reply = client
                    .send("computeMatrix", transport::MAX_JSON_BYTES, || {
                        transport::post(&url, &body)
                            .header("X-Goog-Api-Key", key)
                            .header("X-Goog-FieldMask", mask)
                    })
                    .await?;
                // One event per request: a body that is no answer is a failure, never
                // "received" and then "failed".
                match &reply.json {
                    Some(elements) if reply.successful() && php::is_array(elements) => {
                        client.received("computeMatrix", &reply, started).await?;
                        Ok(elements.clone())
                    }
                    _ => Err(client.failed("computeMatrix", &reply).await),
                }
            },
            |payload| {
                DistanceMatrix::from_routes_elements(
                    &php::items(&payload),
                    query.origins.len(),
                    query.destinations.len(),
                    query.travel_mode,
                )
                .map_err(|warning| PlacesError::malformed("computeMatrix", warning))
            },
        )
        .await
    }
}
