use axum::{
    Router, ServiceExt,
    extract::{DefaultBodyLimit, Request},
    routing::{delete, get, post},
};
use dotenv::dotenv;
use tower::Layer;
use tower_http::{
    compression::CompressionLayer,
    normalize_path::NormalizePathLayer,
    services::{ServeDir, ServeFile},
};

#[macro_use]
extern crate lazy_static;

mod config;
mod health;
mod note;
mod status;
mod store;

async fn api_not_found() -> axum::http::StatusCode {
    axum::http::StatusCode::NOT_FOUND
}

#[tokio::main]
async fn main() {
    dotenv().ok();

    // VERBOSITY is the documented operator knob; RUST_LOG still wins when set.
    env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or(config::VERBOSITY.as_str()),
    )
    .init();

    if !store::can_reach_cache() {
        println!("cannot reach cache");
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

    let api_routes = Router::new()
        .nest("/v3", v3_routes)
        .fallback(api_not_found);

    let index = format!("{}{}", config::FRONTEND_PATH.to_string(), "/index.html");
    let serve_dir =
        ServeDir::new(config::FRONTEND_PATH.to_string()).fallback(ServeFile::new(index));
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
        );

    let app = NormalizePathLayer::trim_trailing_slash()
        .layer(app.layer(axum::middleware::from_fn(log_requests)));

    let listener = tokio::net::TcpListener::bind(config::LISTEN_ADDR.to_string())
        .await
        .unwrap();
    log::info!("listening on {}", listener.local_addr().unwrap());
    println!("listening on {}", listener.local_addr().unwrap());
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
