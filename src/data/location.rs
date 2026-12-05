use geolocation_for_rust_laravel::Coordinates;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::{PlacesError, php};

/// A point on Earth.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Location {
    /// Degrees north.
    pub latitude: f64,
    /// Degrees east.
    pub longitude: f64,
}

impl Location {
    /// The point at `latitude`, `longitude`.
    pub fn new(latitude: f64, longitude: f64) -> Self {
        Self { latitude, longitude }
    }

    /// `"lat,lng"` as plain decimals (the Geocoding API refuses `1.0E-5`), never `-0`.
    ///
    /// ```
    /// use google_places_for_rust_laravel::data::Location;
    ///
    /// assert_eq!(Location::new(0.00001, -0.0).to_request(), "0.00001,0");
    /// ```
    pub fn to_request(&self) -> String {
        format!("{},{}", php::decimal(self.latitude), php::decimal(self.longitude))
    }

    /// `{"latitude": …, "longitude": …}`, as the Places API takes a point.
    pub(crate) fn to_value(self) -> Value {
        json!({"latitude": php::float_value(self.latitude), "longitude": php::float_value(self.longitude)})
    }

    /// Refuses a coordinate that isn't a finite number before it reaches a JSON body.
    pub(crate) fn ensure_finite(self) -> Result<Self, PlacesError> {
        if self.latitude.is_finite() && self.longitude.is_finite() {
            Ok(self)
        } else {
            Err(PlacesError::InvalidArgument(format!(
                "The coordinates [{}, {}] are not finite numbers.",
                php::float_to_string(self.latitude),
                php::float_to_string(self.longitude)
            )))
        }
    }
}

impl From<(f64, f64)> for Location {
    fn from((latitude, longitude): (f64, f64)) -> Self {
        Self::new(latitude, longitude)
    }
}

impl From<Coordinates> for Location {
    fn from(coordinates: Coordinates) -> Self {
        Self::new(coordinates.latitude(), coordinates.longitude())
    }
}

/// An area to bias or restrict a search to: the Places API (New) `locationBias` /
/// `locationRestriction` fragment.
#[derive(Debug, Clone, PartialEq)]
pub enum LocationDefinition {
    /// A circle around `center`, `radius` meters wide.
    Circle {
        /// The center.
        center: Location,
        /// The radius in meters.
        radius: i64,
    },
    /// The rectangle between two corners.
    Rectangle {
        /// The south-west corner.
        low: Location,
        /// The north-east corner.
        high: Location,
    },
    /// A fragment written by hand (the PHP twin's `new LocationDefinition([...])`).
    Custom(Map<String, Value>),
}

impl LocationDefinition {
    /// A circle around `center` (the PHP twin's default radius is 5 000 m).
    pub fn circle(center: Location, radius: i64) -> Self {
        Self::Circle { center, radius }
    }

    /// The rectangle between `low` and `high`.
    pub fn rectangle(low: Location, high: Location) -> Self {
        Self::Rectangle { low, high }
    }

    /// The fragment as the API takes it.
    pub fn to_value(&self) -> Value {
        match self {
            Self::Circle { center, radius } => json!({"circle": {"center": center.to_value(), "radius": radius}}),
            Self::Rectangle { low, high } => json!({"rectangle": {"low": low.to_value(), "high": high.to_value()}}),
            Self::Custom(fragment) => Value::Object(fragment.clone()),
        }
    }

    pub(crate) fn ensure_finite(&self) -> Result<(), PlacesError> {
        match self {
            Self::Circle { center, .. } => center.ensure_finite().map(drop),
            Self::Rectangle { low, high } => low.ensure_finite().and(high.ensure_finite()).map(drop),
            Self::Custom(_) => Ok(()),
        }
    }
}
