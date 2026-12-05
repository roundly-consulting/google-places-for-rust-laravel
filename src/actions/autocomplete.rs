use std::time::Instant;

use crate::config::{FieldMask, Surface};
use crate::data::{AutocompletePrediction, AutocompleteQuery};
use crate::transport::{self, Client};
use crate::{PlacesError, php};

/// Completes typed text into place predictions (`POST /v1/places:autocomplete`). Never cached:
/// each keystroke is its own question.
#[derive(Debug, Clone, Copy, Default)]
pub struct Autocomplete;

impl Autocomplete {
    /// The action.
    pub fn new() -> Self {
        Self
    }

    /// The predictions, in Google's order.
    ///
    /// # Errors
    ///
    /// Fails on more than five primary types or fifteen region codes, a coordinate that isn't
    /// finite, no key, a refusal or no answer, a malformed answer, or failing events.
    pub async fn execute(&self, query: AutocompleteQuery) -> Result<Vec<AutocompletePrediction>, PlacesError> {
        query.validate()?;
        query.ensure_finite()?;
        let client = Client::current()?;
        let key = client.key()?;
        let url = client.url(Surface::Places, "places:autocomplete", &[]);
        let body = query.to_body();
        let mask = client.config.field_mask(FieldMask::Autocomplete);
        let started = Instant::now();
        let reply = client
            .send("autocomplete", transport::MAX_JSON_BYTES, || {
                transport::post(&url, &body)
                    .header("X-Goog-Api-Key", key)
                    .header("X-Goog-FieldMask", mask)
            })
            .await?;
        if !reply.successful() {
            return Err(client.failed("autocomplete", &reply).await);
        }
        client.received("autocomplete", &reply, started).await?;
        reply
            .collect("suggestions")
            .iter()
            .filter(|suggestion| php::is_array(suggestion))
            .filter_map(|suggestion| php::coalesce(suggestion, "placePrediction"))
            .map(|prediction| {
                AutocompletePrediction::from_response(&php::array_cast(prediction))
                    .map_err(|warning| PlacesError::malformed("autocomplete", warning))
            })
            .collect()
    }
}
