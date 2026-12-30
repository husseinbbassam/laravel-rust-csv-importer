use laravel::config;
use laravel::config::cors::{Allowed, Cors};

/// The framework lets every website call the API by default. This app has no login, so no other site may.
#[config::section]
fn cors() -> Cors {
    Cors {
        paths: Vec::new(),
        methods: Allowed::Any,
        origins: Allowed::Any,
        origin_patterns: Vec::new(),
        headers: Allowed::Any,
        exposed_headers: Vec::new(),
        max_age: None,
        credentials: false,
    }
}
