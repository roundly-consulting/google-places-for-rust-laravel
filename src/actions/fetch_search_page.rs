use std::time::Instant;

use serde_json::Value;

use crate::config::{FieldMask, Surface};
use crate::data::{Place, SearchPage};
use crate::transport::{self, Client};
use crate::{PlacesError, php};

/// Fetches one page of a paginated search: the search mask plus `nextPageToken` when the
/// search paginates. Never cached.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct FetchSearchPage;

impl FetchSearchPage {
    pub(crate) async fn execute(
        self,
        endpoint: &str,
        path: &str,
        body: &Value,
        paginates: bool,
    ) -> Result<SearchPage, PlacesError> {
        let client = Client::current()?;
        let key = client.key()?;
        let url = client.url(Surface::Places, path, &[]);
        let search = client.config.field_mask(FieldMask::Search);
        let mask = if paginates {
            format!("{search},nextPageToken")
        } else {
            search.to_owned()
        };
        let started = Instant::now();
        let reply = client
            .send(endpoint, transport::MAX_JSON_BYTES, || {
                transport::post(&url, body)
                    .header("X-Goog-Api-Key", key)
                    .header("X-Goog-FieldMask", &mask)
            })
            .await?;
        if !reply.successful() {
            return Err(client.failed(endpoint, &reply).await);
        }
        client.received(endpoint, &reply, started).await?;
        let places = reply
            .collect("places")
            .iter()
            .map(|place| {
                if php::is_array(place) {
                    Place::from_response(place).map_err(|warning| PlacesError::malformed(endpoint, warning))
                } else {
                    Err(PlacesError::malformed(
                        endpoint,
                        php::Warning("a place that is not an array".to_owned()),
                    ))
                }
            })
            .collect::<Result<_, _>>()?;
        let next_page_token = if paginates {
            reply
                .json_at("nextPageToken")
                .and_then(Value::as_str)
                .map(str::to_owned)
        } else {
            None
        };
        Ok(SearchPage {
            places,
            next_page_token,
        })
    }
}
