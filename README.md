<!-- roundly-hero:start -->
<p align="center">
  <a href="https://roundly-consulting.com/open-source/docs/google-places-for-rust-laravel?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=google-places-for-rust-laravel">
    <img src="https://raw.githubusercontent.com/roundly-consulting/google-places-for-rust-laravel/main/art/hero.png" alt="Google Places for Rust Laravel — Roundly open source" width="100%">
  </a>
</p>
<!-- roundly-hero:end -->

<!-- roundly-badges:start -->
<p align="center">
  <a href="https://crates.io/crates/google-places-for-rust-laravel"><img src="https://img.shields.io/crates/v/google-places-for-rust-laravel?style=flat-square&label=release" alt="Latest release"></a>
  <a href="https://docs.rs/google-places-for-rust-laravel"><img src="https://img.shields.io/docsrs/google-places-for-rust-laravel?style=flat-square&label=docs.rs" alt="docs.rs"></a>
  <a href="https://github.com/roundly-consulting/google-places-for-rust-laravel/actions/workflows/run-tests.yml"><img src="https://img.shields.io/github/actions/workflow/status/roundly-consulting/google-places-for-rust-laravel/run-tests.yml?branch=main&style=flat-square&label=tests" alt="Tests"></a>
  <a href="https://github.com/roundly-consulting/google-places-for-rust-laravel/actions/workflows/lint.yml"><img src="https://img.shields.io/github/actions/workflow/status/roundly-consulting/google-places-for-rust-laravel/lint.yml?branch=main&style=flat-square&label=lint" alt="Lint"></a>
  <a href="https://donate.stripe.com/dRmeVe8FX5PF1Qd9pXcEw00"><img src="https://img.shields.io/badge/donate-support%20our%20open%20source-F24E29?style=flat-square&logo=stripe&logoColor=white" alt="Donate"></a>
  <a href="https://www.patreon.com/cw/roundly"><img src="https://img.shields.io/badge/patreon-become%20a%20patron-F96854?style=flat-square&logo=patreon&logoColor=white" alt="Patreon"></a>
  <a href="https://roundly-consulting.com/support-us?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=google-places-for-rust-laravel#crypto"><img src="https://img.shields.io/badge/crypto-BTC%20%C2%B7%20ETH%20%C2%B7%20BNB%20%C2%B7%20SOL-F7931A?style=flat-square&logo=bitcoin&logoColor=white" alt="Crypto"></a>
</p>
<!-- roundly-badges:end -->

# Google Places for Rust Laravel

Place search, autocomplete sessions, details, photos, geocoding and travel distances for
[Laravel Rust](https://crates.io/crates/laravel-rust), over Google's Places API (New), Routes API
and Geocoding API, with per-surface rate limits, an opt-in cache, events and a fake for tests.

## Installation

Requires Rust 1.99 and Laravel Rust 0.4.

```bash
cargo add google-places-for-rust-laravel
```

The crate's `sqlite`, `postgres` and `mysql` features are for its standalone builds, tests and
docs.rs only: your app's own `laravel-rust` driver feature (`database-postgres`, `database-mysql`
or `database-sqlite`) completes the build.

Register the provider after the two it builds on (both re-exported by this crate), and set
`GOOGLE_PLACES_API_KEY`:

```rust
use google_places_for_rust_laravel::{
    GeolocationServiceProvider, GooglePlacesServiceProvider, HttpClientRateLimitsServiceProvider,
};

providers.add(HttpClientRateLimitsServiceProvider);
providers.add(GeolocationServiceProvider);
providers.add(GooglePlacesServiceProvider);
```

## Usage

Suggest places while the user types, look up the chosen one, then search and measure a trip:

```rust
use google_places_for_rust_laravel::data::{DistanceQuery, PhotoQuery, TextSearchQuery};
use google_places_for_rust_laravel::google_places;

let places = google_places().await?;

let predictions = places.autocomplete("Luxury Restaurant".into()).await?;
let place = places.details(predictions[0].place_id.as_str().into()).await?; // Option<Place>

if let Some(place) = place {
    let (name, address) = (&place.name, &place.formatted_address);
    let open = place.is_open_now();
    let point = place.coordinates();                                         // Option<Location>
    // Key-free and short-lived, safe for the browser.
    let photo = places.photo(PhotoQuery::new(&place.photos[0]).size(800, 1600)).url().await?;
}

let brunch = places
    .text_search(TextSearchQuery::new("vegan brunch").open_now(true).with_min_rating(4.0).take(10))
    .await?;                                                                 // Vec<Place>

let trip = places
    .distance(DistanceQuery::new((48.1486, 17.1077), (48.2082, 16.3738)).driving()) // Bratislava → Vienna
    .await?;
let trip = trip.first().expect("one destination");
let km = &trip.human_readable_distance;                                      // "79.8 km"
let time = &trip.human_readable_duration;                                    // "1h 5m"
```

<!-- roundly-docs:start -->
## Documentation

The full documentation (configuration, every feature and its API, and testing) lives on our
website: **[roundly-consulting.com/open-source/docs/google-places-for-rust-laravel](https://roundly-consulting.com/open-source/docs/google-places-for-rust-laravel?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=google-places-for-rust-laravel)**

Release notes are in [CHANGELOG.md](CHANGELOG.md). To contribute, see the
[contributing guide](https://github.com/roundly-consulting/.github/blob/main/CONTRIBUTING.md).
<!-- roundly-docs:end -->

<!-- roundly-support:start -->
## Support our work

This crate is free and open source, built and maintained by
[Roundly Consulting](https://roundly-consulting.com/open-source?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=google-places-for-rust-laravel).
If it saves you time, please consider supporting our open-source work — a one-time donation, a
monthly pledge on Patreon or a crypto donation helps fund maintenance, new features and new
packages.

<a href="https://donate.stripe.com/dRmeVe8FX5PF1Qd9pXcEw00"><img src="https://img.shields.io/badge/Donate-Support%20Roundly%20open%20source-F24E29?style=for-the-badge&logo=stripe&logoColor=white" alt="Donate to Roundly open source"></a>
<a href="https://www.patreon.com/cw/roundly"><img src="https://img.shields.io/badge/Patreon-Become%20a%20patron-F96854?style=for-the-badge&logo=patreon&logoColor=white" alt="Become a patron on Patreon"></a>
<a href="https://roundly-consulting.com/support-us?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=google-places-for-rust-laravel#crypto"><img src="https://img.shields.io/badge/Crypto-BTC%20%C2%B7%20ETH%20%C2%B7%20BNB%20%C2%B7%20SOL-F7931A?style=for-the-badge&logo=bitcoin&logoColor=white" alt="Donate crypto: BTC, ETH, BNB or SOL"></a>
<!-- roundly-support:end -->

## License

The MIT License (MIT). See [LICENSE.md](LICENSE.md).
