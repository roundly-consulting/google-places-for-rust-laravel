use std::time::Instant;

use serde_json::{Value, json};

use crate::actions::support;
use crate::config::{FieldMask, Surface};
use crate::data::{DetailsQuery, Place};
use crate::transport::{self, Client, ResponseCache, cached, pairs_value};
use crate::{PlacesError, php};

/// Looks up a place's details (`GET /v1/places/{id}`). A `404` is an answer, `None`, and is
/// cached like any other; every other failure is an error and is never cached.
#[derive(Debug, Clone, Copy, Default)]
pub struct FetchDetails;

impl FetchDetails {
    /// The action.
    pub fn new() -> Self {
        Self
    }

    /// The place, or `None` when Google knows no such place.
    ///
    /// # Errors
    ///
    /// Fails when no key is set, Google refuses or can't be reached, the answer is malformed, or
    /// the cache or the events fail.
    pub async fn execute(&self, query: DetailsQuery) -> Result<Option<Place>, PlacesError> {
        let client = Client::current()?;
        let mask = query
            .field_mask()
            .unwrap_or_else(|| client.config.field_mask(FieldMask::Details).to_owned());
        let request = query.to_request();
        let params = json!({"place": query.place, "fields": mask, "request": pairs_value(&request)});
        let cache = ResponseCache::open(&client.config, "details", &params, query.fresh)?;
        cached(
            cache,
            async {
                let key = client.key()?;
                let place = php::rawurlencode(transport::segment(&query.place)?);
                let url = client.url(Surface::Places, &format!("places/{place}"), &request);
                let started = Instant::now();
                let reply = client
                    .send("details", transport::MAX_JSON_BYTES, || {
                        transport::get(&url)
                            .header("X-Goog-Api-Key", key)
                            .header("X-Goog-FieldMask", &mask)
                    })
                    .await?;
                if reply.successful() {
                    client.received("details", &reply, started).await?;
                    return Ok(support::array(&reply));
                }
                if reply.status == 404 {
                    client.received("details", &reply, started).await?;
                    return Ok(Value::Null);
                }
                Err(client.failed("details", &reply).await)
            },
            |payload| match payload {
                Value::Null => Ok(None),
                payload => Place::from_response(&payload)
                    .map(Some)
                    .map_err(|warning| PlacesError::malformed("details", warning)),
            },
        )
        .await
    }
}
