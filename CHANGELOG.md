# Changelog

All notable changes to `google-places-for-rust-laravel` are documented in this file. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## 0.2.0 - 2026-12-17

### Changed

- Builds on Laravel Rust 0.4 (`laravel-rust = "0.4"`) and the 0.2 roundly crates.
- `ValidCoordinates` and `ValidPlaceId` read the 0.4 opaque `InputValue` through its accessors; what they
  accept is unchanged.

## 0.1.0 - 2026-12-16

### Added

- The Laravel Rust twin of `google-places-for-laravel`: place details, autocomplete with sessions,
  text and nearby search with pagination, find-place, forward and reverse geocoding, travel
  distances and distance matrices, and place photos (key-free URI, bytes, storage) over the
  Places API (New), the Routes API and the Geocoding API.
- Requests, cache keys, mapped results and error messages byte-identical to the PHP twin (goldens).
- Per-surface rate limits through `http-client-rate-limits-for-rust-laravel`, retries on lost
  connections only, a timeout over the whole response and bounded bodies.
- The opt-in response cache, `PlacesResponseReceived` / `PlacesRequestFailed` events, opt-in
  logging, the `google-places:check` command, `ValidCoordinates` / `ValidPlaceId` rules (en + sk),
  the `google_places` geolocation provider and `GooglePlacesFake`.
- The API key is masked in every error, event, log line, `Debug` output and printed photo URL.

### Changed

- Builds on Laravel Rust 0.3 (`laravel-rust = "0.3"`).
- Redirects are never followed automatically, so the API key header can't reach another host;
  `photo_contents` follows Google's image redirect itself, without the key (up to 5 hops). The PHP
  twin does the same.
- `details` percent-encodes the place id, and a `.` or `..` place id or photo-name segment is refused
  with `InvalidArgument` before anything is sent (both twins).
- `ValidPlaceId` refuses a trailing newline (both twins).
- `PlacesResponseReceived` / `PlacesRequestFailed` are dispatched at once, also inside a host
  transaction that later rolls back, as the PHP twin's events.
- `ApiFailure.body` keeps at most 8 KiB of the response, as documented.
- `GeolocationServiceProvider`, `HttpClientRateLimitsServiceProvider` and both crates
  (`geolocation`, `rate_limits`) are re-exported, so one `cargo add` is enough.

### Fixed

- The session, matrix and photo handles a `GooglePlacesFake` hands out go through that fake (with
  or without an application) instead of the container's client; handles take a client with `via`.
  A fake clone shares its seeds and recorded calls.
- `GooglePlacesFake` refuses the queries the real actions refuse (too many types or region codes, a
  radius out of range, a coordinate that isn't finite) before recording; a fake paginator fails on
  its first page.
- The `google_places` geolocation provider fails on a malformed Google answer instead of reading
  it as "no location", as the PHP twin does.
- `redact(text, None)` masks the configured `GOOGLE_PLACES_API_KEY`, as PHP's `Redactor::redact`
  does (nothing outside an application).
- The README usage example compiles as written (it borrowed nothing and moved two strings out of
  a reference); a test now pins every README line to `tests/readme.rs`.
