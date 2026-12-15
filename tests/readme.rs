//! The README's usage example, run as written against recorded answers.

use geolocation_for_rust_laravel::GeolocationServiceProvider;
use google_places_for_rust_laravel::GooglePlacesServiceProvider;
use google_places_for_rust_laravel::data::{DistanceQuery, PhotoQuery, TextSearchQuery};
use google_places_for_rust_laravel::google_places;
use http_client_rate_limits_for_rust_laravel::HttpClientRateLimitsServiceProvider;
use laravel::http::client;
use laravel::testing::prelude::*;
use serde_json::json;

fn create() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(HttpClientRateLimitsServiceProvider);
            providers.add(GeolocationServiceProvider);
            providers.add(GooglePlacesServiceProvider);
        })
        .with_envs([("GOOGLE_PLACES_API_KEY".to_owned(), ["readme", "-", "key"].concat())])
        .create()
}

#[laravel::test(app = create)]
async fn the_readme_example_works(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let http = client::fake()
        .with(
            "*places:autocomplete*",
            json!({"suggestions": [{"placePrediction": {"placeId": "ChIJ1", "text": {"text": "Luxury Restaurant"}}}]}),
        )
        .with(
            "*/places/ChIJ1?*",
            json!({
                "id": "ChIJ1",
                "displayName": {"text": "Luxury Restaurant"},
                "formattedAddress": "Hlavná 1, Bratislava",
                "location": {"latitude": 48.1, "longitude": 17.1},
                "regularOpeningHours": {"openNow": true, "periods": []},
                "photos": [{"name": "places/ChIJ1/photos/a"}],
            }),
        )
        .with("*/media*", json!({"photoUri": "https://lh3.googleusercontent.com/a"}))
        .with("*places:searchText*", json!({"places": [{"displayName": {"text": "Vegan Brunch"}}]}))
        .with(
            "*computeRouteMatrix*",
            json!([{"originIndex": 0, "destinationIndex": 0, "condition": "ROUTE_EXISTS", "distanceMeters": 79_800, "duration": "3900s"}]),
        );

    // The README example, as written.
    let places = google_places().await?;

    let predictions = places.autocomplete("Luxury Restaurant".into()).await?;
    let place = places.details(predictions[0].place_id.as_str().into()).await?; // Option<Place>

    if let Some(place) = place {
        let (name, address) = (&place.name, &place.formatted_address);
        let open = place.is_open_now();
        let point = place.coordinates(); // Option<Location>
        // Key-free and short-lived, safe for the browser.
        let photo = places
            .photo(PhotoQuery::new(&place.photos[0]).size(800, 1600))
            .url()
            .await?;

        assert_eq!(
            (name.as_str(), address.as_deref()),
            ("Luxury Restaurant", Some("Hlavná 1, Bratislava"))
        );
        assert!(open);
        assert!(point.is_some());
        assert_eq!(photo, "https://lh3.googleusercontent.com/a");
    }

    let brunch = places
        .text_search(
            TextSearchQuery::new("vegan brunch")
                .open_now(true)
                .with_min_rating(4.0)
                .take(10),
        )
        .await?; // Vec<Place>

    let trip = places
        .distance(DistanceQuery::new((48.1486, 17.1077), (48.2082, 16.3738)).driving()) // Bratislava → Vienna
        .await?;
    let trip = trip.first().expect("one destination");
    let km = &trip.human_readable_distance; // "79.8 km"
    let time = &trip.human_readable_duration; // "1h 5m"
    assert_eq!((km.as_str(), time.as_str()), ("79.8 km", "1h 5m"));

    assert_eq!(brunch[0].name, "Vegan Brunch");
    http.assert_sent_count(5);
    Ok(())
}

/// Every line of the README's usage block appears in the test above (whitespace aside), so the
/// README can't drift into code that doesn't compile. rustfmt's trailing commas don't count.
#[test]
fn the_readme_example_is_the_tested_code() {
    let readme = include_str!("../README.md");
    let usage = readme.split("## Usage").nth(1).expect("a usage section");
    let block = usage
        .split("```rust")
        .nth(1)
        .and_then(|rest| rest.split("```").next())
        .expect("a rust block");
    let test = include_str!("readme.rs")
        .split_whitespace()
        .collect::<String>()
        .replace(",)", ")");
    for line in block.lines().map(str::trim).filter(|line| !line.is_empty()) {
        let squeezed: String = line.split_whitespace().collect();
        assert!(test.contains(&squeezed), "README line not in tests/readme.rs: {line}");
    }
}
