//! The use cases, one per file. The manager runs each; call them directly when you'd rather
//! skip the contract.

mod autocomplete;
mod build_photo_url;
mod check_apis;
mod compute_matrix;
mod fetch_details;
mod fetch_photo_contents;
mod fetch_search_page;
mod find_place;
mod geocode_address;
mod measure_distance;
mod nearby_search;
mod resolve_photo_uri;
mod reverse_geocode;
mod support;
mod text_search;

pub use autocomplete::Autocomplete;
pub use build_photo_url::BuildPhotoUrl;
pub use check_apis::CheckApis;
pub use compute_matrix::ComputeMatrix;
pub use fetch_details::FetchDetails;
pub use fetch_photo_contents::FetchPhotoContents;
pub(crate) use fetch_search_page::FetchSearchPage;
pub use find_place::FindPlace;
pub use geocode_address::GeocodeAddress;
pub use measure_distance::MeasureDistance;
pub use nearby_search::NearbySearch;
pub use resolve_photo_uri::ResolvePhotoUri;
pub use reverse_geocode::ReverseGeocode;
pub use text_search::TextSearch;
