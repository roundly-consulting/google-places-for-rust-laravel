//! The host-facing seams: the `google-places:check` command, the `google_places` geolocation
//! provider and the translated validation rules.

mod common;

use geolocation_for_rust_laravel::{Coordinates, GeolocationApi, GeolocationError, GeolocationType, geolocation};
use google_places_for_rust_laravel::{DRIVER, GooglePlacesFake, ValidCoordinates, ValidPlaceId};
use laravel::http::client::{self, Request};
use laravel::testing::prelude::*;
use laravel::validation::{Rule, Rules};
use package_toolkit_for_rust_laravel::locale;
use serde_json::{Map, Value, json};

#[laravel::test(app = common::create)]
async fn the_check_command_reports_every_api(app: Application) -> laravel::Result<()> {
    let _http = client::fake().with(
        "*",
        client::sequence()
            .push(json!({"places": []}))
            .push(json!([]))
            .push(json!({"status": "ZERO_RESULTS", "results": []}))
            .push(json!({"places": []}))
            .push(
                client::response()
                    .status(400)
                    .json(json!({"error": {"status": "INVALID_ARGUMENT", "message": "bad"}})),
            )
            .push(client::failed_connection()),
    );
    app.command("google-places:check")
        .await
        .assert_successful()
        .assert_output_contains("Using API key ********iKey")
        .assert_output_contains("Routes API")
        .assert_error_output_contains("All configured Google APIs are enabled and reachable.");
    let failing = app.command("google-places:check").await;
    failing
        .assert_exit_code(1)
        .assert_output_contains("400 INVALID_ARGUMENT bad")
        .assert_output_contains("FAILED")
        .assert_error_output_contains("One or more Google APIs are not reachable or not enabled.");
    Ok(())
}

#[laravel::test]
async fn the_check_command_needs_a_key() -> laravel::Result<()> {
    let app = common::create_with(&[("GOOGLE_PLACES_API_KEY", "")]);
    app.command("google-places:check")
        .await
        .assert_exit_code(1)
        .assert_error_output_contains("No API key configured. Set GOOGLE_PLACES_API_KEY in your environment.");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_check_command_goes_through_the_fake(app: Application) -> laravel::Result<()> {
    let fake = GooglePlacesFake::install(&app);
    app.command("google-places:check").await.assert_successful();
    fake.assert_checked();
    Ok(())
}

fn geocoded() -> Value {
    json!({"status": "OK", "results": [{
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
            {"long_name": "Košický kraj", "short_name": "KI", "types": ["administrative_area_level_1"]},
            {"long_name": "040 01", "short_name": "040 01", "types": ["postal_code"]},
            {"long_name": "Slovakia", "short_name": "SK", "types": ["country", "political"]},
        ],
    }]})
}

#[laravel::test(app = common::create)]
async fn geolocation_resolves_points_and_addresses_through_google(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let http = client::fake().with("maps.googleapis.com/*", geocoded());
    let api = geolocation().await?;
    let api: &dyn GeolocationApi = &*api;
    assert!(api.is_registered(DRIVER));
    let scoped = api.provider(DRIVER);
    let point = scoped
        .locate_coordinates(Coordinates::new(48.7208, 21.2575)?)
        .await?
        .unwrap();
    assert_eq!(point.human_readable, "Hlavná 12, 040 01 Košice, Slovakia");
    assert_eq!(point.street, "12 Hlavná");
    assert_eq!(point.city, "Košice");
    assert_eq!(point.country_iso_code, "SK");
    assert_eq!(point.region, "Košický kraj");
    assert_eq!(point.postal_code, "040 01");
    assert_eq!(point.kind, GeolocationType::Geolocation);
    assert!((point.latitude - 48.7208).abs() < 1e-9);
    let address = scoped.locate_address("Hlavná 12, Košice").await?.unwrap();
    assert_eq!(address.city, "Košice");
    assert_eq!(scoped.locate_ip("8.8.8.8").await?, None);
    http.assert_sent(|request: &Request| request.url().contains("latlng=48.7208%2C21.2575"));
    http.assert_sent(|request: &Request| request.url().contains("address=Hlavn%C3%A1%2012%2C%20Ko%C5%A1ice"));
    http.assert_sent_count(2);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_refusal_is_a_miss_and_an_outage_moves_the_pipeline_on(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let _http = client::fake().with(
        "maps.googleapis.com/*",
        client::sequence()
            .push(json!({"status": "REQUEST_DENIED"}))
            .push(client::failed_connection()),
    );
    let api = geolocation().await?;
    let api: &dyn GeolocationApi = &*api;
    assert_eq!(api.provider(DRIVER).locate_address("x").await?, None);
    let outage = api.provider(DRIVER).locate_address("x").await;
    assert!(
        matches!(outage, Ok(None) | Err(GeolocationError::ProviderUnavailable { .. })),
        "{outage:?}"
    );
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_geolocation_provider_goes_through_the_fake(app: Application) -> laravel::Result<()> {
    let fake = GooglePlacesFake::install(&app);
    let api = geolocation().await?;
    let api: &dyn GeolocationApi = &*api;
    assert_eq!(api.provider(DRIVER).locate_address("x").await?, None);
    assert_eq!(
        api.provider(DRIVER)
            .locate_coordinates(Coordinates::new(1.0, 2.0)?)
            .await?,
        None
    );
    fake.assert_address_geocoded(Some("x"));
    fake.assert_geocoded();
    Ok(())
}

async fn validate(rule: Rule, value: Value) -> Result<(), String> {
    let mut input = Map::new();
    input.insert("point".to_owned(), value);
    Rules::new()
        .field("point", [rule])
        .validate(&input)
        .await
        .map_err(|error| format!("{error:?}"))
}

#[laravel::test(app = common::create)]
async fn the_rules_reject_in_the_current_language(app: Application) -> laravel::Result<()> {
    let _ = &app;
    validate(Rule::custom(ValidCoordinates), json!("48.1,17.1"))
        .await
        .unwrap();
    validate(Rule::custom(ValidPlaceId), json!("ChIJN1t_tDeuEmsRUsoyG83frY4"))
        .await
        .unwrap();
    let english = validate(Rule::custom(ValidCoordinates), json!([91, 181]))
        .await
        .unwrap_err();
    assert!(english.contains("latitude must be between -90 and 90."), "{english}");
    let place = validate(Rule::custom(ValidPlaceId), json!("has space"))
        .await
        .unwrap_err();
    assert!(place.contains("must be a valid Google Place ID."), "{place}");
    locale::set("sk");
    let slovak = validate(Rule::custom(ValidCoordinates), json!("nope"))
        .await
        .unwrap_err();
    assert!(!slovak.contains("must be a valid"), "{slovak}");
    let slovak = validate(Rule::custom(ValidPlaceId), json!(5)).await.unwrap_err();
    assert!(!slovak.contains("must be a valid"), "{slovak}");
    Ok(())
}
