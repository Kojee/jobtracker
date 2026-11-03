//! Localhost server. Contract:
//!
//! - Binds `127.0.0.1:<port>` (port from the `setting` table, default 47831; 0 picks a free port).
//! - Every request needs `Authorization: Bearer <token>` (token from `setting`, generated on first run),
//!   except `GET /health` and CORS preflights.
//! - Routes (JSON, same payloads the Django app returned so `extension/` keeps working):
//!   `GET  /health`                        -> {"ok": true, "version": "..."}
//!   `POST /api/captures/`                 {url, title, html, text?} -> Capture
//!   `GET  /api/autofill/?url=|position=`  -> {position, fields, answers, documents}
//!   `GET  /api/documents/<id>/pdf/`       -> application/pdf
//!   `GET  /api/positions/by-url/?url=`    -> PositionSummary | 404
//!   `GET  /api/positions/ready/`          -> [{id, company_name, title}] prepared positions still new/looking (popup picker)
//!   `PATCH /api/positions/<id>/`          {status: "applied"} -> PositionSummary ("Mark as applied" in the popup)
//!   `POST /mcp`                           streamable HTTP MCP transport (stateless, JSON responses)
//!
//!   PositionSummary is `model::positions::PositionItem` as JSON (every position column plus `company_name`,
//!   `priority`, `score_stale`, `comment_count`, `has_tailored_cv`, `has_cover_letter`).
//! - `Server::start` returns a handle; `stop` shuts down gracefully. The server runs on its own tokio runtime
//!   thread, so the synchronous FFI can start and stop it.

use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::{header, HeaderName, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;
use tower_http::cors::{AllowOrigin, CorsLayer};
use types::Error;

mod mcp_handler;
mod routes;

pub use mcp_handler::McpHandler;

pub const DEFAULT_PORT: u16 = 47831;
/// `setting` keys.
pub const PORT_SETTING: &str = "server.port";
pub const TOKEN_SETTING: &str = "server.token";
/// Extension captures carry whole pages (Django allowed 50 MB).
const MAX_BODY_BYTES: usize = 50 * 1024 * 1024;
/// How long `stop` waits for open connections before dropping them.
const SHUTDOWN_GRACE: Duration = Duration::from_secs(5);

#[derive(Clone)]
pub(crate) struct AppState {
    pub(crate) core: mcp::Core,
    token: Arc<str>,
}

/// A running server. Dropping it stops the server too.
pub struct ServerHandle {
    pub addr: SocketAddr,
    pub token: String,
    shutdown: Option<oneshot::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl ServerHandle {
    /// `http://127.0.0.1:<port>`
    pub fn base_url(&self) -> String {
        format!("http://{}", self.addr)
    }

    fn shutdown_and_join(&mut self) {
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(());
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for ServerHandle {
    fn drop(&mut self) {
        self.shutdown_and_join();
    }
}

pub struct Server;

impl Server {
    /// Start with every registered MCP tool and prompt.
    pub fn start(core: mcp::Core, port: u16, token: String) -> types::Result<ServerHandle> {
        let handler = McpHandler::with_registry(core.clone());
        Self::start_with(core, port, token, handler)
    }

    /// Start on the port and token stored in the `setting` table, creating them on first run
    /// (port `DEFAULT_PORT`, a random 32-byte hex token).
    pub fn start_from_settings(core: mcp::Core) -> types::Result<ServerHandle> {
        let (port, token) = ensure_settings(&core.db)?;
        Self::start(core, port, token)
    }

    /// Start with a custom MCP handler (tests inject their own tool list).
    pub fn start_with(core: mcp::Core, port: u16, token: String, handler: McpHandler) -> types::Result<ServerHandle> {
        if token.is_empty() {
            return Err(Error::Invalid("server token must not be empty".into()));
        }
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
            .map_err(|e| Error::Other(format!("cannot listen on 127.0.0.1:{port}: {e}")))?;
        listener.set_nonblocking(true)?;
        let addr = listener.local_addr()?;
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("jobtracker-server")
            .enable_all()
            .build()?;
        let ct = CancellationToken::new();
        let app = router(core, token.clone(), handler, ct.clone());
        let (tx, rx) = oneshot::channel::<()>();
        let thread = std::thread::Builder::new()
            .name("jobtracker-server".into())
            .spawn(move || runtime.block_on(serve(listener, app, rx, ct)))?;
        tracing::info!(%addr, "jobtracker server listening");
        Ok(ServerHandle {
            addr,
            token,
            shutdown: Some(tx),
            thread: Some(thread),
        })
    }

    /// Graceful shutdown: stop accepting, let in-flight requests finish (up to a few seconds), join the thread.
    pub fn stop(mut handle: ServerHandle) {
        handle.shutdown_and_join();
    }
}

async fn serve(listener: TcpListener, app: Router, stop: oneshot::Receiver<()>, ct: CancellationToken) {
    let listener = match tokio::net::TcpListener::from_std(listener) {
        Ok(l) => l,
        Err(e) => {
            tracing::error!("jobtracker server: {e}");
            return;
        }
    };
    let (graceful_tx, graceful_rx) = oneshot::channel::<()>();
    let server = tokio::spawn(async move {
        axum::serve(listener, app)
            .with_graceful_shutdown(async move {
                let _ = graceful_rx.await;
            })
            .await
    });
    // Either `stop` was called or the handle was dropped.
    let _ = stop.await;
    ct.cancel();
    let _ = graceful_tx.send(());
    match tokio::time::timeout(SHUTDOWN_GRACE, server).await {
        Ok(Ok(Ok(()))) => {}
        Ok(Ok(Err(e))) => tracing::error!("jobtracker server: {e}"),
        Ok(Err(e)) => tracing::error!("jobtracker server task: {e}"),
        Err(_) => tracing::warn!("jobtracker server: connections still open after shutdown grace period"),
    }
}

/// Read the port and token from `setting`, writing defaults when missing.
pub fn ensure_settings(db: &model::Db) -> types::Result<(u16, String)> {
    let port = match model::settings::get(db, PORT_SETTING)? {
        Some(p) => p
            .trim()
            .parse::<u16>()
            .map_err(|_| Error::Invalid(format!("{PORT_SETTING}: not a port number: {p}")))?,
        None => {
            model::settings::set(db, PORT_SETTING, &DEFAULT_PORT.to_string())?;
            DEFAULT_PORT
        }
    };
    let token = match model::settings::get(db, TOKEN_SETTING)?.filter(|t| !t.trim().is_empty()) {
        Some(t) => t.trim().to_string(),
        None => {
            let t = generate_token()?;
            model::settings::set(db, TOKEN_SETTING, &t)?;
            t
        }
    };
    Ok((port, token))
}

/// 32 random bytes, hex encoded.
pub fn generate_token() -> types::Result<String> {
    let mut buf = [0u8; 32];
    getrandom::fill(&mut buf).map_err(|e| Error::Other(format!("random token: {e}")))?;
    Ok(buf.iter().map(|b| format!("{b:02x}")).collect())
}

fn router(core: mcp::Core, token: String, handler: McpHandler, ct: CancellationToken) -> Router {
    let state = AppState {
        core,
        token: Arc::from(token),
    };
    let api = Router::new()
        .route("/api/captures/", post(routes::create_capture))
        .route("/api/autofill/", get(routes::autofill))
        .route("/api/documents/:id/pdf/", get(routes::document_pdf))
        .route("/api/positions/by-url/", get(routes::position_by_url))
        .route("/api/positions/ready/", get(routes::ready_positions))
        .route("/api/positions/:id/", patch(routes::update_position))
        .route_service("/mcp", handler.into_service(ct))
        .layer(middleware::from_fn_with_state(state.clone(), require_token))
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES));
    Router::new()
        .route("/health", get(routes::health))
        .merge(api)
        .with_state(state)
        .layer(cors())
}

/// The extension (any `chrome-extension://` origin) and local pages may call the API with the bearer token.
fn cors() -> CorsLayer {
    CorsLayer::new()
        .allow_origin(AllowOrigin::predicate(|origin: &HeaderValue, _| {
            let Ok(o) = origin.to_str() else { return false };
            o.starts_with("chrome-extension://") || is_local_origin(o)
        }))
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([
            header::AUTHORIZATION,
            header::CONTENT_TYPE,
            header::ACCEPT,
            HeaderName::from_static("mcp-session-id"),
            HeaderName::from_static("mcp-protocol-version"),
            HeaderName::from_static("last-event-id"),
        ])
        .expose_headers([header::CONTENT_DISPOSITION, HeaderName::from_static("mcp-session-id")])
}

fn is_local_origin(origin: &str) -> bool {
    let rest = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"))
        .unwrap_or("");
    let host = match rest.rsplit_once(':') {
        Some((h, port)) if port.chars().all(|c| c.is_ascii_digit()) => h,
        _ => rest,
    };
    matches!(host, "localhost" | "127.0.0.1" | "[::1]")
}

async fn require_token(State(st): State<AppState>, req: Request, next: Next) -> Response {
    let given = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::trim);
    match given {
        Some(t) if constant_time_eq(t.as_bytes(), st.token.as_bytes()) => next.run(req).await,
        _ => (
            StatusCode::UNAUTHORIZED,
            [(header::WWW_AUTHENTICATE, "Bearer")],
            Json(serde_json::json!({ "error": "missing or invalid bearer token" })),
        )
            .into_response(),
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests;
