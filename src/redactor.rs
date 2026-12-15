//! Keeps credentials out of every text that leaves the client: error messages, event payloads,
//! log lines and health-check details.
//!
//! The Geocoding API takes its key as a `key=` query parameter, and a transport failure's message
//! may quote the request URL; Google may also echo a key back in an error body. So every message
//! is scrubbed twice: the configured key is masked wherever it appears (raw, `rawurlencode`d or
//! `urlencode`d), and the value of any credential query parameter is masked whatever it holds. A
//! mask keeps the last four characters so an operator can still tell which key was used.

use std::sync::LazyLock;

use regex::bytes::{Captures, Regex};

use crate::php;

/// The query parameters that carry a credential.
static CREDENTIAL_PARAMETER: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r#"(?i-u)([?&](?:key|api_key|apikey|access_token|token|signature|client_secret)=)([^&\s#"'<>]+)"#).ok()
});

/// `text` with `key` masked in every form, then the value of every
/// `key`, `api_key`, `apikey`, `access_token`, `token`, `signature` and `client_secret` query
/// parameter masked too (URL-decoded first). Without a `key`, the configured
/// `GOOGLE_PLACES_API_KEY` is masked (none outside an application); an empty key masks nothing.
///
/// ```
/// use google_places_for_rust_laravel::redact;
///
/// assert_eq!(
///     redact("GET https://x.test/?key=GoogleApiKey&address=x", None),
///     "GET https://x.test/?key=********iKey&address=x",
/// );
/// assert_eq!(redact("denied for secret-key-1234", Some("secret-key-1234")), "denied for ***********1234");
/// ```
pub fn redact(text: &str, key: Option<&str>) -> String {
    let configured = if key.is_none() {
        crate::error::configured_key()
    } else {
        None
    };
    let key = key.or(configured.as_deref());
    let mut text = text.to_owned();
    if let Some(key) = key.filter(|key| !key.is_empty()) {
        let masked = mask(key);
        let mut forms = vec![key.to_owned()];
        for form in [php::rawurlencode(key), php::urlencode(key)] {
            if !forms.contains(&form) {
                forms.push(form);
            }
        }
        for form in forms {
            text = text.replace(&form, &masked);
        }
    }
    let Some(pattern) = CREDENTIAL_PARAMETER.as_ref() else {
        return text;
    };
    let replaced = pattern.replace_all(text.as_bytes(), |captures: &Captures<'_>| {
        let mut out = captures[1].to_vec();
        let value = php::rawurldecode(&captures[2]);
        out.extend_from_slice(&mask_bytes(&value));
        out
    });
    String::from_utf8_lossy(&replaced).into_owned()
}

/// Stars for all but the last four bytes; a secret of eight bytes or fewer is starred out
/// completely (PHP's `strlen`/`substr`, so a multi-byte character counts by its bytes).
///
/// ```
/// use google_places_for_rust_laravel::mask;
///
/// assert_eq!(mask("GoogleApiKey"), "********iKey");
/// assert_eq!(mask("short"), "*****");
/// ```
pub fn mask(secret: &str) -> String {
    String::from_utf8_lossy(&mask_bytes(secret.as_bytes())).into_owned()
}

fn mask_bytes(secret: &[u8]) -> Vec<u8> {
    let length = secret.len();
    if length <= 8 {
        return vec![b'*'; length];
    }
    let mut out = vec![b'*'; length - 4];
    out.extend_from_slice(&secret[length - 4..]);
    out
}
