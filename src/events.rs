//! The events every call to Google dispatches, with the PHP twin's names and payloads. A
//! failure's message is redacted before the event is made, so it can be logged or queued.

use laravel::event::Event;
use serde::{Deserialize, Serialize};

/// Google answered a call. Dispatched at once, also inside a host transaction (a billed call
/// happened even when the transaction rolls back), as the PHP twin's plain event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Event)]
#[event(at_dispatch)]
pub struct PlacesResponseReceived {
    /// `details`, `autocomplete`, `geocode`, `geocodeAddress`, `textSearch`, `nearbySearch`,
    /// `distance`, `computeMatrix`, `photoUri` or `photoContents`.
    pub endpoint: String,
    /// The HTTP status.
    pub http_status: u16,
    /// Google's status, when the body carried one.
    pub google_status: Option<String>,
    /// How long the call took, rate-limit wait included.
    pub duration_ms: Option<u64>,
}

/// A call to Google failed: Google refused it (`http_status` is its status) or could not be
/// reached (`http_status` is `0`). Dispatched at once, like [`PlacesResponseReceived`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Event)]
#[event(at_dispatch)]
pub struct PlacesRequestFailed {
    /// The endpoint, as on [`PlacesResponseReceived`].
    pub endpoint: String,
    /// The HTTP status, `0` when Google could not be reached.
    pub http_status: u16,
    /// Google's status, when the body carried one.
    pub google_status: Option<String>,
    /// Google's message (or why Google could not be reached), redacted; empty when there was
    /// none.
    pub message: String,
}
