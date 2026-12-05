//! The `google-places:check` console command.

use laravel::console::{Console, command};

use crate::GooglePlacesConfig;
use crate::redactor::mask;

/// Check that the configured Google APIs are enabled and reachable.
#[command("google-places:check")]
pub async fn check(console: &mut Console) -> laravel::Result<u8> {
    let config = GooglePlacesConfig::current();
    let Some(key) = config.key() else {
        console.error("No API key configured. Set GOOGLE_PLACES_API_KEY in your environment.");
        return Ok(1);
    };
    console.line(format!("Using API key {}", mask(key)));
    let results = crate::google_places().await?.check().await?;
    let rows: Vec<[String; 3]> = results
        .iter()
        .map(|result| {
            [
                result.api.clone(),
                if result.ok { "OK" } else { "FAILED" }.to_owned(),
                result.detail.clone(),
            ]
        })
        .collect();
    console.table(["API", "Status", "Detail"], rows);
    if results.iter().any(|result| !result.ok) {
        console.error("One or more Google APIs are not reachable or not enabled.");
        return Ok(1);
    }
    console.info("All configured Google APIs are enabled and reachable.");
    Ok(0)
}
