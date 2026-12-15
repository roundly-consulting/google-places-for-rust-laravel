//! Google Places as a geolocation provider: with `geolocation-for-rust-laravel`, add
//! `google_places` to the pipeline to geocode and reverse-geocode through it.

use geolocation_for_rust_laravel::{
    GeolocationError, GeolocationProvider, GeolocationQuery, GeolocationType, Location as GeoLocation, ProviderContext,
};
use package_toolkit_for_rust_laravel::async_trait;

use crate::data::{GeocodingQuery, ReverseGeocodingQuery, ReverseGeocodingResult};
use crate::{PlacesError, php};

/// The `google_places` geolocation provider: a point is reverse-geocoded, an address geocoded;
/// an IP address is none of its business. Google unreachable makes the provider unavailable
/// (the pipeline moves on); a malformed answer or a Laravel failure is an error; any other
/// refusal answers `None`.
#[derive(Debug, Clone, Copy, Default)]
pub struct GooglePlacesDriver;

/// The provider's name in the geolocation pipeline.
pub const DRIVER: &str = "google_places";

#[async_trait]
impl GeolocationProvider for GooglePlacesDriver {
    async fn locate(
        &self,
        query: &GeolocationQuery,
        _context: &ProviderContext,
    ) -> Result<Option<GeoLocation>, GeolocationError> {
        match lookup(query).await {
            Ok(result) => Ok(result.as_ref().map(to_location)),
            Err(error) if error.is_unreachable() => Err(GeolocationError::unavailable(DRIVER, &error.to_string(), &[])),
            // A malformed answer isn't a refusal: PHP's mapping throws outside `PlacesException`,
            // so it leaves `locate()` instead of reading as "no location".
            Err(
                error @ (PlacesError::Framework(_)
                | PlacesError::NoApplication
                | PlacesError::RateLimits(_)
                | PlacesError::MalformedResponse { .. }),
            ) => Err(GeolocationError::Framework(error.to_string())),
            Err(_) => Ok(None),
        }
    }
}

async fn lookup(query: &GeolocationQuery) -> Result<Option<ReverseGeocodingResult>, PlacesError> {
    let api = crate::google_places().await.map_err(PlacesError::framework)?;
    if let (Some(latitude), Some(longitude)) = (query.latitude, query.longitude) {
        return Ok(api
            .geocode(ReverseGeocodingQuery::new((latitude, longitude)))
            .await?
            .into_iter()
            .next());
    }
    match query.address.as_deref() {
        Some(address) if !address.is_empty() => Ok(api
            .geocode_address(GeocodingQuery::new(address))
            .await?
            .into_iter()
            .next()),
        _ => Ok(None),
    }
}

fn to_location(result: &ReverseGeocodingResult) -> GeoLocation {
    let components = result.address_components();
    let street = format!(
        "{}{}",
        components
            .street_number()
            .map_or_else(String::new, |number| format!("{number} ")),
        components.street().unwrap_or_default()
    );
    GeoLocation::new(
        result.address.clone(),
        php::trim(&street),
        components.city().unwrap_or_default(),
        components.country_code().unwrap_or_default(),
        result.geometry.location.latitude,
        result.geometry.location.longitude,
        GeolocationType::Geolocation,
    )
    .region(components.state().unwrap_or_default())
    .postal_code(components.postal_code().unwrap_or_default())
}
