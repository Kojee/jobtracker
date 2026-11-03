//! Localhost server. Package 13 (wave 2) fills it. Contract:
//!
//! - Binds `127.0.0.1:<port>` (port from the `setting` table, default 47831; 0 picks a free port).
//! - Every request needs `Authorization: Bearer <token>` (token from `setting`, generated on first run),
//!   except `GET /health`.
//! - Routes (JSON, same payloads the Django app returned so `extension/` keeps working):
//!   `GET  /health`                        -> {"ok": true, "version": "..."}
//!   `POST /api/captures/`                 {url, title, html, text?} -> Capture
//!   `GET  /api/autofill/?url=|position=`  -> {position, fields, answers, documents}
//!   `GET  /api/documents/<id>/pdf/`       -> application/pdf
//!   `GET  /api/positions/by-url/?url=`    -> PositionSummary | 404
//!   `GET  /api/positions/ready/`          -> [{id, company_name, title}] prepared positions still new/looking (popup picker)
//!   `PATCH /api/positions/<id>/`          {status: "applied"} -> PositionSummary ("Mark as applied" in the popup)
//!   `POST /mcp` and `GET /mcp`            streamable HTTP MCP transport (mounted from `mcp::router`)
//! - `Server::start` returns a handle; `stop` shuts down gracefully. The UIs call these through the FFI.

use std::net::SocketAddr;

pub const DEFAULT_PORT: u16 = 47831;

pub struct ServerHandle {
    pub addr: SocketAddr,
}

pub struct Server;

impl Server {
    pub fn start(_core: mcp::Core, _port: u16, _token: String) -> types::Result<ServerHandle> {
        unimplemented!("package 13")
    }

    pub fn stop(_handle: ServerHandle) {
        unimplemented!("package 13")
    }
}
