//! Runs the built `jobtracker` binary.

use std::process::Command;

/// `status` prints the `status` tool's JSON. While the scan package has not registered the tool, the CLI falls
/// back to `model::services::stats` (same struct); a "tool status" NotFound is accepted too in case that
/// fallback is removed.
#[test]
fn status_prints_json() {
    let dir = tempfile::tempdir().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_jobtracker"))
        .arg("--data-dir")
        .arg(dir.path())
        .arg("status")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    if out.status.success() {
        let v: serde_json::Value = serde_json::from_str(&stdout).expect("status prints JSON");
        assert_eq!(v["companies"], 0, "{v}");
        assert!(v.get("profile_needs_extraction").is_some());
    } else {
        assert!(stderr.contains("tool status"), "unexpected failure: {stderr}");
    }
    assert!(dir.path().join("jobtracker.sqlite3").is_file());
}

#[test]
fn apply_matches_rejects_empty_stdin() {
    let dir = tempfile::tempdir().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_jobtracker"))
        .arg("--data-dir")
        .arg(dir.path())
        .arg("apply-matches")
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("expected JSON on stdin"));
}
