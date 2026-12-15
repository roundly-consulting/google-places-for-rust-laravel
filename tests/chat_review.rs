//! Regression pins for the claude.ai chat review (2026-12-15).

mod common;

use geolocation_for_rust_laravel::{Coordinates, GeolocationApi, GeolocationError, geolocation};
use google_places_for_rust_laravel::data::{
    AutocompletePrediction, AutocompleteQuery, DistanceQuery, Location, LocationDefinition, MatrixQuery,
    NearbySearchQuery, PhotoQuery, TextSearchQuery,
};
use google_places_for_rust_laravel::{DRIVER, GooglePlacesApi, GooglePlacesFake, PlacesError, google_places, redact};
use laravel::http::client;
use laravel::testing::prelude::*;
use serde_json::json;

fn prediction(id: &str) -> AutocompletePrediction {
    AutocompletePrediction {
        description: id.to_owned(),
        place_id: id.to_owned(),
        types: Vec::new(),
        main_text: None,
        secondary_text: None,
        raw: json!([]),
    }
}

// #1: the handles a fake hands out go through that fake, not the container.
#[laravel::test(app = common::create)]
async fn f1_handles_from_a_fake_go_through_that_fake(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let http = client::fake();
    let fake = GooglePlacesFake::new();
    fake.with_autocomplete(vec![prediction("p1")])
        .with_photo(b"JPEG".to_vec(), None);

    let mut session = fake.session(Some("tok".to_owned()));
    assert_eq!(session.autocomplete("ro").await?[0].place_id, "p1");
    session.details("p1").await?;
    fake.matrix(vec![Location::new(1.0, 2.0)], vec![Location::new(3.0, 4.0)])
        .walking()
        .await?;
    assert_eq!(
        fake.photo(PhotoQuery::new("places/p1/photos/a")).contents().await?,
        b"JPEG"
    );

    http.assert_nothing_sent();
    assert_eq!(fake.autocompleted()[0].session_token.as_deref(), Some("tok"));
    fake.assert_details_requested(Some("p1"));
    fake.assert_matrix_computed();
    fake.assert_photo_requested(Some("places/p1/photos/a"));
    Ok(())
}

#[tokio::test]
async fn f1_handles_from_a_fake_work_without_an_application() {
    let fake = GooglePlacesFake::new();
    fake.with_autocomplete(vec![prediction("p1")]);
    let session = fake.session(None);
    assert_eq!(session.autocomplete("ro").await.unwrap()[0].place_id, "p1");
    assert_eq!(
        fake.photo(PhotoQuery::new("places/p1/photos/a")).url().await.unwrap(),
        "https://lh3.googleusercontent.com/fake/places/p1/photos/a"
    );
}

#[laravel::test(app = common::create)]
async fn f1_an_installed_fake_still_sees_handles_from_the_container(app: Application) -> laravel::Result<()> {
    let fake = GooglePlacesFake::install(&app);
    fake.with_autocomplete(vec![prediction("p1")]);
    let session = google_places().await?.session(None);
    session.autocomplete("ro").await?;
    fake.assert_autocompleted();
    Ok(())
}

// #2: the fake refuses what the real actions refuse, before recording.
#[tokio::test]
async fn f2_the_fake_refuses_invalid_queries_like_the_real_actions() {
    let fake = GooglePlacesFake::new();
    let nan = Location::new(f64::NAN, 0.0);

    let too_many = AutocompleteQuery::new("x").of_type(["a", "b", "c", "d", "e", "f"]);
    assert!(matches!(
        fake.autocomplete(too_many).await,
        Err(PlacesError::TooManyPrimaryTypes { .. })
    ));
    let not_finite = AutocompleteQuery::new("x").prefer_in_area(LocationDefinition::circle(nan, 10));
    assert!(matches!(
        fake.autocomplete(not_finite).await,
        Err(PlacesError::InvalidArgument(_))
    ));

    let wide = NearbySearchQuery::new((1.0, 2.0)).with_radius(60_000);
    assert!(matches!(
        fake.nearby_search(wide.clone()).await,
        Err(PlacesError::InvalidRadius { .. })
    ));
    let mut paginator = fake.nearby_search_paginated(wide);
    assert!(matches!(
        paginator.next_page().await,
        Err(PlacesError::InvalidRadius { .. })
    ));
    assert!(matches!(
        fake.nearby_search(NearbySearchQuery::new(nan)).await,
        Err(PlacesError::InvalidArgument(_))
    ));

    let text = TextSearchQuery::new("x").prefer_in_area(LocationDefinition::circle(nan, 10));
    assert!(matches!(
        fake.text_search(text.clone()).await,
        Err(PlacesError::InvalidArgument(_))
    ));
    let mut paginator = fake.text_search_paginated(text);
    assert!(matches!(
        paginator.next_page().await,
        Err(PlacesError::InvalidArgument(_))
    ));
    assert!(matches!(
        fake.find_place("x", Some(nan)).await,
        Err(PlacesError::InvalidArgument(_))
    ));

    let distance = DistanceQuery::new(nan, Location::new(1.0, 1.0));
    assert!(matches!(
        fake.distance(distance).await,
        Err(PlacesError::InvalidArgument(_))
    ));
    let matrix = MatrixQuery::new(vec![nan], vec![Location::new(1.0, 1.0)]);
    assert!(matches!(
        fake.compute_matrix(matrix).await,
        Err(PlacesError::InvalidArgument(_))
    ));

    fake.assert_nothing_requested();
}

#[tokio::test]
async fn f2_valid_queries_still_reach_the_fake() {
    let fake = GooglePlacesFake::new();
    fake.with_nearby_search(vec![google_places_for_rust_laravel::data::Place::new("C")]);
    let mut paginator = fake.nearby_search_paginated(NearbySearchQuery::new((1.0, 2.0)).with_radius(50_000));
    assert_eq!(paginator.next_page().await.unwrap().unwrap()[0].name, "C");
    assert_eq!(paginator.next_page().await.unwrap(), None);
    fake.assert_nearby_searched();
}

// #3: a malformed Google answer propagates out of the geolocation provider.
#[laravel::test(app = common::create)]
async fn f3_a_malformed_answer_is_an_error_not_a_miss(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let _http = client::fake().with(
        "maps.googleapis.com/*",
        json!({"status": "OK", "results": [{"formatted_address": "x"}]}),
    );
    let places = google_places().await?;
    assert!(matches!(
        places.geocode((1.0, 2.0).into()).await,
        Err(PlacesError::MalformedResponse { .. })
    ));
    let api = geolocation().await?;
    let api: &dyn GeolocationApi = &*api;
    let located = api
        .provider(DRIVER)
        .locate_coordinates(Coordinates::new(1.0, 2.0)?)
        .await;
    assert!(matches!(located, Err(GeolocationError::Framework(_))), "{located:?}");
    Ok(())
}

// #4: `redact(text, None)` masks the configured key, as PHP's `Redactor::redact` does.
#[laravel::test(app = common::create)]
async fn f4_redact_without_a_key_masks_the_configured_one(app: Application) -> laravel::Result<()> {
    let _ = &app;
    google_places().await?;
    let text = format!("denied for {}", common::key());
    assert_eq!(redact(&text, None), "denied for ********iKey");
    Ok(())
}

#[test]
fn f4_redact_without_a_key_or_an_application_masks_only_parameters() {
    assert_eq!(redact("denied for plain", None), "denied for plain");
}
