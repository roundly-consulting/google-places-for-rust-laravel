use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::TravelMode;
use crate::php::{self, Warning};

/// A travel distance and time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Distance {
    /// How it is travelled.
    #[serde(rename = "type")]
    pub travel_mode: TravelMode,
    /// The distance in kilometres, one decimal (`79.5 km`).
    pub human_readable_distance: String,
    /// The distance in meters.
    pub distance_in_meters: i64,
    /// The time, short (`1h 2m 5s`).
    pub human_readable_duration: String,
    /// The time in seconds.
    pub duration_in_seconds: i64,
}

impl Distance {
    /// A distance of `meters` taking `seconds`, with the human-readable parts filled in.
    pub fn new(meters: i64, seconds: i64, travel_mode: TravelMode) -> Self {
        Self {
            travel_mode,
            human_readable_distance: Self::meters_to_human(meters),
            distance_in_meters: meters,
            human_readable_duration: php::short_duration(seconds),
            duration_in_seconds: seconds,
        }
    }

    /// Driving.
    pub fn is_driving(&self) -> bool {
        self.travel_mode == TravelMode::Driving
    }

    /// Walking.
    pub fn is_walking(&self) -> bool {
        self.travel_mode == TravelMode::Walking
    }

    /// Meters as kilometres with one decimal, PHP's way (`1450` → `1.5 km`, `10000` → `10 km`).
    ///
    /// ```
    /// use google_places_for_rust_laravel::data::Distance;
    ///
    /// assert_eq!(Distance::meters_to_human(1450), "1.5 km");
    /// assert_eq!(Distance::meters_to_human(10_000), "10 km");
    /// ```
    pub fn meters_to_human(meters: i64) -> String {
        // Integer division of exact multiples stays exact as a float up to 2^53, where PHP's
        // `int / int` would keep an int: the string is the same either way.
        #[allow(clippy::cast_precision_loss)]
        let kilometres = meters as f64 / 1000.0;
        format!("{} km", php::float_to_string(php::round(kilometres, 1)))
    }

    /// Maps a Routes API matrix element.
    pub(crate) fn from_routes_element(item: &Value, travel_mode: TravelMode) -> Result<Self, Warning> {
        let meters = php::int_cast(php::field(item, "distanceMeters"))?;
        let duration = match php::coalesce(item, "duration") {
            Some(duration) => php::string_cast(duration)?,
            None => "0s".to_owned(),
        };
        let seconds = php::int_cast_float(php::float_cast_str(duration.trim_end_matches('s')))?;
        Ok(Self::new(meters, seconds, travel_mode))
    }
}

/// One distance per destination.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MultipleDistances {
    /// How they are travelled.
    #[serde(rename = "type")]
    pub travel_mode: TravelMode,
    /// One per destination, in order.
    pub distances: Vec<Distance>,
}

impl MultipleDistances {
    pub(crate) fn from_routes_elements(elements: &[Value], travel_mode: TravelMode) -> Result<Self, Warning> {
        Ok(Self {
            travel_mode,
            distances: elements
                .iter()
                .map(|element| Distance::from_routes_element(&php::array_cast(element), travel_mode))
                .collect::<Result<_, _>>()?,
        })
    }
}

/// [`distance`](crate::GooglePlacesApi::distance)'s answer: one distance for one destination,
/// one each for several.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum DistanceResult {
    /// One destination.
    Single(Distance),
    /// Several destinations.
    Multiple(MultipleDistances),
}

impl DistanceResult {
    /// Every distance, in destination order.
    pub fn distances(&self) -> Vec<&Distance> {
        match self {
            Self::Single(distance) => vec![distance],
            Self::Multiple(multiple) => multiple.distances.iter().collect(),
        }
    }

    /// The single distance, or the first of several.
    pub fn first(&self) -> Option<&Distance> {
        match self {
            Self::Single(distance) => Some(distance),
            Self::Multiple(multiple) => multiple.distances.first(),
        }
    }
}

/// One origin-destination pair of a matrix.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatrixElement {
    /// The origin's index.
    pub origin_index: i64,
    /// The destination's index.
    pub destination_index: i64,
    /// `ROUTE_EXISTS`, `ROUTE_NOT_FOUND`, …
    pub condition: String,
    /// The distance, when a route exists.
    pub distance: Option<Distance>,
    /// The element's `status.code`, when Google sent one.
    pub status: Option<String>,
}

impl MatrixElement {
    pub(crate) fn from_routes_element(item: &Value, travel_mode: TravelMode) -> Result<Self, Warning> {
        let condition = match php::coalesce(item, "condition") {
            Some(Value::String(condition)) => condition.clone(),
            _ => "ROUTE_NOT_FOUND".to_owned(),
        };
        let status = php::array_cast(php::field(item, "status"));
        let distance = if condition == "ROUTE_EXISTS" {
            Some(Distance::from_routes_element(item, travel_mode)?)
        } else {
            None
        };
        Ok(Self {
            origin_index: php::int_cast(php::field(item, "originIndex"))?,
            destination_index: php::int_cast(php::field(item, "destinationIndex"))?,
            condition,
            distance,
            status: php::coalesce(&status, "code").map(php::string_cast).transpose()?,
        })
    }

    /// Whether a route exists.
    pub fn has_route(&self) -> bool {
        self.condition == "ROUTE_EXISTS" && self.distance.is_some()
    }
}

/// Every origin-destination pair, sorted by origin, then destination.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DistanceMatrix {
    /// The pairs.
    pub elements: Vec<MatrixElement>,
    /// How many origins were asked for.
    pub origin_count: usize,
    /// How many destinations were asked for.
    pub destination_count: usize,
    /// How the distances are travelled.
    #[serde(rename = "type")]
    pub travel_mode: TravelMode,
}

impl DistanceMatrix {
    /// An empty matrix.
    pub fn empty(origin_count: usize, destination_count: usize, travel_mode: TravelMode) -> Self {
        Self {
            elements: Vec::new(),
            origin_count,
            destination_count,
            travel_mode,
        }
    }

    pub(crate) fn from_routes_elements(
        elements: &[Value],
        origin_count: usize,
        destination_count: usize,
        travel_mode: TravelMode,
    ) -> Result<Self, Warning> {
        let mut mapped = elements
            .iter()
            .map(|element| MatrixElement::from_routes_element(&php::array_cast(element), travel_mode))
            .collect::<Result<Vec<_>, _>>()?;
        mapped.sort_by_key(|element| (element.origin_index, element.destination_index));
        Ok(Self {
            elements: mapped,
            origin_count,
            destination_count,
            travel_mode,
        })
    }

    /// The pair `origin` → `destination`.
    pub fn get(&self, origin: i64, destination: i64) -> Option<&MatrixElement> {
        self.elements
            .iter()
            .find(|element| element.origin_index == origin && element.destination_index == destination)
    }

    /// Every pair from `origin`, by destination index.
    pub fn origin(&self, origin: i64) -> Vec<(i64, &MatrixElement)> {
        self.elements
            .iter()
            .filter(|element| element.origin_index == origin)
            .map(|element| (element.destination_index, element))
            .collect()
    }

    /// Every pair to `destination`, by origin index.
    pub fn destination(&self, destination: i64) -> Vec<(i64, &MatrixElement)> {
        self.elements
            .iter()
            .filter(|element| element.destination_index == destination)
            .map(|element| (element.origin_index, element))
            .collect()
    }
}

/// Whether Google can be reached and the key is allowed, per API.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiCheckResult {
    /// `Places API (New)`, `Routes API` or `Geocoding API`.
    pub api: String,
    /// Reachable and authorized.
    pub ok: bool,
    /// What Google said, redacted.
    pub detail: String,
}

impl ApiCheckResult {
    /// A result.
    pub fn new(api: impl Into<String>, ok: bool, detail: impl Into<String>) -> Self {
        Self {
            api: api.into(),
            ok,
            detail: detail.into(),
        }
    }
}

/// A photo to fetch: its resource name and the largest size wanted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhotoQuery {
    /// The resource name (`places/{id}/photos/{ref}`).
    pub name: String,
    /// The largest width in pixels.
    pub max_width: i64,
    /// The largest height in pixels.
    pub max_height: i64,
    /// The bytes (`true`) or only the short-lived URI (`false`), as the fake records it.
    pub contents: bool,
}

impl PhotoQuery {
    /// The photo `name`, at most 1600 × 1600.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            max_width: 1600,
            max_height: 1600,
            contents: true,
        }
    }

    /// At most `width` × `height` pixels.
    #[must_use]
    pub fn size(mut self, width: i64, height: i64) -> Self {
        self.max_width = width;
        self.max_height = height;
        self
    }

    pub(crate) fn uri_only(mut self) -> Self {
        self.contents = false;
        self
    }
}

impl From<&str> for PhotoQuery {
    fn from(name: &str) -> Self {
        Self::new(name)
    }
}

impl From<String> for PhotoQuery {
    fn from(name: String) -> Self {
        Self::new(name)
    }
}

/// One page of a paginated search.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchPage {
    /// The places on the page.
    pub places: Vec<crate::data::Place>,
    /// The token of the next page.
    pub next_page_token: Option<String>,
}

impl SearchPage {
    /// Whether another page follows.
    pub fn has_more(&self) -> bool {
        self.next_page_token.as_deref().is_some_and(|token| !token.is_empty())
    }
}

/// A photo URL carrying the API key: its `Debug` and `Display` mask the key, so it can't leak
/// into a log by accident. Read the real URL with [`expose`](Self::expose).
#[derive(Clone, PartialEq, Eq)]
pub struct KeyedUrl {
    url: String,
    key: String,
}

impl KeyedUrl {
    pub(crate) fn new(url: String, key: String) -> Self {
        Self { url, key }
    }

    /// The URL itself, key included: for server-side fetching only. Never hand it to a browser
    /// (an `<img>` would publish the key); use [`photo_uri`](crate::GooglePlacesApi::photo_uri)
    /// for a key-free URL instead.
    pub fn expose(&self) -> &str {
        &self.url
    }

    fn redacted(&self) -> String {
        crate::redact(&self.url, Some(&self.key))
    }
}

impl std::fmt::Debug for KeyedUrl {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_tuple("KeyedUrl").field(&self.redacted()).finish()
    }
}

impl std::fmt::Display for KeyedUrl {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.redacted())
    }
}

/// The Routes API probe's waypoint: `0, 0`, sent as integers.
pub(crate) fn null_island() -> Value {
    json!({"waypoint": {"location": {"latLng": {"latitude": 0, "longitude": 0}}}})
}
