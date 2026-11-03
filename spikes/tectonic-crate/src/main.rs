//! Compile a .tex file in-process with the `tectonic` crate.
//!
//!   tectonic-spike <file.tex> <out_dir> [--bundle <url|dir|.zip|.ttb>] [--cache-dir <dir>] [--offline]
//!
//! * no --bundle: the default network bundle (same URL as the CLI), cached under --cache-dir or the default
//!   Tectonic cache (`$XDG_CACHE_HOME/Tectonic` or `~/Library/Caches/Tectonic`).
//! * --bundle <dir|zip|ttb>: a local bundle, fully offline, no cache involved.
//! * --offline: `only_cached`, fail instead of downloading anything that is not already cached (pre-seeded cache).
use std::path::PathBuf;
use std::time::Instant;

use tectonic::config::PersistentConfig;
use tectonic::driver::{OutputFormat, PassSetting, ProcessingSessionBuilder};
use tectonic::status::{plain::PlainStatusBackend, ChatterLevel};

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned())
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let usage = "usage: tectonic-spike <file.tex> <out_dir> [--bundle X] [--cache-dir D] [--offline]";
    let input = std::fs::canonicalize(args.get(1).expect(usage))?;
    let out_dir = PathBuf::from(args.get(2).expect(usage));
    let only_cached = args.iter().any(|a| a == "--offline");
    let cache_dir = arg(&args, "--cache-dir").map(PathBuf::from);
    std::fs::create_dir_all(&out_dir)?;

    let t0 = Instant::now();
    let mut status = PlainStatusBackend::new(ChatterLevel::Normal);
    let config = PersistentConfig::open(false).map_err(|e| anyhow::anyhow!("{e:?}"))?;

    let source = arg(&args, "--bundle").unwrap_or_else(|| config.default_bundle_loc().to_string());
    let bundle = tectonic_bundles::detect_bundle(source.clone(), only_cached, cache_dir.as_ref().map(|d| d.join("bundles")))
        .map_err(|e| anyhow::anyhow!("{e:?}"))?
        .ok_or_else(|| anyhow::anyhow!("cannot open bundle {source}"))?;
    let format_cache = match &cache_dir {
        Some(d) => d.join("formats"),
        None => config.format_cache_path().map_err(|e| anyhow::anyhow!("{e:?}"))?,
    };
    std::fs::create_dir_all(&format_cache)?;

    let mut sb = ProcessingSessionBuilder::default();
    sb.bundle(bundle)
        .primary_input_path(&input)
        .tex_input_name(input.file_name().unwrap().to_str().unwrap())
        .filesystem_root(input.parent().unwrap())
        .format_name("latex")
        .format_cache_path(format_cache)
        .keep_logs(true)
        .keep_intermediates(false)
        .print_stdout(false)
        .output_format(OutputFormat::Pdf)
        .pass(PassSetting::Default)
        .output_dir(&out_dir);

    let mut sess = sb.create(&mut status).map_err(|e| anyhow::anyhow!("{e:?}"))?;
    match sess.run(&mut status) {
        Ok(_) => {
            println!("ok in {:.2}s -> {}", t0.elapsed().as_secs_f64(), out_dir.display());
            Ok(())
        }
        Err(e) => anyhow::bail!("compile failed after {:.2}s: {e:?}", t0.elapsed().as_secs_f64()),
    }
}
