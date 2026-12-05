//! The public halves of the PHP goldens: request strings, cache keys, photo URLs, human
//! distances and durations, travel modes (`strings.json`), every error message and the redactor
//! (`errors.json`), and the validation rules (`rules.json`).

mod common;

use enums_for_rust_laravel::Helpers;
use google_places_for_rust_laravel::data::{
    DetailsQuery, Distance, DistanceQuery, GeocodingQuery, Location, LocationDefinition, MatrixQuery,
    NearbySearchQuery, PhotoQuery, ReverseGeocodingQuery, TextSearchQuery,
};
use google_places_for_rust_laravel::{
    GooglePlacesApi, PlacesError, TravelMode, ValidCoordinates, ValidPlaceId, google_places, mask, redact,
};
use laravel::http::client;
use laravel::testing::prelude::*;
use laravel::validation::InputValue;
use serde_json::{Value, json};

const DIR: &str = env!("CARGO_MANIFEST_DIR");

fn golden(name: &str) -> Value {
    testing_for_rust_laravel::goldens::json(DIR, &format!("contract/{name}"))
}

fn keyless(text: &str) -> String {
    text.replace(&common::key(), "<KEY>")
}

fn location(pair: &Value) -> Location {
    Location::new(pair[0].as_f64().unwrap(), pair[1].as_f64().unwrap())
}

#[test]
fn locations_distances_durations_and_modes_read_as_the_php_twin() {
    let strings = golden("strings.json");
    for case in strings["locations"].as_array().unwrap() {
        let point = Location::new(case["latitude"].as_f64().unwrap(), case["longitude"].as_f64().unwrap());
        assert_eq!(point.to_request(), case["request"].as_str().unwrap(), "{case}");
    }
    for case in strings["meters"].as_array().unwrap() {
        assert_eq!(
            Distance::meters_to_human(case["meters"].as_i64().unwrap()),
            case["human"].as_str().unwrap(),
            "{case}"
        );
    }
    for case in strings["durations"].as_array().unwrap() {
        let distance = Distance::new(0, case["seconds"].as_i64().unwrap(), TravelMode::Driving);
        assert_eq!(
            distance.human_readable_duration,
            case["human"].as_str().unwrap(),
            "{case}"
        );
    }
    let modes: Vec<Value> = TravelMode::cases()
        .iter()
        .map(|mode| json!({"value": mode.as_str(), "routes": mode.routes_value(), "label": mode.label()}))
        .collect();
    assert_eq!(Value::Array(modes), strings["travel_modes"]);
}

#[laravel::test(app = common::create)]
async fn a_photo_url_carries_the_key_but_never_prints_it(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let api = google_places().await?;
    let api: &dyn GooglePlacesApi = &*api;
    for case in golden("strings.json")["photo_urls"].as_array().unwrap() {
        let url = api.photo_url(
            PhotoQuery::new(case["name"].as_str().unwrap())
                .size(case["width"].as_i64().unwrap(), case["height"].as_i64().unwrap()),
        )?;
        assert_eq!(keyless(url.expose()), case["url"].as_str().unwrap());
        for shown in [format!("{url}"), format!("{url:?}")] {
            assert!(!shown.contains(&common::key()), "{shown}");
            assert!(shown.contains("*iKey"), "{shown}");
        }
    }
    Ok(())
}

fn cache_app() -> Application {
    common::create_with(&[("GOOGLE_PLACES_CACHE", "true")])
}

/// Runs one `cache_keys` call so the action stores its answer.
async fn cached_call(api: &dyn GooglePlacesApi, endpoint: &str, call: &Value) -> Result<(), PlacesError> {
    let strings = |value: &Value| -> Vec<String> {
        value
            .as_array()
            .map_or_default(|items| items.iter().map(|item| item.as_str().unwrap().to_owned()).collect())
    };
    match endpoint {
        "details" => {
            let mut query = DetailsQuery::new(call["place"].as_str().unwrap());
            if call["fields"].is_array() {
                query = query.fields(strings(&call["fields"]));
            }
            if let Some(language) = call["language"].as_str() {
                query = query.in_language(language);
            }
            if let Some(token) = call["session_token"].as_str() {
                query = query.session_token(token);
            }
            api.details(query).await.map(drop)
        }
        "geocode" => api
            .geocode(
                ReverseGeocodingQuery::new(location(&call["location"])).result_types(strings(&call["result_types"])),
            )
            .await
            .map(drop),
        "geocodeAddress" => api
            .geocode_address(
                GeocodingQuery::new(call["address"].as_str().unwrap())
                    .in_region(call["region"].as_str().unwrap())
                    .filter_by(strings(&call["components"])),
            )
            .await
            .map(drop),
        "textSearch" => {
            let bias = &call["bias"]["circle"];
            api.text_search(
                TextSearchQuery::new(call["text"].as_str().unwrap())
                    .with_min_rating(call["min_rating"].as_f64().unwrap())
                    .open_now(call["open_now"].as_bool().unwrap())
                    .prefer_in_area(LocationDefinition::circle(
                        location(&bias["center"]),
                        bias["radius"].as_i64().unwrap(),
                    )),
            )
            .await
            .map(drop)
        }
        "nearbySearch" => api
            .nearby_search(
                NearbySearchQuery::new(location(&call["location"]))
                    .with_radius(call["radius"].as_i64().unwrap())
                    .within_types(strings(&call["included"])),
            )
            .await
            .map(drop),
        "distance" => api
            .distance(
                DistanceQuery::new(
                    location(&call["from"]),
                    call["to"].as_array().unwrap().iter().map(location).collect::<Vec<_>>(),
                )
                .walking(),
            )
            .await
            .map(drop),
        "computeMatrix" => api
            .compute_matrix(
                MatrixQuery::new(
                    call["origins"].as_array().unwrap().iter().map(location).collect(),
                    call["destinations"].as_array().unwrap().iter().map(location).collect(),
                )
                .departing_at(Some(call["departure"].as_str().unwrap().parse().unwrap())),
            )
            .await
            .map(drop),
        other => panic!("unknown endpoint {other}"),
    }
}

#[laravel::test(app = cache_app)]
async fn answers_are_cached_under_the_php_twins_keys(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let _http = client::fake()
        .with("*/geocode/json*", json!({"status": "ZERO_RESULTS", "results": []}))
        .with(
            "*computeRouteMatrix*",
            json!([
                {"originIndex": 0, "destinationIndex": 0, "condition": "ROUTE_EXISTS", "distanceMeters": 1, "duration": "1s"},
                {"originIndex": 0, "destinationIndex": 1, "condition": "ROUTE_EXISTS", "distanceMeters": 1, "duration": "1s"},
            ]),
        )
        .with("*", json!({}));
    let api = google_places().await?;
    let store = laravel::cache::manager().default_store()?;
    let cases = golden("strings.json")["cache_keys"].as_array().cloned().unwrap();
    assert_eq!(cases.len(), 8);
    for case in cases {
        let key = case["key"].as_str().unwrap();
        assert!(store.get::<Value>(key).await?.is_none(), "{key}");
        cached_call(&*api, case["endpoint"].as_str().unwrap(), &case["call"]).await?;
        assert!(
            store.get::<Value>(key).await?.is_some(),
            "{case} not cached under {key}"
        );
    }
    Ok(())
}

#[test]
fn every_message_reads_as_the_php_twin() {
    let messages = &golden("errors.json")["messages"];
    let cases = [
        ("missing_api_key", PlacesError::MissingApiKey),
        ("too_many_primary_types", PlacesError::TooManyPrimaryTypes { max: 5 }),
        ("too_many_region_codes", PlacesError::TooManyRegionCodes { max: 15 }),
        ("invalid_radius", PlacesError::InvalidRadius { min: 0, max: 50_000 }),
        (
            "route_not_found",
            PlacesError::RouteNotFound {
                origin: 0,
                destination: 1,
                condition: Some("ROUTE_NOT_FOUND".to_owned()),
            },
        ),
        (
            "route_not_found_unknown",
            PlacesError::RouteNotFound {
                origin: 0,
                destination: 0,
                condition: None,
            },
        ),
    ];
    for (name, error) in cases {
        assert_eq!(error.to_string(), messages[name].as_str().unwrap(), "{name}");
    }
    // The one Rust-only phrase: the message names the Rust API.
    assert_eq!(
        PlacesError::SessionFinished
            .to_string()
            .replace("google_places().session()", "GooglePlaces::session()"),
        messages["session_finished"].as_str().unwrap()
    );
}

#[test]
fn the_redactor_masks_as_the_php_twin() {
    let errors = golden("errors.json");
    for case in errors["redactions"].as_array().unwrap() {
        let redacted = redact(case["text"].as_str().unwrap(), case["key"].as_str());
        assert_eq!(keyless(&redacted), case["redacted"].as_str().unwrap(), "{case}");
    }
    for case in errors["masks"].as_array().unwrap() {
        assert_eq!(
            mask(case["secret"].as_str().unwrap()),
            case["mask"].as_str().unwrap(),
            "{case}"
        );
    }
}

fn line(key: &str) -> String {
    let lines: Value =
        serde_json::from_str(&std::fs::read_to_string(format!("{DIR}/resources/lang/en/validation.json")).unwrap())
            .unwrap();
    lines[key].as_str().unwrap().to_owned()
}

#[test]
fn the_rules_judge_as_the_php_twin() {
    let rules = golden("rules.json");
    for case in rules["coordinates"].as_array().unwrap() {
        let value: Value = serde_json::from_str(case["value"].as_str().unwrap()).unwrap();
        let input = InputValue::from(value);
        let errors: Vec<String> = ValidCoordinates::errors(Some(&input)).into_iter().map(line).collect();
        assert_eq!(json!(errors), case["errors"], "{case}");
    }
    for case in rules["place_ids"].as_array().unwrap() {
        let value: Value = serde_json::from_str(case["value"].as_str().unwrap()).unwrap();
        let input = InputValue::from(value);
        let errors: Vec<String> = if ValidPlaceId::passes(Some(&input)) {
            Vec::new()
        } else {
            vec![line("place_id")]
        };
        assert_eq!(json!(errors), case["errors"], "{case}");
    }
}

#[test]
fn no_result_or_event_carries_a_type_name() {
    use google_places_for_rust_laravel::data::{ApiCheckResult, DistanceMatrix, Place};
    use google_places_for_rust_laravel::{PlacesRequestFailed, PlacesResponseReceived};
    let values = [
        serde_json::to_value(Place::new("A")).unwrap(),
        serde_json::to_value(Distance::new(1450, 59, TravelMode::Walking)).unwrap(),
        serde_json::to_value(DistanceMatrix::empty(1, 1, TravelMode::Transit)).unwrap(),
        serde_json::to_value(ApiCheckResult::new("Routes API", true, "ok")).unwrap(),
        serde_json::to_value(PlacesResponseReceived {
            endpoint: "details".to_owned(),
            http_status: 200,
            google_status: None,
            duration_ms: Some(3),
        })
        .unwrap(),
        serde_json::to_value(PlacesRequestFailed {
            endpoint: "details".to_owned(),
            http_status: 403,
            google_status: Some("PERMISSION_DENIED".to_owned()),
            message: "denied".to_owned(),
        })
        .unwrap(),
    ];
    for value in &values {
        testing_for_rust_laravel::json::assert_no_class_names(value);
    }
}
