//! The queries the API takes and the results it answers with (the PHP twin's DTOs). Results
//! serialize to the PHP twin's JSON (camelCase keys, in its order).

mod distance;
mod location;
mod place;
mod query;

pub(crate) use distance::null_island;
pub use distance::{
    ApiCheckResult, Distance, DistanceMatrix, DistanceResult, KeyedUrl, MatrixElement, MultipleDistances, PhotoQuery,
    SearchPage,
};
pub use location::{Location, LocationDefinition};
pub use place::{
    AddressComponent, AddressComponents, AutocompletePrediction, Geometry, OpeningHourPeriod, OpeningHours, Place,
    ReverseGeocodingResult,
};
pub use query::{
    AutocompleteQuery, Destination, DetailsQuery, DistanceQuery, GeocodingQuery, MAX_PRIMARY_TYPES, MAX_RADIUS,
    MAX_REGION_CODES, MIN_RADIUS, MatrixQuery, NearbySearchQuery, ReverseGeocodingQuery, TextSearchQuery,
};
