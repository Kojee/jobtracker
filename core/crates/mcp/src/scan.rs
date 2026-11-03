//! Scan tools (package 10): scan_companies, get_snapshot_text, apply_scan, update_company, list_captures,
//! get_capture_text, apply_capture, skip_capture, fetch_details, status.
//! Ports `fetch_listings.py`, `apply_scan.py`, `captures.py`, `fetch_details.py`, `status.py` over
//! `model` + `scrape` + `adapters`. Snapshot files go under `<data_dir>/snapshots/<yyyymmdd>/`.

use crate::Tool;

pub fn tools() -> Vec<Tool> {
    vec![]
}
