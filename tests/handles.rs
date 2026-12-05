//! The fluent handles: an autocomplete session, a pending matrix, a pending photo and the
//! search paginator.

mod common;

use futures_util::StreamExt;
use google_places_for_rust_laravel::data::{Location, NearbySearchQuery, PhotoQuery, TextSearchQuery};
use google_places_for_rust_laravel::{PlacesError, TravelMode, google_places};
use laravel::http::client::{self, Request};
use laravel::testing::prelude::*;
use serde_json::{Value, json};

fn place(id: &str) -> Value {
    json!({"id": id, "displayName": {"text": format!("Place {id}")}})
}

#[laravel::test(app = common::create)]
async fn a_session_shares_its_token_and_closes_on_details(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let http = client::fake()
        .with(
            "*places:autocomplete*",
            json!({"suggestions": [{"placePrediction": {"placeId": "p1", "text": {"text": "Roma"}}}]}),
        )
        .with("*/places/p1*", place("p1"));
    let api = google_places().await?;
    let mut session = api.session(None);
    let token = session.token().to_owned();
    assert_eq!(token.len(), 36);
    assert_ne!(api.session(None).token(), token);
    assert_eq!(api.session(Some("mine".to_owned())).token(), "mine");

    let predictions = session.autocomplete("rom").await?;
    assert_eq!(predictions[0].place_id, "p1");
    assert!(!session.is_finished());
    let found = session.details("p1").await?;
    assert_eq!(found.map(|place| place.name).as_deref(), Some("Place p1"));
    assert!(session.is_finished());

    assert!(matches!(
        session.autocomplete("x").await,
        Err(PlacesError::SessionFinished)
    ));
    assert!(matches!(session.details("p1").await, Err(PlacesError::SessionFinished)));
    http.assert_sent_count(2);
    http.assert_sent(|request: &Request| {
        request.url().contains("places:autocomplete") && request.data()["sessionToken"] == token.as_str()
    });
    http.assert_sent(|request: &Request| request.url().ends_with(&format!("sessionToken={token}")));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_failed_details_lookup_keeps_the_session_open(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let _http = client::fake().with("*", client::sequence().push(500).push(place("p1")));
    let mut session = google_places().await?.session(None);
    assert!(session.details("p1").await.is_err());
    assert!(!session.is_finished());
    assert!(session.details("p1").await?.is_some());
    assert!(session.is_finished());
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_pending_matrix_waits_for_its_travel_mode(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let http = client::fake().with(
        "*",
        json!([{"originIndex": 0, "destinationIndex": 0, "condition": "ROUTE_EXISTS", "distanceMeters": 1450, "duration": "59s"}]),
    );
    let api = google_places().await?;
    let pending = || api.matrix(vec![Location::new(1.0, 2.0)], vec![Location::new(3.0, 4.0)]);
    let departure = "2026-06-26T10:00:00Z".parse().ok();
    let walking = pending().departing_at(departure).fresh(true).walking().await?;
    assert_eq!(walking.travel_mode, TravelMode::Walking);
    assert_eq!(
        walking
            .get(0, 0)
            .and_then(|element| element.distance.clone())
            .unwrap()
            .human_readable_distance,
        "1.5 km"
    );
    for (matrix, mode) in [
        (pending().driving().await?, "DRIVE"),
        (pending().bicycling().await?, "BICYCLE"),
        (pending().transit().await?, "TRANSIT"),
    ] {
        assert_eq!(matrix.elements.len(), 1);
        http.assert_sent(|request: &Request| request.data()["travelMode"] == mode);
    }
    http.assert_sent(|request: &Request| {
        request.data()["travelMode"] == "WALK" && request.data()["departureTime"] == "2026-06-26T10:00:00Z"
    });
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_pending_photo_resolves_downloads_and_stores(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let disk = laravel::storage::fake("local")?;
    let http = client::fake()
        .with(
            "*skipHttpRedirect=true*",
            json!({"photoUri": "https://lh3.googleusercontent.com/a"}),
        )
        .with(
            "*/media*",
            client::response().header("content-type", "image/jpeg").body("JPEG"),
        );
    let api = google_places().await?;
    let photo = api.photo(PhotoQuery::new("places/p1/photos/a").size(800, 600));
    assert_eq!(photo.url().await?, "https://lh3.googleusercontent.com/a");
    assert_eq!(photo.contents().await?, b"JPEG");
    assert_eq!(photo.save("local", "photos/a.jpg").await?, "photos/a.jpg");
    disk.assert_contents("photos/a.jpg", "JPEG").await;
    assert!(photo.save("missing-disk", "a.jpg").await.is_err());
    http.assert_sent(|request: &Request| {
        request.url() == "https://places.googleapis.com/v1/places/p1/photos/a/media?maxWidthPx=800&maxHeightPx=600&skipHttpRedirect=true"
            && request.has_header("x-goog-api-key", &common::key())
    });
    Ok(())
}

fn page(id: &str, token: Option<&str>) -> Value {
    let mut body = json!({"places": [place(id)]});
    if let Some(token) = token {
        body["nextPageToken"] = json!(token);
    }
    body
}

#[laravel::test(app = common::create)]
async fn the_paginator_streams_every_page(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let http = client::fake().with(
        "*",
        client::sequence()
            .push(page("a", Some("t2")))
            .push(page("b", None))
            .push(page("c", Some("t2")))
            .push(page("d", None))
            .push(page("e", Some("t2")))
            .push(page("f", None)),
    );
    let api = google_places().await?;
    let names: Vec<String> = api
        .text_search_paginated(TextSearchQuery::new("museums"))
        .cursor()
        .map(|place| place.map(|place| place.name))
        .collect::<Vec<_>>()
        .await
        .into_iter()
        .collect::<Result<_, _>>()?;
    assert_eq!(names, ["Place a", "Place b"]);
    let pages: Vec<_> = api
        .text_search_paginated(TextSearchQuery::new("museums"))
        .pages()
        .collect()
        .await;
    assert_eq!(pages.len(), 2);
    let mut paginator = api.text_search_paginated(TextSearchQuery::new("museums"));
    assert_eq!(paginator.next_page().await?.map(|page| page.len()), Some(1));
    assert_eq!(paginator.next_page().await?.map(|page| page.len()), Some(1));
    assert_eq!(paginator.next_page().await?, None);
    http.assert_sent(|request: &Request| request.data()["pageToken"] == "t2");
    http.assert_sent(|request: &Request| {
        request
            .header("x-goog-fieldmask")
            .is_some_and(|mask| mask.ends_with(",nextPageToken"))
    });
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_failing_page_stops_the_paginator(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let _http = client::fake().with("*", client::sequence().push(page("a", Some("t2"))).push(500));
    let mut paginator = google_places().await?.text_search_paginated(TextSearchQuery::new("x"));
    assert!(paginator.next_page().await?.is_some());
    assert!(paginator.next_page().await.is_err());
    assert_eq!(paginator.next_page().await?, None);
    let pages: Vec<_> = google_places()
        .await?
        .text_search_paginated(TextSearchQuery::new("x"))
        .pages()
        .collect()
        .await;
    assert_eq!(pages.len(), 1);
    assert!(pages[0].is_err());
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_nearby_paginator_has_one_page_and_validates_first(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let http = client::fake().with("*", page("a", Some("ignored")));
    let api = google_places().await?;
    let all = api
        .nearby_search_paginated(NearbySearchQuery::new((1.0, 2.0)))
        .all()
        .await?;
    assert_eq!(all.len(), 1);
    let refused = api
        .nearby_search_paginated(NearbySearchQuery::new((1.0, 2.0)).with_radius(-1))
        .all()
        .await
        .unwrap_err();
    assert!(matches!(refused, PlacesError::InvalidRadius { .. }), "{refused}");
    let infinite = api
        .nearby_search_paginated(NearbySearchQuery::new((f64::NAN, 2.0)))
        .all()
        .await
        .unwrap_err();
    assert!(matches!(infinite, PlacesError::InvalidArgument(_)), "{infinite}");
    let text = api
        .text_search_paginated(TextSearchQuery::new("x").nearby(f64::INFINITY, 1.0, 10))
        .all()
        .await
        .unwrap_err();
    assert!(matches!(text, PlacesError::InvalidArgument(_)), "{text}");
    http.assert_sent_count(1);
    Ok(())
}
