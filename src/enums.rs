//! The PHP twin's enums, with the same values and labels.

use std::fmt;
use std::str::FromStr;

use enums_for_rust_laravel::Helpers;
use serde::{Deserialize, Serialize};

/// How a distance is travelled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, Helpers)]
#[serde(rename_all = "lowercase")]
pub enum TravelMode {
    /// By car (the Routes API's `DRIVE`).
    #[default]
    Driving,
    /// On foot (`WALK`).
    Walking,
    /// By bicycle (`BICYCLE`).
    Bicycling,
    /// By public transport (`TRANSIT`).
    Transit,
}

impl TravelMode {
    /// The stored value: `driving`, `walking`, `bicycling` or `transit`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Driving => "driving",
            Self::Walking => "walking",
            Self::Bicycling => "bicycling",
            Self::Transit => "transit",
        }
    }

    /// The Routes API's travel mode.
    pub fn routes_value(self) -> &'static str {
        match self {
            Self::Driving => "DRIVE",
            Self::Walking => "WALK",
            Self::Bicycling => "BICYCLE",
            Self::Transit => "TRANSIT",
        }
    }
}

impl fmt::Display for TravelMode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl FromStr for TravelMode {
    type Err = UnknownTravelMode;

    /// The exact value, as PHP's `TravelMode::from`.
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "driving" => Ok(Self::Driving),
            "walking" => Ok(Self::Walking),
            "bicycling" => Ok(Self::Bicycling),
            "transit" => Ok(Self::Transit),
            _ => Err(UnknownTravelMode(value.to_owned())),
        }
    }
}

/// A travel mode no case has.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("[{0}] is not a known travel mode.")]
pub struct UnknownTravelMode(pub String);
