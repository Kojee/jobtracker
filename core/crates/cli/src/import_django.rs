//! Import the Django app's data folder. Package 7 (wave 1) implements this.
//!
//! Source layout (old repo `data/`): `db.sqlite3` with `tracker_*` tables, `snapshots/<yyyymmdd>/*.{html,txt}`,
//! `documents/<id>/` (current.pdf, rev_<id>.pdf, build/), `uploads/cv/<file>`.
//! Target: the same ids in the new tables (so paths and foreign keys stay valid), files copied under the
//! new data dir with `html_path` / `text_path` / `pdf_path` / `cv_file` rewritten to the new locations.
//! Must be idempotent with `replace = true` and refuse to run on a non-empty target otherwise.

use std::path::Path;

use serde_json::Value;

pub fn run(_core: &mcp::Core, _django_data_dir: &Path, _replace: bool) -> anyhow::Result<Value> {
    anyhow::bail!("import_django not implemented yet (package 7)")
}
