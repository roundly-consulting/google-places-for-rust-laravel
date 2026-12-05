use std::time::Instant;

use serde_json::Value;

use crate::config::{FieldMask, Surface};
use crate::data::{Distance, DistanceQuery, DistanceResult, MultipleDistances};
use crate::transport::{self, Client, ResponseCache, cached};
use crate::{PlacesError, php};

/// Measures the travel distance and time to one or several destinations (the Routes API's
/// `computeRouteMatrix`). Every destination must have a route.
#[derive(Debug, Clone, Copy, Default)]
pub struct MeasureDistance;

impl MeasureDistance {
    /// The action.
    pub fn new() -> Self {
        Self
    }

    /// One distance for one destination, one each (in order) for several.
    ///
    /// # Errors
    ///
    /// Fails with [`PlacesError::RouteNotFound`] when a destination has no route (a cached
    /// answer included), and on a coordinate that isn't finite, no key, a refusal, an empty or
    /// non-JSON answer, no answer, or failing cache or events.
    pub async fn execute(&self, query: DistanceQuery) -> Result<DistanceResult, PlacesError> {
        query.ensure_finite()?;
        let client = Client::current()?;
        let body = query.to_routes_body();
        let cache = ResponseCache::open(&client.config, "distance", &body, query.fresh)?;
        let mode = query.travel_mode;
        cached(
            cache,
            async {
                let key = client.key()?;
                let url = client.url(Surface::Routes, "distanceMatrix/v2:computeRouteMatrix", &[]);
                let mask = client.config.field_mask(FieldMask::Routes);
                let started = Instant::now();
                let reply = client
                    .send("distance", transport::MAX_JSON_BYTES, || {
                        transport::post(&url, &body)
                            .header("X-Goog-Api-Key", key)
                            .header("X-Goog-FieldMask", mask)
                    })
                    .await?;
                match &reply.json {
                    Some(elements) if reply.successful() && php::is_array(elements) && !is_empty(elements) => {
                        client.received("distance", &reply, started).await?;
                        Ok(elements.clone())
                    }
                    _ => Err(client.failed("distance", &reply).await),
                }
            },
            |payload| decode(&payload, mode),
        )
        .await
    }
}

fn is_empty(value: &Value) -> bool {
    match value {
        Value::Array(items) => items.is_empty(),
        Value::Object(map) => map.is_empty(),
        _ => false,
    }
}

/// Decoding, not fetching: a cached answer raises the same "no route" as a fresh one.
fn decode(payload: &Value, mode: crate::TravelMode) -> Result<DistanceResult, PlacesError> {
    let malformed = |warning| PlacesError::malformed("distance", warning);
    if payload.is_null() || is_empty(payload) {
        return Err(PlacesError::RouteNotFound {
            origin: 0,
            destination: 0,
            condition: None,
        });
    }
    let mut keyed = php::items(payload)
        .into_iter()
        .map(|element| {
            let array = php::array_cast(&element).into_owned();
            let origin = php::int_cast(php::field(&array, "originIndex"))?;
            let destination = php::int_cast(php::field(&array, "destinationIndex"))?;
            Ok(((origin, destination), element))
        })
        .collect::<Result<Vec<_>, php::Warning>>()
        .map_err(malformed)?;
    keyed.sort_by_key(|(order, _)| *order);
    let elements: Vec<Value> = keyed.into_iter().map(|(_, element)| element).collect();
    for (index, element) in elements.iter().enumerate() {
        let condition = if php::is_array(element) {
            php::coalesce(element, "condition")
        } else {
            None
        };
        if condition.and_then(Value::as_str) != Some("ROUTE_EXISTS") {
            return Err(PlacesError::RouteNotFound {
                origin: 0,
                destination: i64::try_from(index).unwrap_or(i64::MAX),
                condition: condition.and_then(Value::as_str).map(str::to_owned),
            });
        }
    }
    if elements.len() > 1 {
        return MultipleDistances::from_routes_elements(&elements, mode)
            .map(DistanceResult::Multiple)
            .map_err(malformed);
    }
    let first = elements.first().unwrap_or(&php::NULL);
    Distance::from_routes_element(&php::array_cast(first), mode)
        .map(DistanceResult::Single)
        .map_err(malformed)
}
