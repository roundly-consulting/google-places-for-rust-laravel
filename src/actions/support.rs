//! What several actions share: the places list, the geocoding results and the photo request.

use std::time::Instant;

use serde_json::Value;

use crate::config::{FieldMask, Surface};
use crate::data::{PhotoQuery, Place, ReverseGeocodingResult};
use crate::transport::{self, Client, Reply};
use crate::{PlacesError, php};

/// The PHP twin's `places($payload)`: every array under `places`, mapped.
pub(crate) fn places(endpoint: &str, payload: &Value) -> Result<Vec<Place>, PlacesError> {
    let Some(places) = php::coalesce(payload, "places").filter(|places| php::is_array(places)) else {
        return Ok(Vec::new());
    };
    php::items(places)
        .iter()
        .filter(|place| php::is_array(place))
        .map(|place| Place::from_response(place).map_err(|warning| PlacesError::malformed(endpoint, warning)))
        .collect()
}

/// The PHP twin's `geocodingResults($payload)`: every array under `results`, mapped.
pub(crate) fn geocoding_results(endpoint: &str, payload: &Value) -> Result<Vec<ReverseGeocodingResult>, PlacesError> {
    let Some(results) = php::coalesce(payload, "results").filter(|results| php::is_array(results)) else {
        return Ok(Vec::new());
    };
    php::items(results)
        .iter()
        .filter(|result| php::is_array(result))
        .map(|result| {
            ReverseGeocodingResult::from_response(result).map_err(|warning| PlacesError::malformed(endpoint, warning))
        })
        .collect()
}

/// A Places API (New) search (`places:searchText`, `places:searchNearby`): the answer as an
/// array, ready to cache.
pub(crate) async fn search(client: &Client, endpoint: &str, path: &str, body: &Value) -> Result<Value, PlacesError> {
    let key = client.key()?;
    let url = client.url(Surface::Places, path, &[]);
    let mask = client.config.field_mask(FieldMask::Search);
    let started = Instant::now();
    let reply = client
        .send(endpoint, transport::MAX_JSON_BYTES, || {
            transport::post(&url, body)
                .header("X-Goog-Api-Key", key)
                .header("X-Goog-FieldMask", mask)
        })
        .await?;
    if !reply.successful() {
        return Err(client.failed(endpoint, &reply).await);
    }
    client.received(endpoint, &reply, started).await?;
    Ok(array(&reply))
}

/// A Geocoding API lookup: `GET /geocode/json?key=…&…`, answered when the body's `status` is
/// `OK` or `ZERO_RESULTS` (whatever the HTTP status).
pub(crate) async fn geocode(
    client: &Client,
    endpoint: &str,
    parameters: &[(&'static str, String)],
) -> Result<Value, PlacesError> {
    let key = client.key()?;
    let mut query = vec![("key", key.to_owned())];
    query.extend(parameters.iter().cloned());
    let url = client.url(Surface::Geocoding, "geocode/json", &query);
    let started = Instant::now();
    let reply = client
        .send(endpoint, transport::MAX_JSON_BYTES, || transport::get(&url))
        .await?;
    if matches!(
        reply.json_at("status").and_then(Value::as_str),
        Some("OK" | "ZERO_RESULTS")
    ) {
        client.received(endpoint, &reply, started).await?;
        return Ok(array(&reply));
    }
    Err(client.failed(endpoint, &reply).await)
}

/// The most redirects a photo download follows (Guzzle's default, as the PHP twin).
const MAX_REDIRECTS: usize = 5;

/// `GET /v1/{name}/media`, with only the key as a header; a redirect is followed without it.
pub(crate) async fn media(
    client: &Client,
    endpoint: &str,
    query: &PhotoQuery,
    extra: &[(&'static str, String)],
    cap: usize,
) -> Result<Reply, PlacesError> {
    let key = client.key()?;
    let mut parameters = vec![
        ("maxWidthPx", query.max_width.to_string()),
        ("maxHeightPx", query.max_height.to_string()),
    ];
    parameters.extend(extra.iter().cloned());
    let url = client.url(
        Surface::Places,
        &format!("{}/media", transport::resource_path(&query.name)?),
        &parameters,
    );
    let started = Instant::now();
    let mut reply = client
        .send(endpoint, cap, || transport::get(&url).header("X-Goog-Api-Key", key))
        .await?;
    // Google answers the media endpoint with a redirect to the image host. Redirects are never
    // followed automatically (the key header would travel with them), so the image is fetched
    // here, without the key.
    for _ in 0..MAX_REDIRECTS {
        if !(300..400).contains(&reply.status) {
            break;
        }
        let Some(location) = reply
            .headers
            .get(http::header::LOCATION)
            .and_then(|location| location.to_str().ok())
            .filter(|location| location.starts_with("https://") || location.starts_with("http://"))
            .map(str::to_owned)
        else {
            break;
        };
        reply = client.send(endpoint, cap, || transport::get(&location)).await?;
    }
    if !reply.successful() {
        return Err(client.failed(endpoint, &reply).await);
    }
    client.received(endpoint, &reply, started).await?;
    Ok(reply)
}

/// `(array) $response->json()`.
pub(crate) fn array(reply: &Reply) -> Value {
    php::array_cast(reply.json.as_ref().unwrap_or(&php::NULL)).into_owned()
}
