use crate::PlacesError;
use crate::actions::support;
use crate::data::{GeocodingQuery, ReverseGeocodingResult};
use crate::transport::{Client, ResponseCache, cached, pairs_value};

/// Turns an address into places (the Geocoding API's `address`). Google's refusals arrive with
/// HTTP `200` and a `status` in the body; only `OK` and `ZERO_RESULTS` are answers.
#[derive(Debug, Clone, Copy, Default)]
pub struct GeocodeAddress;

impl GeocodeAddress {
    /// The action.
    pub fn new() -> Self {
        Self
    }

    /// The matches, best first.
    ///
    /// # Errors
    ///
    /// Fails when no key is set, Google refuses or can't be reached, a result is malformed, or
    /// the cache or the events fail.
    pub async fn execute(&self, query: GeocodingQuery) -> Result<Vec<ReverseGeocodingResult>, PlacesError> {
        let client = Client::current()?;
        let parameters = query.to_request();
        let cache = ResponseCache::open(&client.config, "geocodeAddress", &pairs_value(&parameters), query.fresh)?;
        cached(
            cache,
            support::geocode(&client, "geocodeAddress", &parameters),
            |payload| support::geocoding_results("geocodeAddress", &payload),
        )
        .await
    }
}
