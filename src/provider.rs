use std::sync::Arc;

use geolocation_for_rust_laravel::GeolocationApi;
use http_client_rate_limits_for_rust_laravel::RateLimitsApi;
use laravel::config::{Config, Env};
use laravel::container::{Container, Registrar};
use laravel::embed::Embedded;
use laravel::foundation::ServiceProvider;
use package_toolkit_for_rust_laravel::config::ensure_present;
use package_toolkit_for_rust_laravel::translation;

use crate::geolocation_driver::{DRIVER, GooglePlacesDriver};
use crate::{GooglePlacesApi, GooglePlacesConfig, GooglePlacesManager, NAMESPACE};

static LANG: Embedded = laravel::embed!("resources/lang");

/// Registers the package: its settings, translations, API, listeners and command, and the
/// `google_places` geolocation provider.
///
/// At boot it checks what the package runs on: `GeolocationServiceProvider` must be registered
/// (the driver joins its pipeline), and with any surface's rate limit on,
/// `HttpClientRateLimitsServiceProvider` too.
#[derive(Debug, Clone, Copy, Default)]
pub struct GooglePlacesServiceProvider;

impl ServiceProvider for GooglePlacesServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        package_toolkit_for_rust_laravel::configure(config, env);
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        translation::register(NAMESPACE, &LANG);
        app.instance_as(Arc::new(GooglePlacesManager::new()) as Arc<dyn GooglePlacesApi>);
        app.discover(env!("CARGO_CRATE_NAME"));
    }

    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        let config = app.config().section::<GooglePlacesConfig>();
        // The PHP twin's `Config::requireString`: a blank mask would ask Google for nothing.
        for (name, mask) in [
            ("GOOGLE_PLACES_FIELD_MASK_DETAILS", &config.details_field_mask),
            ("GOOGLE_PLACES_FIELD_MASK_AUTOCOMPLETE", &config.autocomplete_field_mask),
            ("GOOGLE_PLACES_FIELD_MASK_SEARCH", &config.search_field_mask),
            ("GOOGLE_PLACES_FIELD_MASK_ROUTES", &config.routes_field_mask),
        ] {
            ensure_present(name, Some(mask)).map_err(|error| laravel::Error::msg(error.to_string()))?;
        }
        if config.rate_limited() && app.resolve::<dyn RateLimitsApi>().await.is_err() {
            return Err(laravel::Error::msg(
                "google-places rate limits need HttpClientRateLimitsServiceProvider: register it, or turn the limits \
                 off (GOOGLE_PLACES_<SURFACE>_RATELIMIT_ENABLED=false)",
            ));
        }
        let Ok(geolocation) = app.resolve::<dyn GeolocationApi>().await else {
            return Err(laravel::Error::msg(
                "google-places needs GeolocationServiceProvider: register it before GooglePlacesServiceProvider",
            ));
        };
        geolocation.extend(DRIVER, Arc::new(GooglePlacesDriver));
        Ok(())
    }
}
