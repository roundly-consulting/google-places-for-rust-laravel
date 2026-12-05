//! The PHP twin's goldens that pin crate-internal behaviour: the DTO mapping over loose provider
//! input (`mapping.json`), how a refusal is classified (`errors.json`) and the byte-exact
//! `json_encode` of every result (`wire.json`).

use serde::Serialize;
use serde_json::{Value, json};

use crate::data::{
    AddressComponent, AddressComponents, ApiCheckResult, AutocompletePrediction, Distance, DistanceMatrix, Geometry,
    MatrixElement, MultipleDistances, OpeningHourPeriod, OpeningHours, PhotoQuery, Place, ReverseGeocodingResult,
    SearchPage,
};
use crate::error::ApiFailure;
use crate::php::{self, Warning};
use crate::{PlacesError, TravelMode};

fn golden(name: &str) -> Value {
    testing_for_rust_laravel::goldens::json(env!("CARGO_MANIFEST_DIR"), &format!("contract/{name}"))
}

/// `json_encode` of a DTO, as PHP writes it.
fn encode<T: Serialize>(value: &T) -> String {
    php::json_encode(&serde_json::to_value(value).unwrap())
}

fn key() -> String {
    ["Google", "Api", "Key"].concat()
}

fn keyless(text: &str) -> String {
    text.replace(&key(), "<KEY>")
}

fn map(kind: &str, input: &Value) -> Result<String, Warning> {
    let items = || php::items(input);
    Ok(match kind {
        "place" => encode(&Place::from_response(input)?),
        "geometry" => encode(&Geometry::from_response(input)?),
        "prediction" => encode(&AutocompletePrediction::from_response(input)?),
        "reverse_result" => encode(&ReverseGeocodingResult::from_response(input)?),
        "distance" => encode(&Distance::from_routes_element(input, TravelMode::Bicycling)?),
        "matrix_element" => encode(&MatrixElement::from_routes_element(input, TravelMode::Driving)?),
        "matrix" => encode(&DistanceMatrix::from_routes_elements(
            &items(),
            2,
            2,
            TravelMode::Walking,
        )?),
        "multiple_distances" => encode(&MultipleDistances::from_routes_elements(&items(), TravelMode::Transit)?),
        "period" => encode(&OpeningHourPeriod::from_response(input)?),
        "hours" => encode(&OpeningHours::from_response(input)?),
        "component" => encode(&AddressComponent::from_response(input)?),
        "place_component" => encode(&AddressComponent::from_place(input)?),
        other => panic!("unknown mapping {other}"),
    })
}

#[test]
fn the_dtos_map_loose_input_as_the_php_twin() {
    let mapping = golden("mapping.json");
    let mut checked = 0;
    for (kind, vectors) in mapping.as_object().unwrap() {
        for vector in vectors.as_array().unwrap() {
            let input: Value = serde_json::from_str(vector["input"].as_str().unwrap()).unwrap();
            let mapped = map(kind, &input);
            if vector.get("malformed").is_some() {
                assert!(mapped.is_err(), "[{kind}] {input} should be malformed, got {mapped:?}");
            } else {
                assert_eq!(mapped.as_deref().ok(), vector["output"].as_str(), "[{kind}] {input}");
            }
            checked += 1;
        }
    }
    assert_eq!(checked, 74);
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

#[test]
fn refusals_are_read_and_classified_as_the_php_twin() {
    let errors = golden("errors.json");
    let responses = errors["responses"].as_array().unwrap();
    assert_eq!(responses.len(), 21);
    for response in responses {
        let status = u16::try_from(response["status"].as_u64().unwrap()).unwrap();
        let body = response["body"].as_str().unwrap().replace("<KEY>", &key());
        let json = serde_json::from_str::<Value>(&body).ok();
        let error = PlacesError::Api(Box::new(ApiFailure::from_response(
            status,
            &body,
            json.as_ref(),
            Some(&key()),
        )));
        assert_eq!(error_json(&error), response["error"], "{body}");
    }
}

#[test]
fn the_rate_limit_and_unreachable_errors_read_as_the_php_twin() {
    let messages = &golden("errors.json")["messages"];
    let limited = PlacesError::RateLimitExceeded {
        surface: "geocoding".to_owned(),
        retry_after_seconds: 3,
    };
    assert_eq!(error_json(&limited), messages["rate_limit_exceeded"]);
    let unreachable = PlacesError::unreachable(&format!(
        "cURL error 28: timed out for https://maps.test/geocode/json?key={}",
        key()
    ));
    assert_eq!(keyless(&unreachable.to_string()), messages["connection_failed"]);
}

// One golden file, one walk through it.
#[allow(clippy::too_many_lines)]
#[test]
fn every_result_encodes_as_the_php_twin() {
    let wire = golden("wire.json");
    let geocoded = json!({
        "formatted_address": "Hlavná 12, 040 01 Košice, Slovakia",
        "place_id": "geo-1",
        "geometry": {
            "location": {"lat": 48.7208, "lng": 21.2575},
            "viewport": {"northeast": {"lat": 48.73, "lng": 21.27}, "southwest": {"lat": 48.71, "lng": 21.25}},
        },
        "types": ["street_address"],
        "address_components": [
            {"long_name": "12", "short_name": "12", "types": ["street_number"]},
            {"long_name": "Hlavná", "short_name": "Hlavná", "types": ["route"]},
            {"long_name": "Košice", "short_name": "KE", "types": ["locality", "political"]},
            {"long_name": "040 01", "short_name": "040 01", "types": ["postal_code"]},
            {"long_name": "Slovakia", "short_name": "SK", "types": ["country", "political"]},
        ],
    });
    let mapping = golden("mapping.json");
    let place_input: Value = serde_json::from_str(mapping["place"][0]["input"].as_str().unwrap()).unwrap();
    let place = Place::from_response(&place_input).unwrap();

    let cases: [(&str, String); 10] = [
        ("place", encode(&place)),
        ("bare_place", encode(&Place::new("Bare"))),
        (
            "reverse_result",
            encode(&ReverseGeocodingResult::from_response(&geocoded).unwrap()),
        ),
        (
            "prediction",
            encode(&AutocompletePrediction::from_response(&json!({"placeId": "p1", "text": {"text": "Café / Roma"}})).unwrap()),
        ),
        (
            "distance",
            encode(
                &Distance::from_routes_element(&json!({"distanceMeters": 1450, "duration": "3725s"}), TravelMode::Walking)
                    .unwrap(),
            ),
        ),
        (
            "multiple_distances",
            encode(
                &MultipleDistances::from_routes_elements(
                    &[json!({"distanceMeters": 1, "duration": "1s"})],
                    TravelMode::Transit,
                )
                .unwrap(),
            ),
        ),
        (
            "matrix",
            encode(
                &DistanceMatrix::from_routes_elements(
                    &[
                        json!({"originIndex": 0, "destinationIndex": 0, "distanceMeters": 1, "duration": "1s", "condition": "ROUTE_EXISTS"}),
                        json!({"originIndex": 0, "destinationIndex": 1, "condition": "ROUTE_NOT_FOUND", "status": {"code": 5}}),
                    ],
                    1,
                    2,
                    TravelMode::Driving,
                )
                .unwrap(),
            ),
        ),
        (
            "search_page",
            encode(&SearchPage {
                places: vec![Place::new("A")],
                next_page_token: Some("token".to_owned()),
            }),
        ),
        (
            "check_result",
            encode(&ApiCheckResult::new("Routes API", false, "400 INVALID_ARGUMENT")),
        ),
        (
            "photo_query",
            encode(&PhotoQuery {
                contents: false,
                ..PhotoQuery::new("places/p/photos/a").size(400, 300)
            }),
        ),
    ];
    for (name, encoded) in cases {
        assert_eq!(Some(encoded.as_str()), wire[name].as_str(), "[{name}]");
    }

    let components = AddressComponents::new(&place.address_components);
    assert_eq!(
        json!({
            "street_number": components.street_number(),
            "street": components.street(),
            "city": components.city(),
            "postal_code": components.postal_code(),
            "state": components.state(),
            "country": components.country(),
            "country_code": components.country_code(),
            "has_route": components.has("route"),
            "has_postal_town": components.has("postal_town"),
        }),
        wire["components"]
    );
    assert_eq!(
        json!({
            "is_open_now": place.is_open_now(),
            "primary_type": place.primary_type(),
            "primary_type_fallback": Place::from_response(&json!({"types": ["museum", "park"]})).unwrap().primary_type(),
            "primary_type_none": Place::from_response(&json!([])).unwrap().primary_type(),
            "monday": encode(&place.opening_hours_for(1)),
            "sunday": encode(&place.opening_hours_for(0)),
            "coordinates": encode(&place.coordinates()),
        }),
        wire["helpers"]
    );
}
