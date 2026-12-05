# Changelog

All notable changes to `google-places-for-rust-laravel` are documented in this file. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## Unreleased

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
