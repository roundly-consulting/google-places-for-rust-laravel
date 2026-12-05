//! The `google-places` settings, read from the PHP twin's environment variables.
//!
//! A blank variable (`KEY=`) is not set and takes its default. A junk value (a timeout of `abc`,
//! an unknown window) stops the application at boot, where the PHP twin throws at the first call
//! that reads it.

use std::time::Duration;

use http_client_rate_limits_for_rust_laravel::Timespan;
use laravel::config::Section;
use laravel::context::Context;
use package_toolkit_for_rust_laravel::config::{Ranged, Secret};

/// Google's hosts, as the PHP twin ships them.
const PLACES_HOST: &str = "https://places.googleapis.com/v1";
const ROUTES_HOST: &str = "https://routes.googleapis.com";
const GEOCODING_HOST: &str = "https://maps.googleapis.com/maps/api";

/// Every setting (`google-places.*` in the PHP twin).
// One field per environment variable, as the PHP twin's config file has them.
#[allow(clippy::struct_excessive_bools)]
#[derive(Clone, Debug, Section)]
pub struct GooglePlacesConfig {
    /// The API key, with the Places API (New), the Routes API and the Geocoding API enabled
    /// (`GOOGLE_PLACES_API_KEY`). Unset, every call fails with
    /// [`MissingApiKey`](crate::PlacesError::MissingApiKey).
    #[env("GOOGLE_PLACES_API_KEY")]
    pub key: Option<Secret>,

    /// The Places API (New) base URL (`GOOGLE_PLACES_HOST`).
    #[env("GOOGLE_PLACES_HOST", default = "https://places.googleapis.com/v1")]
    pub places_host: String,
    /// The Routes API base URL (`GOOGLE_ROUTES_HOST`).
    #[env("GOOGLE_ROUTES_HOST", default = "https://routes.googleapis.com")]
    pub routes_host: String,
    /// The Geocoding API base URL (`GOOGLE_GEOCODING_HOST`).
    #[env("GOOGLE_GEOCODING_HOST", default = "https://maps.googleapis.com/maps/api")]
    pub geocoding_host: String,

    /// The `details` field mask (`GOOGLE_PLACES_FIELD_MASK_DETAILS`; Rust only, the PHP twin sets
    /// it in its config file).
    #[env(
        "GOOGLE_PLACES_FIELD_MASK_DETAILS",
        default = "id,displayName,formattedAddress,location,viewport,types,regularOpeningHours,photos"
    )]
    pub details_field_mask: String,
    /// The `autocomplete` field mask (`GOOGLE_PLACES_FIELD_MASK_AUTOCOMPLETE`).
    #[env(
        "GOOGLE_PLACES_FIELD_MASK_AUTOCOMPLETE",
        default = "suggestions.placePrediction.placeId,suggestions.placePrediction.text,suggestions.placePrediction.structuredFormat,suggestions.placePrediction.types"
    )]
    pub autocomplete_field_mask: String,
    /// The text and nearby search field mask (`GOOGLE_PLACES_FIELD_MASK_SEARCH`).
    #[env(
        "GOOGLE_PLACES_FIELD_MASK_SEARCH",
        default = "places.id,places.displayName,places.formattedAddress,places.location,places.viewport,places.types,places.regularOpeningHours,places.photos"
    )]
    pub search_field_mask: String,
    /// The Routes matrix field mask (`GOOGLE_PLACES_FIELD_MASK_ROUTES`).
    #[env(
        "GOOGLE_PLACES_FIELD_MASK_ROUTES",
        default = "originIndex,destinationIndex,distanceMeters,duration,condition,status"
    )]
    pub routes_field_mask: String,

    /// Seconds one request may take, response body included (`GOOGLE_PLACES_TIMEOUT`).
    #[env("GOOGLE_PLACES_TIMEOUT", default = "10")]
    pub timeout: Ranged<1, 86_400>,
    /// Seconds to connect (`GOOGLE_PLACES_CONNECT_TIMEOUT`).
    #[env("GOOGLE_PLACES_CONNECT_TIMEOUT", default = "5")]
    pub connect_timeout: Ranged<1, 86_400>,
    /// Retries after a connection failure (`GOOGLE_PLACES_RETRIES`); a status is never retried.
    #[env("GOOGLE_PLACES_RETRIES", default = "2")]
    pub retries: Ranged<0, 4_294_967_294>,
    /// Milliseconds between attempts (`GOOGLE_PLACES_RETRY_DELAY`).
    #[env("GOOGLE_PLACES_RETRY_DELAY", default = "200")]
    pub retry_delay: Ranged<0, 3_600_000>,

    /// Cache the idempotent lookups (`GOOGLE_PLACES_CACHE`).
    #[env("GOOGLE_PLACES_CACHE", default = false)]
    pub cache_enabled: bool,
    /// The cache store; unset: the default one (`GOOGLE_PLACES_CACHE_STORE`).
    #[env("GOOGLE_PLACES_CACHE_STORE")]
    pub cache_store: Option<String>,
    /// Seconds a cached answer lives (`GOOGLE_PLACES_CACHE_TTL`).
    #[env("GOOGLE_PLACES_CACHE_TTL", default = "86400")]
    pub cache_ttl: Ranged<1, { i64::MAX }>,

    /// The most pages a paginated search fetches (`GOOGLE_PLACES_MAX_PAGES`).
    #[env("GOOGLE_PLACES_MAX_PAGES", default = "5")]
    pub max_pages: Ranged<1, 4_294_967_295>,

    /// Log every call (`GOOGLE_PLACES_LOGGING`).
    #[env("GOOGLE_PLACES_LOGGING", default = false)]
    pub logging_enabled: bool,
    /// The log channel, written as the lines' `channel` field (`GOOGLE_PLACES_LOG_CHANNEL`).
    #[env("GOOGLE_PLACES_LOG_CHANNEL")]
    pub log_channel: Option<String>,

    /// Whose budget the requests count against (`GOOGLE_PLACES_RATELIMIT_OWNER`).
    #[env("GOOGLE_PLACES_RATELIMIT_OWNER", default = "app")]
    pub rate_limit_owner: String,

    /// Throttle the Places API (New) (`GOOGLE_PLACES_PLACES_RATELIMIT_ENABLED`).
    #[env("GOOGLE_PLACES_PLACES_RATELIMIT_ENABLED", default = true)]
    pub places_rate_limit_enabled: bool,
    /// Places requests per window (`GOOGLE_PLACES_PLACES_RATELIMIT`).
    #[env("GOOGLE_PLACES_PLACES_RATELIMIT", default = "600")]
    pub places_rate_limit: Ranged<1, 4_294_967_295>,
    /// The Places window (`GOOGLE_PLACES_PLACES_RATELIMIT_PER`).
    #[env("GOOGLE_PLACES_PLACES_RATELIMIT_PER", default = Timespan::Minute)]
    pub places_rate_limit_per: Timespan,
    /// Back off when Google says so (`GOOGLE_PLACES_PLACES_RATELIMIT_ADAPTIVE`).
    #[env("GOOGLE_PLACES_PLACES_RATELIMIT_ADAPTIVE", default = true)]
    pub places_rate_limit_adaptive: bool,
    /// The longest wait for a slot in ms (`GOOGLE_PLACES_PLACES_RATELIMIT_MAX_WAIT`).
    #[env("GOOGLE_PLACES_PLACES_RATELIMIT_MAX_WAIT")]
    pub places_rate_limit_max_wait: Option<u64>,
    /// Random extra wait in ms (`GOOGLE_PLACES_PLACES_RATELIMIT_JITTER`).
    #[env("GOOGLE_PLACES_PLACES_RATELIMIT_JITTER")]
    pub places_rate_limit_jitter: Option<u64>,

    /// Throttle the Routes API (`GOOGLE_PLACES_ROUTES_RATELIMIT_ENABLED`).
    #[env("GOOGLE_PLACES_ROUTES_RATELIMIT_ENABLED", default = true)]
    pub routes_rate_limit_enabled: bool,
    /// Routes requests per window (`GOOGLE_PLACES_ROUTES_RATELIMIT`).
    #[env("GOOGLE_PLACES_ROUTES_RATELIMIT", default = "600")]
    pub routes_rate_limit: Ranged<1, 4_294_967_295>,
    /// The Routes window (`GOOGLE_PLACES_ROUTES_RATELIMIT_PER`).
    #[env("GOOGLE_PLACES_ROUTES_RATELIMIT_PER", default = Timespan::Minute)]
    pub routes_rate_limit_per: Timespan,
    /// Back off when Google says so (`GOOGLE_PLACES_ROUTES_RATELIMIT_ADAPTIVE`).
    #[env("GOOGLE_PLACES_ROUTES_RATELIMIT_ADAPTIVE", default = true)]
    pub routes_rate_limit_adaptive: bool,
    /// The longest wait for a slot in ms (`GOOGLE_PLACES_ROUTES_RATELIMIT_MAX_WAIT`).
    #[env("GOOGLE_PLACES_ROUTES_RATELIMIT_MAX_WAIT")]
    pub routes_rate_limit_max_wait: Option<u64>,
    /// Random extra wait in ms (`GOOGLE_PLACES_ROUTES_RATELIMIT_JITTER`).
    #[env("GOOGLE_PLACES_ROUTES_RATELIMIT_JITTER")]
    pub routes_rate_limit_jitter: Option<u64>,

    /// Throttle the Geocoding API (`GOOGLE_PLACES_GEOCODING_RATELIMIT_ENABLED`).
    #[env("GOOGLE_PLACES_GEOCODING_RATELIMIT_ENABLED", default = true)]
    pub geocoding_rate_limit_enabled: bool,
    /// Geocoding requests per window (`GOOGLE_PLACES_GEOCODING_RATELIMIT`).
    #[env("GOOGLE_PLACES_GEOCODING_RATELIMIT", default = "600")]
    pub geocoding_rate_limit: Ranged<1, 4_294_967_295>,
    /// The Geocoding window (`GOOGLE_PLACES_GEOCODING_RATELIMIT_PER`).
    #[env("GOOGLE_PLACES_GEOCODING_RATELIMIT_PER", default = Timespan::Minute)]
    pub geocoding_rate_limit_per: Timespan,
    /// Back off when Google says so (`GOOGLE_PLACES_GEOCODING_RATELIMIT_ADAPTIVE`).
    #[env("GOOGLE_PLACES_GEOCODING_RATELIMIT_ADAPTIVE", default = true)]
    pub geocoding_rate_limit_adaptive: bool,
    /// The longest wait for a slot in ms (`GOOGLE_PLACES_GEOCODING_RATELIMIT_MAX_WAIT`).
    #[env("GOOGLE_PLACES_GEOCODING_RATELIMIT_MAX_WAIT")]
    pub geocoding_rate_limit_max_wait: Option<u64>,
    /// Random extra wait in ms (`GOOGLE_PLACES_GEOCODING_RATELIMIT_JITTER`).
    #[env("GOOGLE_PLACES_GEOCODING_RATELIMIT_JITTER")]
    pub geocoding_rate_limit_jitter: Option<u64>,
}

/// One of Google's three products, each with its own host and rate-limit budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Surface {
    /// The Places API (New).
    Places,
    /// The Routes API.
    Routes,
    /// The Geocoding API.
    Geocoding,
}

impl Surface {
    /// `places`, `routes` or `geocoding`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Places => "places",
            Self::Routes => "routes",
            Self::Geocoding => "geocoding",
        }
    }

    /// The PHP twin's `surfaceFor()`: the surface an endpoint is limited on.
    pub(crate) fn for_endpoint(endpoint: &str) -> Self {
        match endpoint {
            "distance" | "computeMatrix" => Self::Routes,
            "geocode" | "geocodeAddress" => Self::Geocoding,
            _ => Self::Places,
        }
    }
}

/// One surface's client-side rate limit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RateLimitSettings {
    /// Whose budget.
    pub owner: String,
    /// Requests per window.
    pub limit: u32,
    /// The window.
    pub per: Timespan,
    /// Back off when Google says so.
    pub adaptive: bool,
    /// The longest wait for a slot; `None`: wait as long as it takes.
    pub max_wait: Option<Duration>,
    /// Random extra wait.
    pub jitter: Option<Duration>,
}

impl GooglePlacesConfig {
    /// The running application's settings; the defaults outside one. Never panics.
    pub fn current() -> Self {
        Context::current()
            .and_then(|_| laravel::config().get::<Self>().cloned())
            .unwrap_or_default()
    }

    /// The API key, when set (a key of only spaces is not set).
    pub fn key(&self) -> Option<&str> {
        self.key
            .as_ref()
            .map(Secret::expose)
            .filter(|key| !key.trim().is_empty())
    }

    /// The surface's base URL without a trailing slash; a blank one is Google's own.
    pub fn host(&self, surface: Surface) -> String {
        let (configured, default) = match surface {
            Surface::Places => (&self.places_host, PLACES_HOST),
            Surface::Routes => (&self.routes_host, ROUTES_HOST),
            Surface::Geocoding => (&self.geocoding_host, GEOCODING_HOST),
        };
        let host = if configured.trim().is_empty() {
            default
        } else {
            configured.as_str()
        };
        host.trim_end_matches('/').to_owned()
    }

    /// The time one request may take.
    pub fn timeout(&self) -> Duration {
        seconds(self.timeout.get())
    }

    /// The time to connect.
    pub fn connect_timeout(&self) -> Duration {
        seconds(self.connect_timeout.get())
    }

    /// Attempts per request: the retries plus one.
    pub fn attempts(&self) -> u32 {
        u32::try_from(self.retries.get()).unwrap_or(0).saturating_add(1)
    }

    /// The pause between attempts.
    pub fn retry_delay(&self) -> Duration {
        Duration::from_millis(u64::try_from(self.retry_delay.get()).unwrap_or(0))
    }

    /// The configured cache store; `None` for the default one.
    pub fn cache_store(&self) -> Option<&str> {
        self.cache_store
            .as_deref()
            .map(str::trim)
            .filter(|store| !store.is_empty())
    }

    /// How long a cached answer lives.
    pub fn cache_ttl(&self) -> Duration {
        seconds(self.cache_ttl.get())
    }

    /// The paginated search cap.
    pub fn max_pages(&self) -> u32 {
        u32::try_from(self.max_pages.get()).unwrap_or(u32::MAX)
    }

    /// The configured log channel; `None` for the default one.
    pub fn log_channel(&self) -> Option<&str> {
        self.log_channel
            .as_deref()
            .map(str::trim)
            .filter(|channel| !channel.is_empty())
    }

    /// Whether any surface is rate limited.
    pub fn rate_limited(&self) -> bool {
        self.places_rate_limit_enabled || self.routes_rate_limit_enabled || self.geocoding_rate_limit_enabled
    }

    /// The surface's rate limit, `None` when it is off.
    pub fn rate_limits(&self, surface: Surface) -> Option<RateLimitSettings> {
        let (enabled, limit, per, adaptive, max_wait, jitter) = match surface {
            Surface::Places => (
                self.places_rate_limit_enabled,
                self.places_rate_limit,
                self.places_rate_limit_per,
                self.places_rate_limit_adaptive,
                self.places_rate_limit_max_wait,
                self.places_rate_limit_jitter,
            ),
            Surface::Routes => (
                self.routes_rate_limit_enabled,
                self.routes_rate_limit,
                self.routes_rate_limit_per,
                self.routes_rate_limit_adaptive,
                self.routes_rate_limit_max_wait,
                self.routes_rate_limit_jitter,
            ),
            Surface::Geocoding => (
                self.geocoding_rate_limit_enabled,
                self.geocoding_rate_limit,
                self.geocoding_rate_limit_per,
                self.geocoding_rate_limit_adaptive,
                self.geocoding_rate_limit_max_wait,
                self.geocoding_rate_limit_jitter,
            ),
        };
        let owner = self.rate_limit_owner.trim();
        enabled.then(|| RateLimitSettings {
            owner: if owner.is_empty() { "app" } else { owner }.to_owned(),
            limit: u32::try_from(limit.get()).unwrap_or(u32::MAX),
            per,
            adaptive,
            max_wait: max_wait.map(Duration::from_millis),
            jitter: jitter.map(Duration::from_millis),
        })
    }

    /// The field mask for `autocomplete`, `search`, `routes` or `details`.
    pub(crate) fn field_mask(&self, endpoint: FieldMask) -> &str {
        match endpoint {
            FieldMask::Details => &self.details_field_mask,
            FieldMask::Autocomplete => &self.autocomplete_field_mask,
            FieldMask::Search => &self.search_field_mask,
            FieldMask::Routes => &self.routes_field_mask,
        }
    }
}

/// The four configured field masks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FieldMask {
    Details,
    Autocomplete,
    Search,
    Routes,
}

fn seconds(value: i64) -> Duration {
    Duration::from_secs(u64::try_from(value).unwrap_or(0))
}
