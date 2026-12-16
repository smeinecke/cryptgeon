use axum::{
    Router, ServiceExt,
    extract::{DefaultBodyLimit, Request},
    http::{HeaderValue, header},
    routing::{delete, get, post},
};
use dotenv::dotenv;
use tower::Layer;
use tower_http::{
    compression::CompressionLayer, normalize_path::NormalizePathLayer, services::ServeDir,
    set_header::SetResponseHeaderLayer,
};

use cryptgeon::{config, csp, health, note, status, store};

async fn api_not_found() -> axum::http::StatusCode {
    axum::http::StatusCode::NOT_FOUND
}

#[tokio::main]
async fn main() {
    dotenv().ok();
    config::validate();
    // VERBOSITY is the documented operator knob; RUST_LOG still wins when set.
    env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or(config::VERBOSITY.as_str()),
    )
    .init();

    // The cache is typically started alongside the app (docker compose,
    // kubernetes) and may need a moment to become ready - depends_on only
    // waits for the container to exist, not for valkey to accept connections.
    // Retry for a grace period instead of crash-looping fresh deployments.
    let mut cache_ready = false;
    for attempt in 0..30 {
        if store::can_reach_cache() {
            cache_ready = true;
            break;
        }
        if attempt == 0 {
            log::warn!("cache not ready yet, waiting");
        }
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    }
    if !cache_ready {
        panic!("cannot reach cache");
    }

    let notes_routes = Router::new()
        .route("/", post(note::create))
        .route("/{id}", delete(note::view))
        .route("/{id}", get(note::preview));
    let health_routes = Router::new().route("/healthz", get(health::report_health));
    let status_routes = Router::new().route("/status", get(status::get_status));
    let v3_routes = Router::new()
        .nest("/notes", notes_routes)
        .merge(status_routes);

    // Note metadata and ciphertext must never be cached by browsers or shared
    // proxies - previews would otherwise survive the note they describe.
    let api_routes = Router::new()
        .nest("/v3", v3_routes)
        .fallback(api_not_found)
        .layer(SetResponseHeaderLayer::if_not_present(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ));

    // index.html is served through csp::spa_index (per-request nonce) for "/"
    // and unknown paths; real asset files are served statically.
    let serve_dir = ServeDir::new(config::FRONTEND_PATH.to_string())
        .append_index_html_on_directories(false)
        .fallback(Router::new().fallback(csp::spa_index));
    let app = Router::new()
        .nest("/api", api_routes)
        .merge(health_routes)
        .fallback_service(serve_dir)
        .layer(DefaultBodyLimit::max(*config::LIMIT))
        .layer(
            CompressionLayer::new()
                .br(true)
                .deflate(true)
                .gzip(true)
                .zstd(true),
        )
        // Fallback CSP for non-SPA responses (assets, API). spa_index sets
        // a stricter nonce-based policy on index.html itself.
        .layer(SetResponseHeaderLayer::if_not_present(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(
                "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob: https:; font-src 'self'; connect-src 'self'; worker-src 'self' blob:; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'",
            ),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            header::REFERRER_POLICY,
            HeaderValue::from_static("no-referrer"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            header::X_FRAME_OPTIONS,
            HeaderValue::from_static("DENY"),
        ));

    let app = NormalizePathLayer::trim_trailing_slash()
        .layer(app.layer(axum::middleware::from_fn(log_requests)));

    let listener = tokio::net::TcpListener::bind(config::LISTEN_ADDR.to_string())
        .await
        .unwrap();
    log::info!("listening on {}", listener.local_addr().unwrap());
    axum::serve(listener, ServiceExt::<Request>::into_make_service(app))
        .await
        .unwrap();
}

/// Request logging at info level. Note ids are capability tokens - knowing the
/// id is enough to consume the note - so they are redacted before anything can
/// reach a log aggregation pipeline.
fn redact_path(path: &str) -> String {
    let segments: Vec<&str> = path.split('/').collect();
    let mut out = Vec::with_capacity(segments.len());
    for (i, seg) in segments.iter().enumerate() {
        let is_id = i > 0 && matches!(segments[i - 1], "note" | "notes") && !seg.is_empty();
        out.push(if is_id { "<id>" } else { seg });
    }
    out.join("/")
}

async fn log_requests(
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    let method = req.method().clone();
    let path = redact_path(req.uri().path());
    let start = std::time::Instant::now();
    let res = next.run(req).await;
    log::info!(
        "{} {} -> {} ({}ms)",
        method,
        path,
        res.status().as_u16(),
        start.elapsed().as_millis()
    );
    res
}
