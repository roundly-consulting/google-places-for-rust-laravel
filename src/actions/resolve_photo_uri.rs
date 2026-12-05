use serde_json::Value;

use crate::PlacesError;
use crate::actions::support;
use crate::data::PhotoQuery;
use crate::transport::{self, Client};

/// Resolves a photo to its short-lived, key-free `googleusercontent.com` URI
/// (`GET /v1/{name}/media?skipHttpRedirect=true`), safe to hand to a browser.
#[derive(Debug, Clone, Copy, Default)]
pub struct ResolvePhotoUri;

impl ResolvePhotoUri {
    /// The action.
    pub fn new() -> Self {
        Self
    }

    /// The URI; empty when Google sent none.
    ///
    /// # Errors
    ///
    /// Fails when no key is set, Google refuses or can't be reached, or the events fail.
    pub async fn execute(&self, query: PhotoQuery) -> Result<String, PlacesError> {
        let client = Client::current()?;
        let reply = support::media(
            &client,
            "photoUri",
            &query,
            &[("skipHttpRedirect", "true".to_owned())],
            transport::MAX_JSON_BYTES,
        )
        .await?;
        Ok(reply
            .json_at("photoUri")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned())
    }
}
