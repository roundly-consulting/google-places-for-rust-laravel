use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::data::Location;
use crate::php::{self, Warning};

fn strings(value: &Value) -> Result<Vec<String>, Warning> {
    php::items(value).iter().map(php::string_cast).collect()
}

fn optional_string(value: &Value, key: &str) -> Result<Option<String>, Warning> {
    php::coalesce(value, key).map(php::string_cast).transpose()
}

fn point(value: &Value, latitude: &str, longitude: &str) -> Result<Location, Warning> {
    Ok(Location::new(
        php::float_cast(php::require(value, latitude)?),
        php::float_cast(php::require(value, longitude)?),
    ))
}

/// A place from the Places API (New).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    /// The display name (empty when Google sent none).
    pub name: String,
    /// The place ID.
    pub id: Option<String>,
    /// The formatted address.
    pub formatted_address: Option<String>,
    /// The place types.
    pub types: Vec<String>,
    /// The location and viewport.
    pub geometry: Option<Geometry>,
    /// The regular opening hours.
    pub opening_hours: Option<OpeningHours>,
    /// The photo resource names (`places/{id}/photos/{ref}`), for
    /// [`photo`](crate::GooglePlacesApi::photo).
    pub photos: Vec<String>,
    /// The place as Google sent it (as PHP decodes it: an empty object is an empty list).
    pub raw: Value,
    /// The address components.
    pub address_components: Vec<AddressComponent>,
}

impl Place {
    /// A place called `name`, with nothing else known.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            id: None,
            formatted_address: None,
            types: Vec::new(),
            geometry: None,
            opening_hours: None,
            photos: Vec::new(),
            raw: Value::Array(Vec::new()),
            address_components: Vec::new(),
        }
    }

    /// Maps a Places API (New) place the way the PHP twin does.
    pub(crate) fn from_response(item: &Value) -> Result<Self, Warning> {
        let display_name = php::array_cast(php::field(item, "displayName"));
        let geometry = match php::coalesce(item, "location") {
            Some(location) => Some(Geometry::from_place(
                &php::array_cast(location),
                &php::array_cast(php::field(item, "viewport")),
            )?),
            None => None,
        };
        let opening_hours = php::coalesce(item, "regularOpeningHours")
            .map(|hours| OpeningHours::from_response(&php::array_cast(hours)))
            .transpose()?;
        let photos = php::items(php::field(item, "photos"))
            .iter()
            .map(|photo| php::string_cast(php::require(&php::array_cast(photo), "name")?))
            .collect::<Result<_, _>>()?;
        let address_components = php::items(php::field(item, "addressComponents"))
            .iter()
            .map(|component| AddressComponent::from_place(&php::array_cast(component)))
            .collect::<Result<_, _>>()?;
        Ok(Self {
            name: php::string_cast(php::field(&display_name, "text"))?,
            id: optional_string(item, "id")?,
            formatted_address: optional_string(item, "formattedAddress")?,
            types: strings(php::field(item, "types"))?,
            geometry,
            opening_hours,
            photos,
            raw: php::assoc(item),
            address_components,
        })
    }

    /// Whether the place is open now (`false` without opening hours).
    pub fn is_open_now(&self) -> bool {
        self.opening_hours.as_ref().is_some_and(|hours| hours.is_open)
    }

    /// The place's point.
    pub fn coordinates(&self) -> Option<Location> {
        self.geometry.as_ref().map(|geometry| geometry.location)
    }

    /// Google's `primaryType` when it sent a non-empty one (with that field in the mask), else
    /// the first type.
    pub fn primary_type(&self) -> Option<&str> {
        match php::coalesce(&self.raw, "primaryType") {
            Some(Value::String(primary)) if !primary.is_empty() => Some(primary),
            _ => self.types.first().map(String::as_str),
        }
    }

    /// The address components, with lookups by type.
    pub fn components(&self) -> AddressComponents<'_> {
        AddressComponents::new(&self.address_components)
    }

    /// The opening periods on `day` (0 = Sunday … 6 = Saturday).
    pub fn opening_hours_for(&self, day: i64) -> Vec<OpeningHourPeriod> {
        self.opening_hours.as_ref().map_or_else(Vec::new, |hours| {
            hours
                .periods
                .iter()
                .filter(|period| period.day == day)
                .cloned()
                .collect()
        })
    }
}

/// A point with its viewport.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Geometry {
    /// The point.
    pub location: Location,
    /// The viewport's north-east corner.
    pub viewport_north_east: Location,
    /// The viewport's south-west corner.
    pub viewport_south_west: Location,
}

impl Geometry {
    /// Maps a Geocoding API geometry (`location.lat/lng`, `viewport.northeast/southwest`).
    pub(crate) fn from_response(item: &Value) -> Result<Self, Warning> {
        let location = php::array_cast(php::require(item, "location")?);
        let viewport = php::array_cast(php::require(item, "viewport")?);
        let north_east = php::array_cast(php::require(&viewport, "northeast")?);
        let south_west = php::array_cast(php::require(&viewport, "southwest")?);
        Ok(Self {
            location: point(&location, "lat", "lng")?,
            viewport_north_east: point(&north_east, "lat", "lng")?,
            viewport_south_west: point(&south_west, "lat", "lng")?,
        })
    }

    /// Maps a Places API (New) `location` and `viewport` (`high`/`low`, the point itself when
    /// missing).
    pub(crate) fn from_place(location: &Value, viewport: &Value) -> Result<Self, Warning> {
        let high = php::array_cast(php::coalesce(viewport, "high").unwrap_or(location));
        let low = php::array_cast(php::coalesce(viewport, "low").unwrap_or(location));
        Ok(Self {
            location: point(location, "latitude", "longitude")?,
            viewport_north_east: point(&high, "latitude", "longitude")?,
            viewport_south_west: point(&low, "latitude", "longitude")?,
        })
    }
}

/// One part of an address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddressComponent {
    /// The full text (`Slovakia`).
    pub long_name: String,
    /// The abbreviation (`SK`).
    pub short_name: String,
    /// The component's types (`country`, `political`).
    pub types: Vec<String>,
}

impl AddressComponent {
    /// A component.
    pub fn new<S: Into<String>>(
        long_name: impl Into<String>,
        short_name: impl Into<String>,
        types: impl IntoIterator<Item = S>,
    ) -> Self {
        Self {
            long_name: long_name.into(),
            short_name: short_name.into(),
            types: types.into_iter().map(Into::into).collect(),
        }
    }

    /// Maps a Geocoding API component (`long_name`, `short_name`, `types`, all required).
    pub(crate) fn from_response(item: &Value) -> Result<Self, Warning> {
        Ok(Self {
            long_name: php::string_cast(php::require(item, "long_name")?)?,
            short_name: php::string_cast(php::require(item, "short_name")?)?,
            types: strings(php::require(item, "types")?)?,
        })
    }

    /// Maps a Places API (New) component (`longText`, `shortText` defaulting to it, `types`).
    pub(crate) fn from_place(item: &Value) -> Result<Self, Warning> {
        let long_name = php::string_cast(php::field(item, "longText"))?;
        let short_name = match php::coalesce(item, "shortText") {
            Some(short) => php::string_cast(short)?,
            None => long_name.clone(),
        };
        Ok(Self {
            long_name,
            short_name,
            types: strings(php::field(item, "types"))?,
        })
    }
}

/// Lookups over a list of address components: the first component of a type wins.
#[derive(Debug, Clone, Copy)]
pub struct AddressComponents<'a> {
    components: &'a [AddressComponent],
}

impl<'a> AddressComponents<'a> {
    /// Lookups over `components`.
    pub fn new(components: &'a [AddressComponent]) -> Self {
        Self { components }
    }

    /// The street number.
    pub fn street_number(&self) -> Option<&'a str> {
        self.long("street_number")
    }

    /// The street (`route`).
    pub fn street(&self) -> Option<&'a str> {
        self.long("route")
    }

    /// The city: `locality`, else `postal_town`, `sublocality` or `sublocality_level_1`.
    pub fn city(&self) -> Option<&'a str> {
        self.long("locality")
            .or_else(|| self.long("postal_town"))
            .or_else(|| self.long("sublocality"))
            .or_else(|| self.long("sublocality_level_1"))
    }

    /// The postal code.
    pub fn postal_code(&self) -> Option<&'a str> {
        self.long("postal_code")
    }

    /// The state (`administrative_area_level_1`).
    pub fn state(&self) -> Option<&'a str> {
        self.long("administrative_area_level_1")
    }

    /// The country's name.
    pub fn country(&self) -> Option<&'a str> {
        self.long("country")
    }

    /// The country's ISO code.
    pub fn country_code(&self) -> Option<&'a str> {
        self.first("country").map(|component| component.short_name.as_str())
    }

    /// Whether a component has `kind` among its types.
    pub fn has(&self, kind: &str) -> bool {
        self.first(kind).is_some()
    }

    /// The first component with `kind` among its types.
    pub fn first(&self, kind: &str) -> Option<&'a AddressComponent> {
        self.components
            .iter()
            .find(|component| component.types.iter().any(|candidate| candidate == kind))
    }

    fn long(&self, kind: &str) -> Option<&'a str> {
        self.first(kind).map(|component| component.long_name.as_str())
    }
}

/// A place's regular opening hours.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpeningHours {
    /// Open right now.
    pub is_open: bool,
    /// The weekly periods.
    pub periods: Vec<OpeningHourPeriod>,
}

impl OpeningHours {
    pub(crate) fn from_response(item: &Value) -> Result<Self, Warning> {
        Ok(Self {
            is_open: php::bool_cast(php::field(item, "openNow")),
            periods: php::items(php::field(item, "periods"))
                .iter()
                .map(|period| OpeningHourPeriod::from_response(&php::array_cast(period)))
                .collect::<Result<_, _>>()?,
        })
    }
}

/// One opening period.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpeningHourPeriod {
    /// The opening day (0 = Sunday … 6 = Saturday).
    pub day: i64,
    /// Opening time, `HHMM`.
    pub from: String,
    /// Closing time, `HHMM`.
    pub to: String,
    /// The opening hour.
    pub open_hour: i64,
    /// The opening minute.
    pub open_minute: i64,
    /// The closing hour.
    pub close_hour: i64,
    /// The closing minute.
    pub close_minute: i64,
}

impl OpeningHourPeriod {
    pub(crate) fn from_response(item: &Value) -> Result<Self, Warning> {
        let open = php::array_cast(php::field(item, "open"));
        let close = php::array_cast(php::field(item, "close"));
        let open_hour = php::int_cast(php::field(&open, "hour"))?;
        let open_minute = php::int_cast(php::field(&open, "minute"))?;
        let close_hour = php::int_cast(php::field(&close, "hour"))?;
        let close_minute = php::int_cast(php::field(&close, "minute"))?;
        Ok(Self {
            day: php::int_cast(php::field(&open, "day"))?,
            from: format!("{open_hour:02}{open_minute:02}"),
            to: format!("{close_hour:02}{close_minute:02}"),
            open_hour,
            open_minute,
            close_hour,
            close_minute,
        })
    }
}

/// One autocomplete suggestion.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutocompletePrediction {
    /// The full text.
    pub description: String,
    /// The place ID, for [`details`](crate::GooglePlacesApi::details).
    pub place_id: String,
    /// The place types.
    pub types: Vec<String>,
    /// The main part (the place's name).
    pub main_text: Option<String>,
    /// The rest (the area).
    pub secondary_text: Option<String>,
    /// The prediction as Google sent it.
    pub raw: Value,
}

impl AutocompletePrediction {
    pub(crate) fn from_response(item: &Value) -> Result<Self, Warning> {
        let text = php::array_cast(php::field(item, "text"));
        let structured = php::array_cast(php::field(item, "structuredFormat"));
        let main_text = php::array_cast(php::field(&structured, "mainText"));
        let secondary_text = php::array_cast(php::field(&structured, "secondaryText"));
        Ok(Self {
            description: php::string_cast(php::field(&text, "text"))?,
            place_id: php::string_cast(php::field(item, "placeId"))?,
            types: strings(php::field(item, "types"))?,
            main_text: optional_string(&main_text, "text")?,
            secondary_text: optional_string(&secondary_text, "text")?,
            raw: php::assoc(item),
        })
    }
}

/// One Geocoding API result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReverseGeocodingResult {
    /// The formatted address.
    pub address: String,
    /// The place ID.
    pub place_id: String,
    /// The point and viewport.
    pub geometry: Geometry,
    /// The result types.
    pub types: Vec<String>,
    /// The address components.
    pub components: Vec<AddressComponent>,
}

impl ReverseGeocodingResult {
    /// Maps a Geocoding API result: every field is required, as in the PHP twin.
    pub(crate) fn from_response(item: &Value) -> Result<Self, Warning> {
        Ok(Self {
            address: php::string_cast(php::require(item, "formatted_address")?)?,
            place_id: php::string_cast(php::require(item, "place_id")?)?,
            geometry: Geometry::from_response(&php::array_cast(php::require(item, "geometry")?))?,
            types: strings(php::require(item, "types")?)?,
            components: php::items(php::require(item, "address_components")?)
                .iter()
                .map(|component| AddressComponent::from_response(&php::array_cast(component)))
                .collect::<Result<_, _>>()?,
        })
    }

    /// The address components, with lookups by type.
    pub fn address_components(&self) -> AddressComponents<'_> {
        AddressComponents::new(&self.components)
    }
}
