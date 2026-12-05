use crate::PlacesError;
use crate::actions::support;
use crate::data::{ReverseGeocodingQuery, ReverseGeocodingResult};
use crate::transport::{Client, ResponseCache, cached, pairs_value};

/// Turns a point into addresses (the Geocoding API's `latlng`). Google's refusals arrive with
/// HTTP `200` and a `status` in the body; only `OK` and `ZERO_RESULTS` are answers.
#[derive(Debug, Clone, Copy, Default)]
pub struct ReverseGeocode;

impl ReverseGeocode {
    /// The action.
    pub fn new() -> Self {
        Self
    }

    /// The addresses at the point, best first.
    ///
    /// # Errors
    ///
    /// Fails when no key is set, Google refuses or can't be reached, a result is malformed, or
    /// the cache or the events fail.
    pub async fn execute(&self, query: ReverseGeocodingQuery) -> Result<Vec<ReverseGeocodingResult>, PlacesError> {
        let client = Client::current()?;
        let parameters = query.to_request();
        let cache = ResponseCache::open(&client.config, "geocode", &pairs_value(&parameters), query.fresh)?;
        cached(cache, support::geocode(&client, "geocode", &parameters), |payload| {
            support::geocoding_results("geocode", &payload)
        })
        .await
    }
}
