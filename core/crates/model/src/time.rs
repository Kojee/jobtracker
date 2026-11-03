//! The one place date-times are converted for SQLite: RFC 3339, microseconds, literal `Z`
//! (`2025-10-01T12:34:56.920667Z`), same as the Django importer writes. Parsing also accepts the plain
//! `YYYY-MM-DD HH:MM:SS[.ffffff]` form (UTC). Dates are `YYYY-MM-DD`.

pub use crate::sql::{fmt_date as date_to_db, fmt_dt as to_db, parse_date as date_from_db, parse_dt as from_db};
