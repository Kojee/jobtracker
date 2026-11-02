use thiserror::Error;

/// The one error type crossing crate boundaries. Keep variants coarse; details go in the message.
#[derive(Debug, Error)]
pub enum Error {
    /// Row or file does not exist.
    #[error("not found: {0}")]
    NotFound(String),
    /// Caller passed something unusable (bad id, missing field, invalid status value).
    #[error("invalid input: {0}")]
    Invalid(String),
    /// Network or HTTP failure while scraping. `status` is the HTTP status when there was a response.
    #[error("http error for {url}: {message}")]
    Http {
        url: String,
        status: Option<u16>,
        message: String,
    },
    /// A page was fetched but could not be parsed by the adapter that claimed it.
    #[error("parse error ({adapter}): {message}")]
    Parse { adapter: String, message: String },
    /// Tectonic compile failed. The structured errors are on the document; this carries the log tail.
    #[error("latex error: {0}")]
    Latex(String),
    /// SQLite or filesystem failure.
    #[error("storage error: {0}")]
    Storage(String),
    /// Anything else. Prefer a specific variant.
    #[error("{0}")]
    Other(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Invalid(format!("json: {e}"))
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Storage(e.to_string())
    }
}
