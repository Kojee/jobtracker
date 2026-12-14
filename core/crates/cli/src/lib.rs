//! Library half of the CLI crate, so the FFI can reuse the Django importer and the server settings without
//! depending on the binary. `cli` never depends on `ffi`.

pub mod import_django;
pub mod seed_demo;
pub mod server_settings;
