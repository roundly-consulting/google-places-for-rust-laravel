use laravel::time::Timestamp;
use serde_json::{Map, Value, json};

use crate::data::{Location, LocationDefinition};
use crate::{PlacesError, TravelMode};

/// The most primary types an autocomplete query may ask for.
pub const MAX_PRIMARY_TYPES: usize = 5;

/// The most region codes an autocomplete query may ask for.
pub const MAX_REGION_CODES: usize = 15;

/// What [`details`](crate::GooglePlacesApi::details) looks up.
#[derive(Debug, Clone, PartialEq)]
pub struct DetailsQuery {
    /// The place ID.
    pub place: String,
    /// Field-mask override (Places API (New) field names); `None` uses the configured mask.
    pub fields: Option<Vec<String>>,
    /// The language (`en` by default).
    pub language: String,
    /// The autocomplete session token the lookup closes.
    pub session_token: Option<String>,
    /// Skip the cache read, ask Google and write the answer back.
    pub fresh: bool,
}

impl DetailsQuery {
    /// The details of `place`, in English, with the configured field mask.
    pub fn new(place: impl Into<String>) -> Self {
        Self {
            place: place.into(),
            fields: None,
            language: "en".to_owned(),
            session_token: None,
            fresh: false,
        }
    }

    /// Only these fields.
    #[must_use]
    pub fn fields<S: Into<String>>(mut self, fields: impl IntoIterator<Item = S>) -> Self {
        self.fields = Some(fields.into_iter().map(Into::into).collect());
        self
    }

    /// In this language.
    #[must_use]
    pub fn in_language(mut self, language: impl Into<String>) -> Self {
        self.language = language.into();
        self
    }

    /// Closing this autocomplete session.
    #[must_use]
    pub fn session_token(mut self, token: impl Into<String>) -> Self {
        self.session_token = Some(token.into());
        self
    }

    /// Skip the cache read for this lookup (the flag never reaches Google or the cache key).
    #[must_use]
    pub fn fresh(mut self, fresh: bool) -> Self {
        self.fresh = fresh;
        self
    }

    /// The `X-Goog-FieldMask` value, or `None` for the configured default.
    pub fn field_mask(&self) -> Option<String> {
        self.fields.as_ref().map(|fields| fields.join(","))
    }

    /// The query parameters of `GET /v1/places/{placeId}`.
    pub fn to_request(&self) -> Vec<(&'static str, String)> {
        let mut query = vec![("languageCode", self.language.clone())];
        if let Some(token) = &self.session_token {
            query.push(("sessionToken", token.clone()));
        }
        query
    }
}

impl From<&str> for DetailsQuery {
    fn from(place: &str) -> Self {
        Self::new(place)
    }
}

impl From<String> for DetailsQuery {
    fn from(place: String) -> Self {
        Self::new(place)
    }
}

/// What [`autocomplete`](crate::GooglePlacesApi::autocomplete) completes.
#[derive(Debug, Clone, PartialEq)]
pub struct AutocompleteQuery {
    /// The text typed so far.
    pub input: String,
    /// The language (`en` by default).
    pub language: String,
    /// Up to five primary types.
    pub included_primary_types: Vec<String>,
    /// The area to prefer.
    pub location_bias: Option<LocationDefinition>,
    /// The area to stay in.
    pub location_restriction: Option<LocationDefinition>,
    /// Up to fifteen region codes.
    pub included_region_codes: Vec<String>,
    /// Where distances are measured from.
    pub origin: Option<Location>,
    /// The session token that ties the predictions to one billed details lookup.
    pub session_token: Option<String>,
}

impl AutocompleteQuery {
    /// Complete `input`, in English.
    pub fn new(input: impl Into<String>) -> Self {
        Self {
            input: input.into(),
            language: "en".to_owned(),
            included_primary_types: Vec::new(),
            location_bias: None,
            location_restriction: None,
            included_region_codes: Vec::new(),
            origin: None,
            session_token: None,
        }
    }

    /// With this input.
    #[must_use]
    pub fn with_input(mut self, input: impl Into<String>) -> Self {
        self.input = input.into();
        self
    }

    /// In this language.
    #[must_use]
    pub fn in_language(mut self, language: impl Into<String>) -> Self {
        self.language = language.into();
        self
    }

    /// Only these primary types (at most five).
    #[must_use]
    pub fn of_type<S: Into<String>>(mut self, types: impl IntoIterator<Item = S>) -> Self {
        self.included_primary_types = types.into_iter().map(Into::into).collect();
        self
    }

    /// Prefer this area.
    #[must_use]
    pub fn prefer_in_area(mut self, area: LocationDefinition) -> Self {
        self.location_bias = Some(area);
        self
    }

    /// Stay in this area.
    #[must_use]
    pub fn restrict_to(mut self, area: LocationDefinition) -> Self {
        self.location_restriction = Some(area);
        self
    }

    /// Only these regions (at most fifteen).
    #[must_use]
    pub fn in_regions<S: Into<String>>(mut self, codes: impl IntoIterator<Item = S>) -> Self {
        self.included_region_codes = codes.into_iter().map(Into::into).collect();
        self
    }

    /// Measure distances from `origin`.
    #[must_use]
    pub fn from_origin(mut self, origin: Option<Location>) -> Self {
        self.origin = origin;
        self
    }

    /// In this session.
    #[must_use]
    pub fn using_session_token(mut self, token: impl Into<String>) -> Self {
        self.session_token = Some(token.into());
        self
    }

    /// Prefer a circle of `radius` meters around a point.
    #[must_use]
    pub fn nearby(self, latitude: f64, longitude: f64, radius: i64) -> Self {
        self.prefer_in_area(LocationDefinition::circle(Location::new(latitude, longitude), radius))
    }

    /// Stay in the rectangle between two corners.
    #[must_use]
    pub fn within_bounds(self, low: Location, high: Location) -> Self {
        self.restrict_to(LocationDefinition::rectangle(low, high))
    }

    /// Refuses more primary types or region codes than Google allows.
    pub fn validate(&self) -> Result<(), PlacesError> {
        if self.included_primary_types.len() > MAX_PRIMARY_TYPES {
            return Err(PlacesError::TooManyPrimaryTypes { max: MAX_PRIMARY_TYPES });
        }
        if self.included_region_codes.len() > MAX_REGION_CODES {
            return Err(PlacesError::TooManyRegionCodes { max: MAX_REGION_CODES });
        }
        Ok(())
    }

    /// The `POST /v1/places:autocomplete` body.
    pub fn to_body(&self) -> Value {
        let mut body = Map::new();
        body.insert("input".to_owned(), json!(self.input));
        body.insert("languageCode".to_owned(), json!(self.language));
        if !self.included_primary_types.is_empty() {
            body.insert("includedPrimaryTypes".to_owned(), json!(self.included_primary_types));
        }
        if let Some(bias) = &self.location_bias {
            body.insert("locationBias".to_owned(), bias.to_value());
        }
        if let Some(restriction) = &self.location_restriction {
            body.insert("locationRestriction".to_owned(), restriction.to_value());
        }
        if !self.included_region_codes.is_empty() {
            body.insert("includedRegionCodes".to_owned(), json!(self.included_region_codes));
        }
        if let Some(origin) = self.origin {
            body.insert("origin".to_owned(), origin.to_value());
        }
        if let Some(token) = &self.session_token {
            body.insert("sessionToken".to_owned(), json!(token));
        }
        Value::Object(body)
    }

    pub(crate) fn ensure_finite(&self) -> Result<(), PlacesError> {
        for area in [&self.location_bias, &self.location_restriction].into_iter().flatten() {
            area.ensure_finite()?;
        }
        self.origin.map_or(Ok(()), |origin| origin.ensure_finite().map(drop))
    }
}

impl From<&str> for AutocompleteQuery {
    fn from(input: &str) -> Self {
        Self::new(input)
    }
}

impl From<String> for AutocompleteQuery {
    fn from(input: String) -> Self {
        Self::new(input)
    }
}

/// What [`text_search`](crate::GooglePlacesApi::text_search) searches for.
#[derive(Debug, Clone, PartialEq)]
pub struct TextSearchQuery {
    /// The search text.
    pub text_query: String,
    /// The language (`en` by default).
    pub language: String,
    /// The region code.
    pub region: Option<String>,
    /// Results per page.
    pub page_size: Option<i64>,
    /// Only this type.
    pub included_type: Option<String>,
    /// Only places open now (or, with `false`, sent as such).
    pub open_now: Option<bool>,
    /// The lowest rating.
    pub min_rating: Option<f64>,
    /// Only these price levels.
    pub price_levels: Vec<String>,
    /// The area to prefer.
    pub location_bias: Option<LocationDefinition>,
    /// The area to stay in.
    pub location_restriction: Option<LocationDefinition>,
    /// `RELEVANCE` or `DISTANCE`.
    pub rank_preference: Option<String>,
    /// The page to fetch.
    pub page_token: Option<String>,
    /// Skip the cache read, ask Google and write the answer back.
    pub fresh: bool,
}

impl TextSearchQuery {
    /// Search for `text`, in English.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text_query: text.into(),
            language: "en".to_owned(),
            region: None,
            page_size: None,
            included_type: None,
            open_now: None,
            min_rating: None,
            price_levels: Vec::new(),
            location_bias: None,
            location_restriction: None,
            rank_preference: None,
            page_token: None,
            fresh: false,
        }
    }

    /// With this text.
    #[must_use]
    pub fn with_text(mut self, text: impl Into<String>) -> Self {
        self.text_query = text.into();
        self
    }

    /// In this language.
    #[must_use]
    pub fn in_language(mut self, language: impl Into<String>) -> Self {
        self.language = language.into();
        self
    }

    /// In this region.
    #[must_use]
    pub fn in_region(mut self, region: impl Into<String>) -> Self {
        self.region = Some(region.into());
        self
    }

    /// At most this many results.
    #[must_use]
    pub fn take(mut self, page_size: i64) -> Self {
        self.page_size = Some(page_size);
        self
    }

    /// Only this type.
    #[must_use]
    pub fn of_type(mut self, included_type: impl Into<String>) -> Self {
        self.included_type = Some(included_type.into());
        self
    }

    /// Only places open now (`true`), or say so explicitly (`false`).
    #[must_use]
    pub fn open_now(mut self, open_now: bool) -> Self {
        self.open_now = Some(open_now);
        self
    }

    /// Rated at least this.
    #[must_use]
    pub fn with_min_rating(mut self, rating: f64) -> Self {
        self.min_rating = Some(rating);
        self
    }

    /// Only these price levels.
    #[must_use]
    pub fn with_price_levels<S: Into<String>>(mut self, levels: impl IntoIterator<Item = S>) -> Self {
        self.price_levels = levels.into_iter().map(Into::into).collect();
        self
    }

    /// Prefer this area.
    #[must_use]
    pub fn prefer_in_area(mut self, area: LocationDefinition) -> Self {
        self.location_bias = Some(area);
        self
    }

    /// Stay in this area.
    #[must_use]
    pub fn restrict_to(mut self, area: LocationDefinition) -> Self {
        self.location_restriction = Some(area);
        self
    }

    /// Rank by `RELEVANCE` or `DISTANCE`.
    #[must_use]
    pub fn rank_by(mut self, preference: impl Into<String>) -> Self {
        self.rank_preference = Some(preference.into());
        self
    }

    /// Prefer a circle of `radius` meters around a point.
    #[must_use]
    pub fn nearby(self, latitude: f64, longitude: f64, radius: i64) -> Self {
        self.prefer_in_area(LocationDefinition::circle(Location::new(latitude, longitude), radius))
    }

    /// Stay in the rectangle between two corners.
    #[must_use]
    pub fn within_bounds(self, low: Location, high: Location) -> Self {
        self.restrict_to(LocationDefinition::rectangle(low, high))
    }

    /// Fetch this page.
    #[must_use]
    pub fn with_page_token(mut self, token: impl Into<String>) -> Self {
        self.page_token = Some(token.into());
        self
    }

    /// Skip the cache read for this search.
    #[must_use]
    pub fn fresh(mut self, fresh: bool) -> Self {
        self.fresh = fresh;
        self
    }

    /// The `POST /v1/places:searchText` body.
    pub fn to_body(&self) -> Value {
        let mut body = Map::new();
        body.insert("textQuery".to_owned(), json!(self.text_query));
        body.insert("languageCode".to_owned(), json!(self.language));
        if let Some(region) = &self.region {
            body.insert("regionCode".to_owned(), json!(region));
        }
        if let Some(size) = self.page_size {
            body.insert("pageSize".to_owned(), json!(size));
        }
        if let Some(kind) = &self.included_type {
            body.insert("includedType".to_owned(), json!(kind));
        }
        if let Some(open) = self.open_now {
            body.insert("openNow".to_owned(), json!(open));
        }
        if let Some(rating) = self.min_rating {
            body.insert("minRating".to_owned(), crate::php::float_value(rating));
        }
        if !self.price_levels.is_empty() {
            body.insert("priceLevels".to_owned(), json!(self.price_levels));
        }
        if let Some(bias) = &self.location_bias {
            body.insert("locationBias".to_owned(), bias.to_value());
        }
        if let Some(restriction) = &self.location_restriction {
            body.insert("locationRestriction".to_owned(), restriction.to_value());
        }
        if let Some(rank) = &self.rank_preference {
            body.insert("rankPreference".to_owned(), json!(rank));
        }
        if let Some(token) = &self.page_token {
            body.insert("pageToken".to_owned(), json!(token));
        }
        Value::Object(body)
    }

    pub(crate) fn ensure_finite(&self) -> Result<(), PlacesError> {
        if self.min_rating.is_some_and(|rating| !rating.is_finite()) {
            return Err(PlacesError::InvalidArgument(
                "The minimum rating is not a finite number.".to_owned(),
            ));
        }
        for area in [&self.location_bias, &self.location_restriction].into_iter().flatten() {
            area.ensure_finite()?;
        }
        Ok(())
    }
}

impl From<&str> for TextSearchQuery {
    fn from(text: &str) -> Self {
        Self::new(text)
    }
}

impl From<String> for TextSearchQuery {
    fn from(text: String) -> Self {
        Self::new(text)
    }
}

/// The smallest nearby search radius in meters.
pub const MIN_RADIUS: i64 = 0;

/// The largest nearby search radius in meters.
pub const MAX_RADIUS: i64 = 50_000;

/// What [`nearby_search`](crate::GooglePlacesApi::nearby_search) searches.
#[derive(Debug, Clone, PartialEq)]
pub struct NearbySearchQuery {
    /// The center.
    pub location: Location,
    /// The radius in meters, 0 to 50 000.
    pub radius: i64,
    /// Only these types.
    pub included_types: Vec<String>,
    /// Not these types.
    pub excluded_types: Vec<String>,
    /// At most this many results.
    pub max_result_count: Option<i64>,
    /// `POPULARITY` or `DISTANCE`.
    pub rank_preference: Option<String>,
    /// The language (`en` by default).
    pub language: String,
    /// Skip the cache read, ask Google and write the answer back.
    pub fresh: bool,
}

impl NearbySearchQuery {
    /// Places within 5 000 m of `location`, in English.
    pub fn new(location: impl Into<Location>) -> Self {
        Self {
            location: location.into(),
            radius: 5000,
            included_types: Vec::new(),
            excluded_types: Vec::new(),
            max_result_count: None,
            rank_preference: None,
            language: "en".to_owned(),
            fresh: false,
        }
    }

    /// Within this many meters.
    #[must_use]
    pub fn with_radius(mut self, radius: i64) -> Self {
        self.radius = radius;
        self
    }

    /// Only these types.
    #[must_use]
    pub fn within_types<S: Into<String>>(mut self, types: impl IntoIterator<Item = S>) -> Self {
        self.included_types = types.into_iter().map(Into::into).collect();
        self
    }

    /// Not these types.
    #[must_use]
    pub fn excluding_types<S: Into<String>>(mut self, types: impl IntoIterator<Item = S>) -> Self {
        self.excluded_types = types.into_iter().map(Into::into).collect();
        self
    }

    /// At most this many results.
    #[must_use]
    pub fn take(mut self, count: i64) -> Self {
        self.max_result_count = Some(count);
        self
    }

    /// Rank by `POPULARITY` or `DISTANCE`.
    #[must_use]
    pub fn rank_by(mut self, preference: impl Into<String>) -> Self {
        self.rank_preference = Some(preference.into());
        self
    }

    /// In this language.
    #[must_use]
    pub fn in_language(mut self, language: impl Into<String>) -> Self {
        self.language = language.into();
        self
    }

    /// Skip the cache read for this search.
    #[must_use]
    pub fn fresh(mut self, fresh: bool) -> Self {
        self.fresh = fresh;
        self
    }

    /// Refuses a radius outside 0 to 50 000 meters.
    pub fn validate(&self) -> Result<(), PlacesError> {
        if (MIN_RADIUS..=MAX_RADIUS).contains(&self.radius) {
            Ok(())
        } else {
            Err(PlacesError::InvalidRadius {
                min: MIN_RADIUS,
                max: MAX_RADIUS,
            })
        }
    }

    /// The `POST /v1/places:searchNearby` body.
    pub fn to_body(&self) -> Value {
        let mut body = Map::new();
        body.insert("languageCode".to_owned(), json!(self.language));
        body.insert(
            "locationRestriction".to_owned(),
            json!({"circle": {"center": self.location.to_value(), "radius": self.radius}}),
        );
        if !self.included_types.is_empty() {
            body.insert("includedTypes".to_owned(), json!(self.included_types));
        }
        if !self.excluded_types.is_empty() {
            body.insert("excludedTypes".to_owned(), json!(self.excluded_types));
        }
        if let Some(count) = self.max_result_count {
            body.insert("maxResultCount".to_owned(), json!(count));
        }
        if let Some(rank) = &self.rank_preference {
            body.insert("rankPreference".to_owned(), json!(rank));
        }
        Value::Object(body)
    }
}

/// What [`geocode_address`](crate::GooglePlacesApi::geocode_address) geocodes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeocodingQuery {
    /// The address.
    pub address: String,
    /// The language (`en` by default).
    pub language: String,
    /// The region bias.
    pub region: Option<String>,
    /// Component filters (`country:SK`), joined with `|`.
    pub components: Vec<String>,
    /// Skip the cache read, ask Google and write the answer back.
    pub fresh: bool,
}

impl GeocodingQuery {
    /// Geocode `address`, in English.
    pub fn new(address: impl Into<String>) -> Self {
        Self {
            address: address.into(),
            language: "en".to_owned(),
            region: None,
            components: Vec::new(),
            fresh: false,
        }
    }

    /// With this address.
    #[must_use]
    pub fn with_address(mut self, address: impl Into<String>) -> Self {
        self.address = address.into();
        self
    }

    /// In this language.
    #[must_use]
    pub fn in_language(mut self, language: impl Into<String>) -> Self {
        self.language = language.into();
        self
    }

    /// Biased to this region.
    #[must_use]
    pub fn in_region(mut self, region: impl Into<String>) -> Self {
        self.region = Some(region.into());
        self
    }

    /// Filtered by these components.
    #[must_use]
    pub fn filter_by<S: Into<String>>(mut self, components: impl IntoIterator<Item = S>) -> Self {
        self.components = components.into_iter().map(Into::into).collect();
        self
    }

    /// Skip the cache read for this lookup.
    #[must_use]
    pub fn fresh(mut self, fresh: bool) -> Self {
        self.fresh = fresh;
        self
    }

    /// The `GET /geocode/json` query parameters (the key goes first, added by the client).
    pub fn to_request(&self) -> Vec<(&'static str, String)> {
        let mut query = vec![("address", self.address.clone()), ("language", self.language.clone())];
        if let Some(region) = &self.region {
            query.push(("region", region.clone()));
        }
        if !self.components.is_empty() {
            query.push(("components", self.components.join("|")));
        }
        query
    }
}

impl From<&str> for GeocodingQuery {
    fn from(address: &str) -> Self {
        Self::new(address)
    }
}

impl From<String> for GeocodingQuery {
    fn from(address: String) -> Self {
        Self::new(address)
    }
}

/// What [`geocode`](crate::GooglePlacesApi::geocode) reverse-geocodes.
#[derive(Debug, Clone, PartialEq)]
pub struct ReverseGeocodingQuery {
    /// The point.
    pub location: Location,
    /// Only these result types, joined with `|`.
    pub result_types: Vec<String>,
    /// Only these location types, joined with `|`.
    pub location_types: Vec<String>,
    /// The language (`en` by default).
    pub language: String,
    /// Skip the cache read, ask Google and write the answer back.
    pub fresh: bool,
}

impl ReverseGeocodingQuery {
    /// The addresses at `location`, in English.
    pub fn new(location: impl Into<Location>) -> Self {
        Self {
            location: location.into(),
            result_types: Vec::new(),
            location_types: Vec::new(),
            language: "en".to_owned(),
            fresh: false,
        }
    }

    /// Only these result types.
    #[must_use]
    pub fn result_types<S: Into<String>>(mut self, types: impl IntoIterator<Item = S>) -> Self {
        self.result_types = types.into_iter().map(Into::into).collect();
        self
    }

    /// Only these location types.
    #[must_use]
    pub fn location_types<S: Into<String>>(mut self, types: impl IntoIterator<Item = S>) -> Self {
        self.location_types = types.into_iter().map(Into::into).collect();
        self
    }

    /// In this language.
    #[must_use]
    pub fn in_language(mut self, language: impl Into<String>) -> Self {
        self.language = language.into();
        self
    }

    /// Skip the cache read for this lookup.
    #[must_use]
    pub fn fresh(mut self, fresh: bool) -> Self {
        self.fresh = fresh;
        self
    }

    /// The `GET /geocode/json` query parameters (the key goes first, added by the client).
    pub fn to_request(&self) -> Vec<(&'static str, String)> {
        let mut query = vec![
            ("latlng", self.location.to_request()),
            ("language", self.language.clone()),
        ];
        if !self.result_types.is_empty() {
            query.push(("result_type", self.result_types.join("|")));
        }
        if !self.location_types.is_empty() {
            query.push(("location_type", self.location_types.join("|")));
        }
        query
    }
}

impl From<Location> for ReverseGeocodingQuery {
    fn from(location: Location) -> Self {
        Self::new(location)
    }
}

impl From<(f64, f64)> for ReverseGeocodingQuery {
    fn from(point: (f64, f64)) -> Self {
        Self::new(point)
    }
}

/// Where a [`DistanceQuery`] goes: one destination, or several.
#[derive(Debug, Clone, PartialEq)]
pub enum Destination {
    /// One destination: the answer is one distance.
    One(Location),
    /// Several destinations: the answer has one distance each (one destination answers with a
    /// single distance, as in the PHP twin).
    Many(Vec<Location>),
}

impl From<Location> for Destination {
    fn from(location: Location) -> Self {
        Self::One(location)
    }
}

impl From<(f64, f64)> for Destination {
    fn from(point: (f64, f64)) -> Self {
        Self::One(point.into())
    }
}

impl From<Vec<Location>> for Destination {
    fn from(locations: Vec<Location>) -> Self {
        Self::Many(locations)
    }
}

/// What [`distance`](crate::GooglePlacesApi::distance) measures.
#[derive(Debug, Clone, PartialEq)]
pub struct DistanceQuery {
    /// The origin.
    pub from: Location,
    /// The destination(s).
    pub to: Destination,
    /// How the distance is travelled.
    pub travel_mode: TravelMode,
    /// Leave at this time (traffic-aware when driving).
    pub departure_at: Option<Timestamp>,
    /// Skip the cache read, ask Google and write the answer back.
    pub fresh: bool,
}

impl DistanceQuery {
    /// The driving distance from `from` to `to`.
    pub fn new(from: impl Into<Location>, to: impl Into<Destination>) -> Self {
        Self {
            from: from.into(),
            to: to.into(),
            travel_mode: TravelMode::Driving,
            departure_at: None,
            fresh: false,
        }
    }

    /// By car.
    #[must_use]
    pub fn driving(self) -> Self {
        self.travelling_by(TravelMode::Driving)
    }

    /// On foot.
    #[must_use]
    pub fn walking(self) -> Self {
        self.travelling_by(TravelMode::Walking)
    }

    /// By bicycle.
    #[must_use]
    pub fn bicycling(self) -> Self {
        self.travelling_by(TravelMode::Bicycling)
    }

    /// By public transport.
    #[must_use]
    pub fn transit(self) -> Self {
        self.travelling_by(TravelMode::Transit)
    }

    /// Travelling by `mode`.
    #[must_use]
    pub fn travelling_by(mut self, mode: TravelMode) -> Self {
        self.travel_mode = mode;
        self
    }

    /// Leaving at `departure_at`.
    #[must_use]
    pub fn departing_at(mut self, departure_at: Option<Timestamp>) -> Self {
        self.departure_at = departure_at;
        self
    }

    /// Skip the cache read for this distance.
    #[must_use]
    pub fn fresh(mut self, fresh: bool) -> Self {
        self.fresh = fresh;
        self
    }

    /// The `computeRouteMatrix` body.
    pub fn to_routes_body(&self) -> Value {
        let destinations = match &self.to {
            Destination::One(location) => vec![*location],
            Destination::Many(locations) => locations.clone(),
        };
        routes_body(&[self.from], &destinations, self.travel_mode, self.departure_at)
    }

    pub(crate) fn ensure_finite(&self) -> Result<(), PlacesError> {
        self.from.ensure_finite()?;
        match &self.to {
            Destination::One(location) => location.ensure_finite().map(drop),
            Destination::Many(locations) => locations
                .iter()
                .try_for_each(|location| location.ensure_finite().map(drop)),
        }
    }
}

/// What [`compute_matrix`](crate::GooglePlacesApi::compute_matrix) measures.
#[derive(Debug, Clone, PartialEq)]
pub struct MatrixQuery {
    /// The origins.
    pub origins: Vec<Location>,
    /// The destinations.
    pub destinations: Vec<Location>,
    /// How the distances are travelled.
    pub travel_mode: TravelMode,
    /// Leave at this time (traffic-aware when driving).
    pub departure_at: Option<Timestamp>,
    /// Skip the cache read, ask Google and write the answer back.
    pub fresh: bool,
}

impl MatrixQuery {
    /// The driving distance from every origin to every destination.
    pub fn new(origins: Vec<Location>, destinations: Vec<Location>) -> Self {
        Self {
            origins,
            destinations,
            travel_mode: TravelMode::Driving,
            departure_at: None,
            fresh: false,
        }
    }

    /// By car.
    #[must_use]
    pub fn driving(self) -> Self {
        self.travelling_by(TravelMode::Driving)
    }

    /// On foot.
    #[must_use]
    pub fn walking(self) -> Self {
        self.travelling_by(TravelMode::Walking)
    }

    /// By bicycle.
    #[must_use]
    pub fn bicycling(self) -> Self {
        self.travelling_by(TravelMode::Bicycling)
    }

    /// By public transport.
    #[must_use]
    pub fn transit(self) -> Self {
        self.travelling_by(TravelMode::Transit)
    }

    /// Travelling by `mode`.
    #[must_use]
    pub fn travelling_by(mut self, mode: TravelMode) -> Self {
        self.travel_mode = mode;
        self
    }

    /// Leaving at `departure_at`.
    #[must_use]
    pub fn departing_at(mut self, departure_at: Option<Timestamp>) -> Self {
        self.departure_at = departure_at;
        self
    }

    /// Skip the cache read for this matrix.
    #[must_use]
    pub fn fresh(mut self, fresh: bool) -> Self {
        self.fresh = fresh;
        self
    }

    /// The `computeRouteMatrix` body.
    pub fn to_routes_body(&self) -> Value {
        routes_body(&self.origins, &self.destinations, self.travel_mode, self.departure_at)
    }

    pub(crate) fn ensure_finite(&self) -> Result<(), PlacesError> {
        self.origins
            .iter()
            .chain(&self.destinations)
            .try_for_each(|location| location.ensure_finite().map(drop))
    }
}

fn routes_body(
    origins: &[Location],
    destinations: &[Location],
    mode: TravelMode,
    departure: Option<Timestamp>,
) -> Value {
    let waypoints = |locations: &[Location]| -> Vec<Value> {
        locations
            .iter()
            .map(|location| json!({"waypoint": {"location": {"latLng": location.to_value()}}}))
            .collect()
    };
    let mut body = Map::new();
    body.insert("origins".to_owned(), Value::Array(waypoints(origins)));
    body.insert("destinations".to_owned(), Value::Array(waypoints(destinations)));
    body.insert("travelMode".to_owned(), json!(mode.routes_value()));
    if let Some(departure) = departure {
        // Carbon's `toIso8601ZuluString()`: whole seconds, `Z`.
        body.insert(
            "departureTime".to_owned(),
            json!(departure.strftime("%Y-%m-%dT%H:%M:%SZ").to_string()),
        );
        if mode == TravelMode::Driving {
            body.insert("routingPreference".to_owned(), json!("TRAFFIC_AWARE"));
        }
    }
    Value::Object(body)
}
