//! Logs every call to Google when `GOOGLE_PLACES_LOGGING` is on (the PHP twin's
//! `LogPlacesActivity`): an `info` line per answer, a `warn` line per failure, under the
//! `google_places` target with the configured channel as the `channel` field.

use laravel::event::{Event, listener};

use crate::redactor::redact;
use crate::{GooglePlacesConfig, PlacesRequestFailed, PlacesResponseReceived};

/// Logs an answer.
#[listener]
pub async fn log_response_received(event: Event<PlacesResponseReceived>) -> laravel::Result<()> {
    let config = GooglePlacesConfig::current();
    if config.logging_enabled {
        tracing::info!(
            target: "google_places",
            channel = config.log_channel().unwrap_or_default(),
            endpoint = %event.endpoint,
            http_status = event.http_status,
            google_status = event.google_status.as_deref(),
            duration_ms = event.duration_ms,
            "google-places request"
        );
    }
    Ok(())
}

/// Logs a failure, its message redacted again.
#[listener]
pub async fn log_request_failed(event: Event<PlacesRequestFailed>) -> laravel::Result<()> {
    let config = GooglePlacesConfig::current();
    if config.logging_enabled {
        tracing::warn!(
            target: "google_places",
            channel = config.log_channel().unwrap_or_default(),
            endpoint = %event.endpoint,
            http_status = event.http_status,
            google_status = event.google_status.as_deref(),
            message = %redact(&event.message, config.key()),
            "google-places request failed"
        );
    }
    Ok(())
}
