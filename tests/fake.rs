//! The fake: seeded answers, recorded calls and assertions, with no request sent; the handles
//! and the geolocation provider go through it too.

mod common;

use google_places_for_rust_laravel::data::{
    ApiCheckResult, AutocompletePrediction, AutocompleteQuery, DetailsQuery, Distance, DistanceMatrix, DistanceQuery,
    DistanceResult, GeocodingQuery, Location, MatrixQuery, NearbySearchQuery, PhotoQuery, Place, ReverseGeocodingQuery,
    TextSearchQuery,
};
use google_places_for_rust_laravel::{GooglePlacesApi, GooglePlacesFake, TravelMode, google_places};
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

#[laravel::test(app = common::create)]
async fn the_fake_answers_from_seeds_and_records_every_call(app: Application) -> laravel::Result<()> {
    let http = client::fake();
    let fake = GooglePlacesFake::install(&app);
    fake.assert_nothing_requested();
    fake.assert_nothing_autocompleted();
    fake.assert_nothing_geocoded();

    fake.with_autocomplete(vec![prediction("p1")])
        .with_details(Some(Place::new("Roma")))
        .with_geocode(Vec::new())
        .with_geocode_address(Vec::new())
        .with_text_search(vec![Place::new("A"), Place::new("B")])
        .with_nearby_search(vec![Place::new("C")])
        .with_find_place(Some(Place::new("D")))
        .with_distance(DistanceResult::Single(Distance::new(1450, 59, TravelMode::Walking)))
        .with_matrix(DistanceMatrix::empty(1, 1, TravelMode::Walking))
        .with_photo_url("https://example.test/photo")
        .with_photo(b"JPEG".to_vec(), Some("https://lh3.test/a".to_owned()))
        .with_check(vec![ApiCheckResult::new("Places API (New)", false, "denied")]);

    let api = google_places().await?;
    let mut session = api.session(Some("tok".to_owned()));
    assert_eq!(session.autocomplete("ro").await?[0].place_id, "p1");
    assert_eq!(session.details("p1").await?.unwrap().name, "Roma");
    assert_eq!(
        api.geocode((1.0, 2.0).into()).await?,
        [] as [google_places_for_rust_laravel::data::ReverseGeocodingResult; 0]
    );
    assert_eq!(
        api.geocode_address("Main St".into()).await?,
        [] as [google_places_for_rust_laravel::data::ReverseGeocodingResult; 0]
    );
    assert_eq!(api.text_search("museums".into()).await?.len(), 2);
    assert_eq!(api.text_search_paginated("museums".into()).all().await?.len(), 2);
    assert_eq!(api.nearby_search(NearbySearchQuery::new((1.0, 2.0))).await?.len(), 1);
    assert_eq!(
        api.nearby_search_paginated(NearbySearchQuery::new((1.0, 2.0)))
            .all()
            .await?
            .len(),
        1
    );
    assert_eq!(api.find_place("D", None).await?.unwrap().name, "D");
    let distance = api
        .distance(DistanceQuery::new((1.0, 2.0), Location::new(3.0, 4.0)))
        .await?;
    assert_eq!(distance.first().unwrap().human_readable_distance, "1.5 km");
    assert_eq!(
        api.matrix(vec![Location::new(1.0, 1.0)], vec![Location::new(2.0, 2.0)])
            .walking()
            .await?
            .travel_mode,
        TravelMode::Walking
    );
    let photo = api.photo(PhotoQuery::new("places/p/photos/a"));
    assert_eq!(photo.url().await?, "https://lh3.test/a");
    assert_eq!(photo.contents().await?, b"JPEG");
    assert_eq!(
        api.photo_url(PhotoQuery::new("x"))?.expose(),
        "https://example.test/photo"
    );
    assert!(!api.check().await?[0].ok);

    fake.assert_autocompleted();
    fake.assert_autocompleted_with(|query| query.session_token.as_deref() == Some("tok"));
    fake.assert_details_requested(Some("p1"));
    fake.assert_details_requested(None);
    fake.assert_details_requested_with(|query| query.session_token.as_deref() == Some("tok"));
    fake.assert_geocoded();
    fake.assert_geocoded_with(|query| query.location == Location::new(1.0, 2.0));
    fake.assert_address_geocoded(Some("Main St"));
    fake.assert_text_searched();
    fake.assert_text_searched_with(|query| query.text_query == "museums");
    fake.assert_nearby_searched();
    fake.assert_nearby_searched_with(|query| query.radius == 5000);
    fake.assert_find_place_requested();
    fake.assert_find_place_requested_with(|text| text == "D");
    fake.assert_distance_requested();
    fake.assert_distance_requested_with(|query| query.travel_mode == TravelMode::Driving);
    fake.assert_matrix_computed();
    fake.assert_matrix_computed_with(|query| query.travel_mode == TravelMode::Walking);
    fake.assert_photo_requested(Some("places/p/photos/a"));
    fake.assert_photo_requested_with(|query| query.contents);
    fake.assert_photo_requested_with(|query| !query.contents);
    fake.assert_checked();
    assert_eq!(fake.autocompleted().len(), 1);
    assert_eq!(fake.details_requested().len(), 1);
    http.assert_nothing_sent();
    Ok(())
}

#[laravel::test(app = common::create)]
async fn an_unseeded_fake_gives_empty_answers(app: Application) -> laravel::Result<()> {
    let fake = GooglePlacesFake::install(&app);
    let api = google_places().await?;
    assert!(api.details(DetailsQuery::new("p")).await?.is_none());
    assert_eq!(
        api.autocomplete(AutocompleteQuery::new("x")).await?,
        [] as [google_places_for_rust_laravel::data::AutocompletePrediction; 0]
    );
    assert_eq!(
        api.geocode(ReverseGeocodingQuery::new((1.0, 2.0))).await?,
        [] as [google_places_for_rust_laravel::data::ReverseGeocodingResult; 0]
    );
    assert_eq!(
        api.geocode_address(GeocodingQuery::new("x")).await?,
        [] as [google_places_for_rust_laravel::data::ReverseGeocodingResult; 0]
    );
    assert_eq!(
        api.text_search(TextSearchQuery::new("x")).await?,
        [] as [google_places_for_rust_laravel::data::Place; 0]
    );
    assert!(api.find_place("x", Some(Location::new(1.0, 2.0))).await?.is_none());
    let distance = api.distance(DistanceQuery::new((1.0, 2.0), (3.0, 4.0))).await?;
    assert_eq!(distance.first().unwrap().distance_in_meters, 0);
    let matrix = api
        .compute_matrix(MatrixQuery::new(
            vec![Location::new(1.0, 1.0)],
            vec![Location::new(2.0, 2.0); 2],
        ))
        .await?;
    assert_eq!((matrix.origin_count, matrix.destination_count), (1, 2));
    assert_eq!(
        api.photo_uri(PhotoQuery::new("/places/p/photos/a")).await?,
        "https://lh3.googleusercontent.com/fake/places/p/photos/a"
    );
    assert_eq!(api.photo_contents(PhotoQuery::new("x")).await?, [] as [u8; 0]);
    assert_eq!(
        api.photo_url(PhotoQuery::new("places/p/photos/a").size(10, 20))?
            .expose(),
        "https://places.googleapis.com/v1/places/p/photos/a/media?maxWidthPx=10&maxHeightPx=20"
    );
    let checks = api.check().await?;
    assert_eq!(checks.len(), 3);
    assert!(checks.iter().all(|check| check.ok));
    fake.assert_checked();
    Ok(())
}

#[test]
#[should_panic(expected = "Expected a details call, but none were made.")]
fn an_assertion_fails_without_the_call() {
    GooglePlacesFake::new().assert_details_requested(None);
}

#[laravel::test]
#[should_panic(expected = "Expected a textSearch call matching the callback")]
async fn an_assertion_fails_without_a_matching_call() {
    let fake = GooglePlacesFake::new();
    fake.text_search(TextSearchQuery::new("a")).await.unwrap();
    fake.assert_text_searched_with(|query| query.text_query == "b");
}

#[laravel::test]
#[should_panic(expected = "Expected no Google Places calls.")]
async fn nothing_requested_fails_after_a_call() {
    let fake = GooglePlacesFake::new();
    fake.check().await.unwrap();
    fake.assert_nothing_requested();
}

#[test]
#[should_panic(expected = "Expected a check call")]
fn the_check_assertion_fails_without_a_check() {
    GooglePlacesFake::new().assert_checked();
}

#[laravel::test]
#[should_panic(expected = "Expected no autocomplete calls.")]
async fn nothing_autocompleted_fails_after_one() {
    let fake = GooglePlacesFake::new();
    fake.autocomplete("x".into()).await.unwrap();
    fake.assert_nothing_autocompleted();
}

#[laravel::test]
#[should_panic(expected = "Expected no geocode calls.")]
async fn nothing_geocoded_fails_after_one() {
    let fake = GooglePlacesFake::new();
    fake.geocode((1.0, 2.0).into()).await.unwrap();
    fake.assert_nothing_geocoded();
}
