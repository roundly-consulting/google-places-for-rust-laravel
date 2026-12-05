use serde_json::json;

use crate::config::Surface;
use crate::data::{ApiCheckResult, null_island};
use crate::error::ApiFailure;
use crate::redactor::redact;
use crate::transport::{self, Client, Reply};
use crate::{PlacesError, php};

/// Probes the Places API (New), the Routes API and the Geocoding API with one cheap request
/// each, without retries, rate limits, events or the cache.
#[derive(Debug, Clone, Copy, Default)]
pub struct CheckApis;

impl CheckApis {
    /// The action.
    pub fn new() -> Self {
        Self
    }

    /// One result per API, in that order.
    ///
    /// # Errors
    ///
    /// Fails outside an application or when no key is set; an API that fails is a result.
    pub async fn execute(&self) -> Result<Vec<ApiCheckResult>, PlacesError> {
        let client = Client::current()?;
        let key = client.key()?;
        let places = transport::post(
            &client.url(Surface::Places, "places:searchText", &[]),
            &json!({"textQuery": "test"}),
        )
        .header("X-Goog-Api-Key", key)
        .header("X-Goog-FieldMask", "places.id");
        let routes = transport::post(
            &client.url(Surface::Routes, "distanceMatrix/v2:computeRouteMatrix", &[]),
            &json!({"origins": [null_island()], "destinations": [null_island()], "travelMode": "DRIVE"}),
        )
        .header("X-Goog-Api-Key", key)
        .header("X-Goog-FieldMask", "originIndex,destinationIndex,condition");
        let geocoding = transport::get(&client.url(
            Surface::Geocoding,
            "geocode/json",
            &[("address", "Googleplex".to_owned()), ("key", key.to_owned())],
        ));
        Ok(vec![
            result("Places API (New)", key, client.probe(places).await),
            result("Routes API", key, client.probe(routes).await),
            result("Geocoding API", key, client.probe(geocoding).await),
        ])
    }
}

fn result(api: &str, key: &str, outcome: Result<Reply, String>) -> ApiCheckResult {
    let reply = match outcome {
        Ok(reply) => reply,
        Err(reason) => return ApiCheckResult::new(api, false, redact(&format!("Unreachable: {reason}"), Some(key))),
    };
    // The Geocoding API answers a refused key with HTTP 200 and a body `status` of
    // REQUEST_DENIED, so an HTTP success alone is not "authorized".
    let status = reply.google_status();
    if reply.successful() && matches!(status.as_deref(), None | Some("OK" | "ZERO_RESULTS")) {
        return ApiCheckResult::new(api, true, "Reachable and authorized.");
    }
    let message = ApiFailure::from_response(reply.status, &reply.text(), reply.json.as_ref(), Some(key))
        .google_error_message
        .unwrap_or_default();
    let detail = format!("{} {} {message}", reply.status, status.unwrap_or_default());
    let detail = php::trim(&detail);
    ApiCheckResult::new(
        api,
        false,
        redact(if detail.is_empty() { "Request rejected." } else { detail }, Some(key)),
    )
}
