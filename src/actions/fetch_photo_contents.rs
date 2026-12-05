use crate::PlacesError;
use crate::actions::support;
use crate::data::PhotoQuery;
use crate::transport::{self, Client};

/// Downloads a photo's bytes (`GET /v1/{name}/media`, following Google's redirect), at most
/// 32 MiB.
#[derive(Debug, Clone, Copy, Default)]
pub struct FetchPhotoContents;

impl FetchPhotoContents {
    /// The action.
    pub fn new() -> Self {
        Self
    }

    /// The image bytes.
    ///
    /// # Errors
    ///
    /// Fails when no key is set, Google refuses or can't be reached (a body over 32 MiB
    /// included), or the events fail.
    pub async fn execute(&self, query: PhotoQuery) -> Result<Vec<u8>, PlacesError> {
        let client = Client::current()?;
        let reply = support::media(&client, "photoContents", &query, &[], transport::MAX_PHOTO_BYTES).await?;
        Ok(reply.body)
    }
}
