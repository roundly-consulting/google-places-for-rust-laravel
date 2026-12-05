use crate::config::Surface;
use crate::data::{KeyedUrl, PhotoQuery};
use crate::transport::{self, Client};
use crate::{PlacesError, php};

/// Builds a photo's media URL with the API key in it, for server-side fetching only: prefer
/// [`ResolvePhotoUri`](crate::actions::ResolvePhotoUri) for anything a browser sees. The result
/// masks the key in `Debug` and `Display`.
#[derive(Debug, Clone, Copy, Default)]
pub struct BuildPhotoUrl;

impl BuildPhotoUrl {
    /// The action.
    pub fn new() -> Self {
        Self
    }

    /// `{places host}/{name}/media?maxWidthPx=…&maxHeightPx=…&key=…`.
    ///
    /// # Errors
    ///
    /// Fails outside an application or when no key is set.
    pub fn execute(&self, query: &PhotoQuery) -> Result<KeyedUrl, PlacesError> {
        let client = Client::current()?;
        let key = client.key()?;
        let url = format!(
            "{}/{}/media?{}",
            client.config.host(Surface::Places),
            transport::resource_path(&query.name)?,
            php::http_build_query(&[
                ("maxWidthPx", &query.max_width.to_string()),
                ("maxHeightPx", &query.max_height.to_string()),
                ("key", key),
            ])
        );
        Ok(KeyedUrl::new(url, key.to_owned()))
    }
}
