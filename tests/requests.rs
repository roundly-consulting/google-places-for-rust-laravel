//! The `requests.json` golden: every scenario the PHP twin pins runs here against the same
//! recorded answers, and must send the same requests (method, URL with its query order, the
//! headers, the exact JSON body), dispatch the same events, and map to the same result or error.

mod common;

use google_places_for_rust_laravel::data::{
    AutocompleteQuery, DetailsQuery, DistanceQuery, GeocodingQuery, Location, LocationDefinition, MatrixQuery,
    NearbySearchQuery, PhotoQuery, ReverseGeocodingQuery, TextSearchQuery,
};
use google_places_for_rust_laravel::{
    GooglePlacesApi, PlacesError, PlacesRequestFailed, PlacesResponseReceived, TravelMode, google_places,
};
use laravel::http::client;
use laravel::time::Timestamp;
use serde::Serialize;
use serde_json::{Value, json};

const DIR: &str = env!("CARGO_MANIFEST_DIR");

fn golden() -> Vec<Value> {
    testing_for_rust_laravel::goldens::json(DIR, "contract/requests.json")
        .as_array()
        .cloned()
        .unwrap()
}

/// The PHP config key a scenario overrides, as this crate's environment variable.
fn env_for(key: &str, value: &Value) -> (String, String) {
    let name = match key {
        "key" => "GOOGLE_PLACES_API_KEY",
        "cache.enabled" => "GOOGLE_PLACES_CACHE",
        "http.retries" => "GOOGLE_PLACES_RETRIES",
        "hosts.places" => "GOOGLE_PLACES_HOST",
        "pagination.max_pages" => "GOOGLE_PLACES_MAX_PAGES",
        other => panic!("unmapped config key {other}"),
    };
    let value = match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    };
    (name.to_owned(), value)
}

fn location(pair: &Value) -> Location {
    Location::new(pair[0].as_f64().unwrap(), pair[1].as_f64().unwrap())
}

fn area(area: &Value) -> Option<LocationDefinition> {
    if area.is_null() {
        return None;
    }
    if let Some(circle) = area.get("circle") {
        return Some(LocationDefinition::circle(
            location(&circle["center"]),
            circle["radius"].as_i64().unwrap(),
        ));
    }
    Some(LocationDefinition::rectangle(
        location(&area["rectangle"]["low"]),
        location(&area["rectangle"]["high"]),
    ))
}

fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .map_or_default(|items| items.iter().map(|item| item.as_str().unwrap().to_owned()).collect())
}

fn text(value: &Value, default: &str) -> String {
    value.as_str().unwrap_or(default).to_owned()
}

fn departure(call: &Value) -> Option<Timestamp> {
    call["departure"].as_str().map(|text| text.parse().unwrap())
}

fn mode(call: &Value) -> TravelMode {
    text(&call["mode"], "driving").parse().unwrap()
}

fn text_query(call: &Value) -> TextSearchQuery {
    let mut query = TextSearchQuery::new(text(&call["text"], "")).in_language(text(&call["language"], "en"));
    if let Some(region) = call["region"].as_str() {
        query = query.in_region(region);
    }
    if let Some(size) = call["page_size"].as_i64() {
        query = query.take(size);
    }
    if let Some(kind) = call["included_type"].as_str() {
        query = query.of_type(kind);
    }
    if let Some(open) = call["open_now"].as_bool() {
        query = query.open_now(open);
    }
    if let Some(rating) = call["min_rating"].as_f64() {
        query = query.with_min_rating(rating);
    }
    query = query.with_price_levels(strings(&call["price_levels"]));
    if let Some(bias) = area(&call["bias"]) {
        query = query.prefer_in_area(bias);
    }
    if let Some(restriction) = area(&call["restriction"]) {
        query = query.restrict_to(restriction);
    }
    if let Some(rank) = call["rank"].as_str() {
        query = query.rank_by(rank);
    }
    if let Some(token) = call["page_token"].as_str() {
        query = query.with_page_token(token);
    }
    query.fresh(call["fresh"].as_bool().unwrap_or(false))
}

fn nearby_query(call: &Value) -> NearbySearchQuery {
    let mut query = NearbySearchQuery::new(location(&call["location"]))
        .with_radius(call["radius"].as_i64().unwrap_or(5000))
        .within_types(strings(&call["included"]))
        .excluding_types(strings(&call["excluded"]))
        .in_language(text(&call["language"], "en"))
        .fresh(call["fresh"].as_bool().unwrap_or(false));
    if let Some(max) = call["max"].as_i64() {
        query = query.take(max);
    }
    if let Some(rank) = call["rank"].as_str() {
        query = query.rank_by(rank);
    }
    query
}

fn encode<T: Serialize>(value: Result<T, PlacesError>) -> Result<Value, PlacesError> {
    value.map(|value| serde_json::to_value(value).unwrap())
}

/// One scenario call, through the helper the host uses.
// One arm per call kind of the golden.
#[allow(clippy::too_many_lines)]
async fn run(call: &Value) -> Result<Value, PlacesError> {
    let api = google_places().await.unwrap();
    let api: &dyn GooglePlacesApi = &*api;
    let fresh = call["fresh"].as_bool().unwrap_or(false);
    match call["kind"].as_str().unwrap() {
        "details" => {
            let mut query = DetailsQuery::new(text(&call["place"], ""))
                .in_language(text(&call["language"], "en"))
                .fresh(fresh);
            if call["fields"].is_array() {
                query = query.fields(strings(&call["fields"]));
            }
            if let Some(token) = call["session_token"].as_str() {
                query = query.session_token(token);
            }
            encode(api.details(query).await)
        }
        "autocomplete" => {
            let mut query = AutocompleteQuery::new(text(&call["input"], ""))
                .in_language(text(&call["language"], "en"))
                .of_type(strings(&call["types"]))
                .in_regions(strings(&call["regions"]))
                .from_origin(call.get("origin").map(location));
            if let Some(bias) = area(&call["bias"]) {
                query = query.prefer_in_area(bias);
            }
            if let Some(restriction) = area(&call["restriction"]) {
                query = query.restrict_to(restriction);
            }
            if let Some(token) = call["session_token"].as_str() {
                query = query.using_session_token(token);
            }
            encode(api.autocomplete(query).await)
        }
        "geocode" => encode(
            api.geocode(
                ReverseGeocodingQuery::new(location(&call["location"]))
                    .result_types(strings(&call["result_types"]))
                    .location_types(strings(&call["location_types"]))
                    .in_language(text(&call["language"], "en"))
                    .fresh(fresh),
            )
            .await,
        ),
        "geocode_address" => {
            let mut query = GeocodingQuery::new(text(&call["address"], ""))
                .in_language(text(&call["language"], "en"))
                .filter_by(strings(&call["components"]))
                .fresh(fresh);
            if let Some(region) = call["region"].as_str() {
                query = query.in_region(region);
            }
            encode(api.geocode_address(query).await)
        }
        "text_search" => encode(api.text_search(text_query(call)).await),
        "text_search_all" => encode(api.text_search_paginated(text_query(call)).all().await),
        "nearby_search" => encode(api.nearby_search(nearby_query(call)).await),
        "nearby_search_all" => encode(api.nearby_search_paginated(nearby_query(call)).all().await),
        "find_place" => encode(
            api.find_place(&text(&call["text"], ""), call.get("bias").map(location))
                .await,
        ),
        "distance" => {
            let from = location(&call["from"]);
            let query = if call["to"][0].is_array() {
                DistanceQuery::new(
                    from,
                    call["to"].as_array().unwrap().iter().map(location).collect::<Vec<_>>(),
                )
            } else {
                DistanceQuery::new(from, location(&call["to"]))
            };
            encode(
                api.distance(
                    query
                        .travelling_by(mode(call))
                        .departing_at(departure(call))
                        .fresh(fresh),
                )
                .await,
            )
        }
        "matrix" => {
            let origins = call["origins"].as_array().unwrap().iter().map(location).collect();
            let destinations = call["destinations"].as_array().unwrap().iter().map(location).collect();
            encode(
                api.compute_matrix(
                    MatrixQuery::new(origins, destinations)
                        .travelling_by(mode(call))
                        .departing_at(departure(call))
                        .fresh(fresh),
                )
                .await,
            )
        }
        "photo_uri" | "photo_contents" => {
            let query = PhotoQuery::new(text(&call["name"], "")).size(
                call["width"].as_i64().unwrap_or(1600),
                call["height"].as_i64().unwrap_or(1600),
            );
            if call["kind"] == "photo_uri" {
                encode(api.photo_uri(query).await)
            } else {
                encode(api.photo_contents(query).await.map(|bytes| base64(&bytes)))
            }
        }
        "check" => encode(api.check().await),
        other => panic!("unknown call {other}"),
    }
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let triple = chunk
            .iter()
            .enumerate()
            .fold(0_u32, |acc, (index, byte)| acc | (u32::from(*byte) << (16 - 8 * index)));
        for index in 0..4 {
            if index <= chunk.len() {
                out.push(char::from(ALPHABET[((triple >> (18 - 6 * index)) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Numbers compared as numbers: PHP writes `1` where serde writes `1.0`.
fn normalize(value: Value) -> Value {
    match value {
        Value::Number(number) => json!(number.as_f64().unwrap()),
        Value::Array(items) => Value::Array(items.into_iter().map(normalize).collect()),
        Value::Object(map) => Value::Object(map.into_iter().map(|(key, value)| (key, normalize(value))).collect()),
        other => other,
    }
}

fn keyless(text: &str) -> String {
    text.replace(&common::key(), "<KEY>")
}

/// The transport's own words after the prefix differ (cURL's against reqwest's), so an
/// unreachable Google is compared up to the reason.
const UNREACHABLE: &str = "Could not reach the Google Places API: ";

fn transport_neutral(mut value: Value) -> Value {
    {
        let field = "message";
        if let Some(Value::String(message)) = value.get_mut(field)
            && message.starts_with(UNREACHABLE)
        {
            UNREACHABLE.clone_into(message);
        }
    }
    value
}

fn error_json(error: &PlacesError) -> Value {
    json!({
        "message": keyless(&error.to_string()),
        "code": error.code(),
        "google_status": error.google_status(),
        "google_reason": error.google_reason(),
        "google_error_message": error.google_error_message().map(keyless),
        "rate_limited": error.is_rate_limited(),
        "denied": error.is_denied(),
        "unreachable": error.is_unreachable(),
        "invalid_request": error.is_invalid_request(),
    })
}

fn fake(responses: &[Value]) -> client::HttpFake {
    let mut sequence = client::sequence();
    for response in responses {
        sequence = if response == "connection" {
            sequence.push(client::failed_connection())
        } else {
            sequence.push(
                client::response()
                    .status(u16::try_from(response["status"].as_u64().unwrap_or(200)).unwrap())
                    .header("content-type", response["type"].as_str().unwrap_or("application/json"))
                    .body(response["body"].as_str().unwrap().to_owned()),
            )
        };
    }
    client::fake().with("*", sequence.when_empty(client::failed_connection()))
}

fn sent(http: &client::HttpFake) -> Value {
    // PHP records only the requests that got an answer.
    http.recorded()
        .iter()
        .map(|(request, _)| {
            let mut headers = serde_json::Map::new();
            for name in ["accept", "content-type", "x-goog-api-key", "x-goog-fieldmask"] {
                if let Some(value) = request.header(name) {
                    headers.insert(name.to_owned(), json!(keyless(value)));
                }
            }
            let get = request.method() == laravel::http::Method::GET;
            // PHP's `json_encode([])` writes no headers as a list.
            let headers = if headers.is_empty() {
                json!([])
            } else {
                Value::Object(headers)
            };
            json!({
                "method": request.method().as_str(),
                "url": keyless(request.url()),
                "headers": headers,
                "body": if get { Value::Null } else { json!(keyless(&String::from_utf8_lossy(request.body()))) },
            })
        })
        .collect()
}

#[laravel::test]
async fn every_scenario_sends_and_maps_as_the_php_twin() -> laravel::Result<()> {
    let cases = golden();
    assert_eq!(cases.len(), 59);
    let mut failures = Vec::new();
    for case in cases {
        let name = case["name"].as_str().unwrap().to_owned();
        let envs: Vec<(String, String)> = case["config"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(key, value)| env_for(key, value))
            .collect();
        let app = common::configure().with_envs(envs).create();
        let outcome = app.scope(async || {
            let http = fake(case["responses"].as_array().unwrap());
            let events = laravel::event::fake();
            let mut outcome = Ok(Value::Null);
            for _ in 0..case["repeat"].as_u64().unwrap() {
                outcome = run(&case["call"]).await;
            }

            assert_eq!(sent(&http), case["requests"], "[{name}] requests");

            let received: Vec<Value> = events
                .dispatched::<PlacesResponseReceived>()
                .iter()
                .map(|event| {
                    json!({"event": "received", "endpoint": event.endpoint, "http_status": event.http_status, "google_status": event.google_status})
                })
                .collect();
            let failed: Vec<Value> = events
                .dispatched::<PlacesRequestFailed>()
                .iter()
                .map(|event| {
                    json!({"event": "failed", "endpoint": event.endpoint, "http_status": event.http_status, "google_status": event.google_status, "message": keyless(&event.message)})
                })
                .collect();
            let expected = case["events"].as_array().unwrap();
            let of = |kind: &str| -> Vec<Value> { expected.iter().filter(|event| event["event"] == kind).cloned().collect() };
            assert_eq!(received, of("received"), "[{name}] received events");
            let neutral = |events: Vec<Value>| -> Vec<Value> { events.into_iter().map(transport_neutral).collect() };
            assert_eq!(neutral(failed), neutral(of("failed")), "[{name}] failed events");

            match outcome {
                Ok(result) => {
                    let expected = case["result"].as_str().unwrap_or_else(|| panic!("[{name}] expected an error, got {result}"));
                    let expected: Value = serde_json::from_str(expected).unwrap();
                    assert_eq!(normalize(result), normalize(expected), "[{name}] result");
                }
                Err(error) if case.get("malformed").is_some() => {
                    assert!(matches!(error, PlacesError::MalformedResponse { .. }), "[{name}] {error:?}");
                }
                Err(error) => {
                    assert!(case.get("error").is_some(), "[{name}] unexpected error {error:?}");
                    assert_eq!(
                        transport_neutral(error_json(&error)),
                        transport_neutral(case["error"].clone()),
                        "[{name}] error"
                    );
                }
            }
            Ok::<(), laravel::Error>(())
        });
        if let Err(panic) = futures_util::FutureExt::catch_unwind(std::panic::AssertUnwindSafe(outcome)).await {
            let message = panic
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| panic.downcast_ref::<&str>().map(|text| (*text).to_owned()))
                .unwrap_or_default();
            failures.push(message);
        }
    }
    assert!(
        failures.is_empty(),
        "{} scenario(s) differ:\n{}",
        failures.len(),
        failures.join("\n\n")
    );
    Ok(())
}
