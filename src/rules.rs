//! The validation rules (the PHP twin's `ValidCoordinates` and `ValidPlaceId`), with its
//! messages under `google-places::validation.*`.

use laravel::validation::InputValue;
use laravel::validation::{Field, RuleError, ValidationRule};
use package_toolkit_for_rust_laravel::translation;

use crate::php;

/// The field holds a latitude/longitude pair in range: `"48.1,17.1"`, a list `[48.1, 17.1]`, or
/// an object with `lat`/`latitude` and `lng`/`longitude`; each half a number or a numeric
/// string.
///
/// ```ignore
/// #[laravel::input(anyone)]
/// pub struct StoreBranch {
///     #[validate(required, ValidCoordinates)]
///     position: serde_json::Value,
/// }
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct ValidCoordinates;

impl ValidCoordinates {
    /// The failed checks, as `google-places::validation.*` keys: `coordinates` when the value
    /// isn't a pair, else `latitude` and/or `longitude` when out of range; empty when valid.
    pub fn errors(value: Option<&InputValue>) -> Vec<&'static str> {
        let (Some(latitude), Some(longitude)) = extract(value) else {
            return vec!["coordinates"];
        };
        let mut errors = Vec::new();
        if !(-90.0..=90.0).contains(&latitude) {
            errors.push("latitude");
        }
        if !(-180.0..=180.0).contains(&longitude) {
            errors.push("longitude");
        }
        errors
    }
}

impl ValidationRule for ValidCoordinates {
    // The trait's method is async; the check needs no await.
    #[allow(clippy::unused_async_trait_impl)]
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        // Laravel Rust keeps one message per rule: the PHP twin's first.
        match Self::errors(field.value).first() {
            None => Ok(()),
            Some(key) => Err(field.reject(message(key))),
        }
    }
}

/// The field is a Google Place ID: 6 to 512 letters, digits, `_` or `-`.
#[derive(Debug, Clone, Copy, Default)]
pub struct ValidPlaceId;

impl ValidPlaceId {
    /// Whether `value` is a place ID.
    pub fn passes(value: Option<&InputValue>) -> bool {
        let Some(id) = value.and_then(InputValue::as_str) else {
            return false;
        };
        (6..=512).contains(&id.len())
            && id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
    }
}

impl ValidationRule for ValidPlaceId {
    // The trait's method is async; the check needs no await.
    #[allow(clippy::unused_async_trait_impl)]
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        if Self::passes(field.value) {
            Ok(())
        } else {
            Err(field.reject(message("place_id")))
        }
    }
}

/// The `google-places::validation.{key}` message.
pub fn message(key: &str) -> String {
    translation::trans(&format!("{}::validation.{key}", crate::NAMESPACE))
}

fn entry<'a>(value: &'a InputValue, key: &str) -> Option<&'a InputValue> {
    if value.is_object() {
        value.get(key)
    } else {
        value
            .as_array()
            .and_then(|items| key.parse::<usize>().ok().and_then(|index| items.get(index)))
    }
    .filter(|found| !found.is_null())
}

/// `[$latitude, $longitude]` when both halves are numeric.
fn extract(value: Option<&InputValue>) -> (Option<f64>, Option<f64>) {
    let (latitude, longitude) = match value {
        Some(value) if value.as_str().is_some_and(|text| text.contains(',')) => {
            let (latitude, longitude) = value.as_str().and_then(|text| text.split_once(',')).unwrap_or_default();
            (numeric_str(latitude), numeric_str(longitude))
        }
        Some(value) if value.is_array() || value.is_object() => {
            let first = |keys: [&str; 3]| keys.iter().find_map(|key| entry(value, key));
            (
                first(["lat", "latitude", "0"]).and_then(number),
                first(["lng", "longitude", "1"]).and_then(number),
            )
        }
        _ => (None, None),
    };
    match (latitude, longitude) {
        (Some(latitude), Some(longitude)) => (Some(latitude), Some(longitude)),
        _ => (None, None),
    }
}

fn numeric_str(text: &str) -> Option<f64> {
    php::is_numeric_str(text).then(|| php::float_cast_str(text))
}

/// `is_numeric($half) ? (float) $half : null`.
fn number(half: &InputValue) -> Option<f64> {
    if let Some(number) = half.as_number() {
        return number.as_f64();
    }
    half.as_str().and_then(numeric_str)
}
