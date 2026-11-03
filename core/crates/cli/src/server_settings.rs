//! Server settings stored in the `setting` table: `server.port` (default `server::DEFAULT_PORT`) and
//! `server.token` (32 random bytes, hex, generated on first use). Shared by `jobtracker serve` and the FFI.

use types::{Error, Result};

pub const PORT_KEY: &str = "server.port";
pub const TOKEN_KEY: &str = "server.token";

/// Configured port, `server::DEFAULT_PORT` when unset or unparsable.
pub fn port(db: &model::Db) -> Result<u16> {
    Ok(model::settings::get(db, PORT_KEY)?
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(server::DEFAULT_PORT))
}

pub fn set_port(db: &model::Db, port: u16) -> Result<()> {
    model::settings::set(db, PORT_KEY, &port.to_string())
}

/// The bearer token, generated and stored when missing.
pub fn token(db: &model::Db) -> Result<String> {
    match model::settings::get(db, TOKEN_KEY)? {
        Some(t) if !t.trim().is_empty() => Ok(t),
        _ => regenerate_token(db),
    }
}

/// Replace the token with a fresh one and return it.
pub fn regenerate_token(db: &model::Db) -> Result<String> {
    let token = generate_token()?;
    model::settings::set(db, TOKEN_KEY, &token)?;
    Ok(token)
}

/// 32 random bytes from the OS, lowercase hex.
pub fn generate_token() -> Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::getrandom(&mut bytes).map_err(|e| Error::Other(format!("random token: {e}")))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// `http://127.0.0.1:<port>`.
pub fn base_url(port: u16) -> String {
    format!("http://127.0.0.1:{port}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_is_generated_once_and_port_defaults() {
        let db = model::Db::open_in_memory().unwrap();
        let t = token(&db).unwrap();
        assert_eq!(t.len(), 64);
        assert!(t.chars().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(token(&db).unwrap(), t);
        assert_ne!(regenerate_token(&db).unwrap(), t);
        assert_eq!(port(&db).unwrap(), server::DEFAULT_PORT);
        set_port(&db, 9123).unwrap();
        assert_eq!(port(&db).unwrap(), 9123);
    }
}
