//! The PHP behaviours the wire formats, cache keys and mapped results depend on, reproduced
//! exactly: float strings (`(string) $float`, `json_encode`, `sprintf('%.12F')`), `round()`,
//! `is_numeric`, the loose casts the PHP twin applies to a response (`(string)`, `(int)`,
//! `(float)`, `(bool)`, `(array)`), `json_encode` itself, PHP's URL encoders and Carbon's short
//! human durations. Each is pinned by the goldens from the PHP twin.

use std::borrow::Cow;
use std::fmt::Write as _;

use serde_json::Value;

/// The whitespace PHP's numeric strings may start (and, since PHP 8, end) with.
const WHITESPACE: [char; 6] = [' ', '\t', '\n', '\r', '\u{0b}', '\u{0c}'];

/// A value PHP refuses with a warning (which Laravel turns into an exception): a missing array
/// key read directly, or an array cast to a string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Warning(pub String);

/// `(string) $float`: 14 significant digits (`precision = 14`), `E` notation outside
/// `1e-4 ..= 1e15`.
pub(crate) fn float_to_string(value: f64) -> String {
    if value.is_nan() {
        return "NAN".to_owned();
    }
    if value.is_infinite() {
        return if value > 0.0 { "INF" } else { "-INF" }.to_owned();
    }
    let (digits, decpt) = decimal_digits(&format!("{:.13e}", value.abs()));
    gcvt(value.is_sign_negative(), &digits, decpt, 14, 'E')
}

/// A finite float as `json_encode` writes it (`serialize_precision = -1`): the shortest digits
/// that read back the same, `e` notation outside `1e-4 ..= 1e17`, no `.0` on a whole number.
pub(crate) fn json_float(value: f64) -> String {
    let (digits, decpt) = decimal_digits(&format!("{:e}", value.abs()));
    gcvt(value.is_sign_negative(), &digits, decpt, 17, 'e')
}

/// The significant digits of a `{:e}`-formatted float, trailing zeros removed, and the position
/// of the decimal point (`0.d1d2… × 10^decpt`).
fn decimal_digits(formatted: &str) -> (String, i32) {
    let (mantissa, exponent) = formatted.split_once('e').unwrap_or((formatted, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let digits = digits.trim_end_matches('0');
    if digits.is_empty() {
        return ("0".to_owned(), 1);
    }
    (digits.to_owned(), exponent + 1)
}

/// `php_gcvt`: the digits in fixed notation, or exponential when the point is too far out.
fn gcvt(negative: bool, digits: &str, decpt: i32, ndigit: i32, exponent_char: char) -> String {
    let mut out = String::new();
    if negative {
        out.push('-');
    }
    if digits == "0" {
        out.push('0');
        return out;
    }
    if decpt < -3 || decpt > ndigit {
        let exponent = decpt - 1;
        let mut chars = digits.chars();
        if let Some(first) = chars.next() {
            out.push(first);
        }
        out.push('.');
        let rest: String = chars.collect();
        out.push_str(if rest.is_empty() { "0" } else { &rest });
        out.push(exponent_char);
        out.push(if exponent < 0 { '-' } else { '+' });
        out.push_str(&exponent.unsigned_abs().to_string());
    } else if decpt <= 0 {
        out.push_str("0.");
        for _ in decpt..0 {
            out.push('0');
        }
        out.push_str(digits);
    } else {
        let point = usize::try_from(decpt).unwrap_or(0);
        let integer: String = digits.chars().take(point).collect();
        out.push_str(&integer);
        for _ in integer.len()..point {
            out.push('0');
        }
        let fraction: String = digits.chars().skip(point).collect();
        if !fraction.is_empty() {
            out.push('.');
            out.push_str(&fraction);
        }
    }
    out
}

/// The PHP twin's `Location::decimal()`: `(string) $float`, but plain decimal digits where that
/// would use `E` notation (`sprintf('%.12F')` without trailing zeros), and never `-0`.
pub(crate) fn decimal(value: f64) -> String {
    let mut plain = float_to_string(value);
    if plain.contains(['e', 'E']) {
        let fixed = format!("{value:.12}");
        fixed.trim_end_matches('0').trim_end_matches('.').clone_into(&mut plain);
    }
    if plain == "-0" { "0".to_owned() } else { plain }
}

/// PHP 8.4+'s `round($value, $places)` (`PHP_ROUND_HALF_UP`): the integral part is taken at the
/// requested place, then rounded away from zero when the value reaches the half-way edge.
pub(crate) fn round(value: f64, places: i32) -> f64 {
    if !value.is_finite() || value == 0.0 {
        return value;
    }
    let exponent = 10_f64.powi(places.abs());
    let scale = |number: f64| {
        if places > 0 {
            number * exponent
        } else {
            number / exponent
        }
    };
    let unscale = |number: f64| {
        if places > 0 {
            number / exponent
        } else {
            number * exponent
        }
    };
    let scaled = scale(value);
    let (mut integral, next) = if value >= 0.0 {
        let floor = scaled.floor();
        (floor, floor + 1.0)
    } else {
        let ceil = scaled.ceil();
        (ceil, ceil - 1.0)
    };
    #[allow(clippy::float_cmp)] // PHP compares the exact values.
    if unscale(next) == value {
        integral = next;
    }
    if integral.abs() >= 1e16 {
        return value;
    }
    let edge = unscale(integral + 0.5_f64.copysign(integral)).abs();
    if value.abs() >= edge {
        integral += 1.0_f64.copysign(integral);
    }
    unscale(integral)
}

/// The length of the number at the start of `text` (sign, digits, fraction, exponent) and
/// whether it is an integer. `None` when no digit leads.
fn number_prefix(text: &str) -> Option<(usize, bool)> {
    let bytes = text.as_bytes();
    let mut end = 0;
    if matches!(bytes.first(), Some(b'+' | b'-')) {
        end = 1;
    }
    let digits_start = end;
    while bytes.get(end).is_some_and(u8::is_ascii_digit) {
        end += 1;
    }
    let mut integer = true;
    let mut seen_digit = end > digits_start;
    if bytes.get(end) == Some(&b'.') {
        let mut fraction_end = end + 1;
        while bytes.get(fraction_end).is_some_and(u8::is_ascii_digit) {
            fraction_end += 1;
        }
        if fraction_end > end + 1 || seen_digit {
            seen_digit |= fraction_end > end + 1;
            integer = false;
            end = fraction_end;
        }
    }
    if !seen_digit {
        return None;
    }
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let mut exponent_end = end + 1;
        if matches!(bytes.get(exponent_end), Some(b'+' | b'-')) {
            exponent_end += 1;
        }
        let exponent_digits = exponent_end;
        while bytes.get(exponent_end).is_some_and(u8::is_ascii_digit) {
            exponent_end += 1;
        }
        if exponent_end > exponent_digits {
            integer = false;
            end = exponent_end;
        }
    }
    Some((end, integer))
}

/// `is_numeric($string)`: optional surrounding whitespace around one whole number.
pub(crate) fn is_numeric_str(text: &str) -> bool {
    let trimmed = text.trim_start_matches(WHITESPACE);
    number_prefix(trimmed).is_some_and(|(end, _)| trimmed[end..].trim_end_matches(WHITESPACE).is_empty())
}

/// `(float) $string`: the leading number, `0` when none leads.
pub(crate) fn float_cast_str(raw: &str) -> f64 {
    let trimmed = raw.trim_start_matches(WHITESPACE);
    number_prefix(trimmed)
        .and_then(|(end, _)| trimmed[..end].parse::<f64>().ok())
        .unwrap_or(0.0)
}

/// `(int) $string`: the leading number, truncated, saturating out of range; `0` when none leads.
pub(crate) fn int_cast_str(raw: &str) -> i64 {
    let trimmed = raw.trim_start_matches(WHITESPACE);
    match number_prefix(trimmed) {
        None => 0,
        Some((end, true)) => {
            let prefix = &trimmed[..end];
            prefix
                .parse::<i64>()
                .unwrap_or(if prefix.starts_with('-') { i64::MIN } else { i64::MAX })
        }
        Some((end, false)) => {
            let value = trimmed[..end].parse::<f64>().unwrap_or(0.0);
            // A numeric string saturates where a float would not fit: PHP caps it the same way.
            #[allow(clippy::cast_possible_truncation)]
            let truncated = if value.is_nan() { 0 } else { value.trunc() as i64 };
            truncated
        }
    }
}

/// `(int) $float`. PHP warns about (and Laravel turns into an exception) a float no integer can
/// hold.
pub(crate) fn int_cast_float(value: f64) -> Result<i64, Warning> {
    // 2^63 is exactly representable; i64::MAX as f64 rounds up to it.
    const LIMIT: f64 = 9_223_372_036_854_775_808.0;
    if value.is_nan() || value >= LIMIT || value < -LIMIT {
        return Err(Warning(format!(
            "the float {} is not representable as an int",
            float_to_string(value)
        )));
    }
    #[allow(clippy::cast_possible_truncation)]
    Ok(value.trunc() as i64)
}

/// `(int) $value` for a decoded JSON value: an array is `1` unless empty.
pub(crate) fn int_cast(value: &Value) -> Result<i64, Warning> {
    match value {
        Value::Null => Ok(0),
        Value::Bool(flag) => Ok(i64::from(*flag)),
        Value::Number(number) => match number.as_i64() {
            Some(integer) => Ok(integer),
            None => int_cast_float(number.as_f64().unwrap_or(0.0)),
        },
        Value::String(text) => Ok(int_cast_str(text)),
        Value::Array(items) => Ok(i64::from(!items.is_empty())),
        Value::Object(map) => Ok(i64::from(!map.is_empty())),
    }
}

/// `(float) $value` for a decoded JSON value. An array is `1.0` unless empty, as in PHP.
pub(crate) fn float_cast(value: &Value) -> f64 {
    match value {
        Value::Null => 0.0,
        Value::Bool(flag) => f64::from(u8::from(*flag)),
        Value::Number(number) => number.as_f64().unwrap_or(0.0),
        Value::String(text) => float_cast_str(text),
        Value::Array(items) => f64::from(u8::from(!items.is_empty())),
        Value::Object(map) => f64::from(u8::from(!map.is_empty())),
    }
}

/// `(bool) $value` for a decoded JSON value.
pub(crate) fn bool_cast(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64().is_some_and(|float| float != 0.0),
        Value::String(text) => !text.is_empty() && text != "0",
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => !map.is_empty(),
    }
}

/// `(string) $value` (and `strval()`) for a decoded JSON value. PHP warns about (and Laravel
/// turns into an exception) an array cast to a string.
pub(crate) fn string_cast(value: &Value) -> Result<String, Warning> {
    match value {
        Value::Null => Ok(String::new()),
        Value::Bool(flag) => Ok(if *flag { "1" } else { "" }.to_owned()),
        Value::Number(number) => Ok(match number.as_i64() {
            Some(integer) => integer.to_string(),
            None => float_to_string(number.as_f64().unwrap_or(0.0)),
        }),
        Value::String(text) => Ok(text.clone()),
        Value::Array(_) | Value::Object(_) => Err(Warning("Array to string conversion".to_owned())),
    }
}

/// `(array) $value`: an array stays as it is, `null` is empty, and a scalar becomes `[$value]`.
pub(crate) fn array_cast(value: &Value) -> Cow<'_, Value> {
    match value {
        Value::Array(_) | Value::Object(_) => Cow::Borrowed(value),
        Value::Null => Cow::Owned(Value::Array(Vec::new())),
        scalar => Cow::Owned(Value::Array(vec![scalar.clone()])),
    }
}

/// `array_values((array) $value)`.
pub(crate) fn items(value: &Value) -> Vec<Value> {
    match value {
        Value::Null => Vec::new(),
        Value::Array(items) => items.clone(),
        Value::Object(map) => map.values().cloned().collect(),
        scalar => vec![scalar.clone()],
    }
}

/// `$array[$key]` on a decoded JSON array (an object by key, a list by index), `null` included.
pub(crate) fn get<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    match value {
        Value::Object(map) => map.get(key),
        Value::Array(items) => key.parse::<usize>().ok().and_then(|index| items.get(index)),
        _ => None,
    }
}

/// `is_array($value)`: a decoded JSON array or object.
pub(crate) fn is_array(value: &Value) -> bool {
    matches!(value, Value::Array(_) | Value::Object(_))
}

/// `null`, for a missing value read with `??`.
pub(crate) static NULL: Value = Value::Null;

/// `$array[$key] ?? null`, as a value: `null` when the key is missing.
pub(crate) fn field<'a>(value: &'a Value, key: &str) -> &'a Value {
    coalesce(value, key).unwrap_or(&NULL)
}

/// `$array[$key] ?? null`: [`get`] without `null`.
pub(crate) fn coalesce<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    get(value, key).filter(|found| !found.is_null())
}

/// `$array[$key]` read directly: PHP warns about a missing key.
pub(crate) fn require<'a>(value: &'a Value, key: &str) -> Result<&'a Value, Warning> {
    get(value, key).ok_or_else(|| Warning(format!("Undefined array key \"{key}\"")))
}

/// PHP's `trim()` with its default characters.
pub(crate) fn trim(text: &str) -> &str {
    text.trim_matches([' ', '\t', '\n', '\r', '\0', '\u{0b}'])
}

/// `rawurlencode()`: everything but letters, digits and `-_.~` percent-encoded.
pub(crate) fn rawurlencode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// `urlencode()`: as [`rawurlencode`], but a space is `+` and `~` is encoded.
pub(crate) fn urlencode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.') {
            out.push(char::from(byte));
        } else if byte == b' ' {
            out.push('+');
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// `rawurldecode()`: every `%XX` decoded (a `+` stays), as bytes.
pub(crate) fn rawurldecode(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while let Some(&byte) = bytes.get(index) {
        let decoded = (byte == b'%')
            .then(|| bytes.get(index + 1..index + 3))
            .flatten()
            .and_then(|hex| std::str::from_utf8(hex).ok())
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        if let Some(decoded) = decoded {
            out.push(decoded);
            index += 3;
        } else {
            out.push(byte);
            index += 1;
        }
    }
    out
}

/// `http_build_query($pairs)` (RFC 1738: `urlencode`d keys and values).
pub(crate) fn http_build_query(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(key, value)| format!("{}={}", urlencode(key), urlencode(value)))
        .collect::<Vec<_>>()
        .join("&")
}

/// `json_encode($value)` with PHP's default flags (escaped slashes and `\uXXXX` for non-ASCII),
/// for a value whose floats are `f64` numbers. A float that isn't finite (which `json_encode`
/// refuses) is written as `0`; callers refuse such values first.
pub(crate) fn json_encode(value: &Value) -> String {
    let mut out = String::new();
    write_json(value, &mut out);
    out
}

fn write_json(value: &Value, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(flag) => out.push_str(if *flag { "true" } else { "false" }),
        Value::Number(number) => {
            if number.is_f64() {
                let float = number.as_f64().unwrap_or(0.0);
                out.push_str(&if float.is_finite() {
                    json_float(float)
                } else {
                    "0".to_owned()
                });
            } else {
                out.push_str(&number.to_string());
            }
        }
        Value::String(text) => write_json_string(text, out),
        Value::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_json(item, out);
            }
            out.push(']');
        }
        Value::Object(map) => {
            out.push('{');
            for (index, (key, item)) in map.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_json_string(key, out);
                out.push(':');
                write_json(item, out);
            }
            out.push('}');
        }
    }
}

fn write_json_string(text: &str, out: &mut String) {
    out.push('"');
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '/' => out.push_str("\\/"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            character if u32::from(character) < 0x20 || u32::from(character) > 0x7f => {
                let mut units = [0_u16; 2];
                for unit in character.encode_utf16(&mut units) {
                    let _ = write!(out, "\\u{unit:04x}");
                }
            }
            character => out.push(character),
        }
    }
    out.push('"');
}

/// A decoded body as PHP's `json_decode($json, true)` holds it, so it encodes back the same:
/// an empty object is an empty array, and an object keyed `"0"`, `"1"`, … in order is a list.
pub(crate) fn assoc(value: &Value) -> Value {
    match value {
        Value::Array(items) => Value::Array(items.iter().map(assoc).collect()),
        Value::Object(map) => {
            let list = map.keys().enumerate().all(|(index, key)| *key == index.to_string());
            if list {
                Value::Array(map.values().map(assoc).collect())
            } else {
                Value::Object(map.iter().map(|(key, item)| (key.clone(), assoc(item))).collect())
            }
        }
        other => other.clone(),
    }
}

/// A float as a JSON number in a [`Value`], `null` when it isn't finite.
pub(crate) fn float_value(value: f64) -> Value {
    serde_json::Number::from_f64(value).map_or(Value::Null, Value::Number)
}

/// Carbon's `CarbonInterval::seconds($n)->cascade()->forHumans(short: true)`: every non-zero
/// unit from years down to seconds (a year of 12 months, a month of 4 weeks), the sign dropped,
/// `0s` for nothing.
pub(crate) fn short_duration(seconds: i64) -> String {
    const UNITS: [(u64, &str, &str); 7] = [
        (29_030_400, "yr", "yrs"),
        (2_419_200, "mo", "mos"),
        (604_800, "w", "w"),
        (86_400, "d", "d"),
        (3_600, "h", "h"),
        (60, "m", "m"),
        (1, "s", "s"),
    ];
    let mut rest = seconds.unsigned_abs();
    let mut parts = Vec::new();
    for (size, one, many) in UNITS {
        let count = rest / size;
        rest %= size;
        if count > 0 {
            parts.push(format!("{count}{}", if count == 1 { one } else { many }));
        }
    }
    if parts.is_empty() {
        "0s".to_owned()
    } else {
        parts.join(" ")
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn floats_follow_php() {
        assert_eq!(float_to_string(1.0), "1");
        assert_eq!(float_to_string(0.1 + 0.2), "0.3");
        assert_eq!(float_to_string(1e20), "1.0E+20");
        assert_eq!(float_to_string(f64::NAN), "NAN");
        assert_eq!(float_to_string(f64::INFINITY), "INF");
        assert_eq!(float_to_string(f64::NEG_INFINITY), "-INF");
        assert_eq!(json_float(1e-5), "1.0e-5");
        assert_eq!(decimal(-1e-13), "0");
        assert!((round(1.45, 1) - 1.5).abs() < f64::EPSILON);
        assert!((round(-2.5, 0) + 3.0).abs() < f64::EPSILON);
        assert!((round(1.0e17, 1) - 1.0e17).abs() < f64::EPSILON);
        assert!((round(2.5, -1) - 0.0).abs() < f64::EPSILON);
        assert!(round(f64::NAN, 1).is_nan());
    }

    #[test]
    fn casts_follow_php() {
        assert!(is_numeric_str(" 5 "));
        assert!(!is_numeric_str("."));
        assert!(!is_numeric_str("1e"));
        assert_eq!(int_cast_str("-99999999999999999999"), i64::MIN);
        assert_eq!(int_cast_str("1e30"), i64::MAX);
        assert_eq!(int_cast_str("x"), 0);
        assert!(int_cast_float(1e30).is_err());
        assert_eq!(int_cast(&json!(-2.9)), Ok(-2));
        assert_eq!(int_cast(&json!([1])), Ok(1));
        assert_eq!(int_cast(&json!({})), Ok(0));
        assert_eq!(int_cast(&json!(null)), Ok(0));
        assert!((float_cast(&json!([1])) - 1.0).abs() < f64::EPSILON);
        assert!((float_cast(&json!(null))).abs() < f64::EPSILON);
        assert!(bool_cast(&json!(0.5)));
        assert!(!bool_cast(&json!(null)));
        assert!(bool_cast(&json!({"a": 1})));
        assert_eq!(string_cast(&json!(1.5)).as_deref(), Ok("1.5"));
        assert!(string_cast(&json!({})).is_err());
        assert_eq!(items(&json!({"a": 1})), vec![json!(1)]);
        assert_eq!(array_cast(&json!(1)).into_owned(), json!([1]));
        assert_eq!(trim("\t x \0"), "x");
        assert_eq!(require(&json!({}), "a").unwrap_err().0, "Undefined array key \"a\"");
    }

    #[test]
    fn encoders_follow_php() {
        assert_eq!(rawurlencode("a b+c/d~"), "a%20b%2Bc%2Fd~");
        assert_eq!(urlencode("a b+c/d~"), "a+b%2Bc%2Fd%7E");
        assert_eq!(rawurldecode(b"%41+%zz%4"), b"A+%zz%4");
        assert_eq!(http_build_query(&[("a b", "c&d")]), "a+b=c%26d");
        let value =
            json!({"a": "\u{1}\u{8}\u{c}\n\r\t\\\"/", "b": [1.5, -2, null, false, 2.0], "c": "😀", "d": {}, "e": []});
        assert_eq!(
            json_encode(&value),
            r#"{"a":"\u0001\b\f\n\r\t\\\"\/","b":[1.5,-2,null,false,2],"c":"\ud83d\ude00","d":{},"e":[]}"#
        );
        assert_eq!(json_encode(&json!(f64::MAX)), "1.7976931348623157e+308");
        assert_eq!(float_value(f64::NAN), Value::Null);
        let mut infinite = serde_json::Map::new();
        infinite.insert(
            "x".to_owned(),
            Value::Number(serde_json::Number::from_f64(1.0).unwrap_or_else(|| 0.into())),
        );
        assert_eq!(json_encode(&Value::Object(infinite)), r#"{"x":1}"#);
        assert_eq!(short_duration(i64::MIN).split(' ').count(), 7);
    }
}
