//! `jobtracker` CLI. Package 7 (wave 1) owns `import_django.rs`; package 14 (wave 2) owns the rest.
//! Every subcommand prints JSON on stdout (the same structs the MCP tools return) and logs on stderr, so
//! the old skills' `2>/dev/null` habit keeps working during the transition.

use std::io::Read;
use std::path::Path;

use clap::{Parser, Subcommand};
use jobtracker_cli::{import_django, seed_demo, server_settings};
use serde_json::{json, Value};

mod fixtures;

#[derive(Parser)]
#[command(name = "jobtracker", version, about = "Job tracker core, headless")]
struct Cli {
    /// Data directory (database, snapshots, documents). Default: the platform app-data folder.
    #[arg(long, global = true)]
    data_dir: Option<std::path::PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// What needs doing (the `status` tool).
    Status,
    /// Fetch every scannable company's careers page.
    Scan {
        #[arg(long)]
        company: Vec<i64>,
        #[arg(long)]
        include_unscrapable: bool,
    },
    /// Download missing job descriptions.
    Details {
        #[arg(long, default_value_t = 50)]
        limit: usize,
        #[arg(long)]
        refetch_thin: bool,
    },
    /// Run one adapter against a URL and print the FetchResult (adapter development).
    Fetch {
        url: String,
    },
    /// Run every adapter against its recorded fixtures and report mismatches.
    CheckFixtures {
        /// Fixtures folder (default: the repo's `core/fixtures`).
        #[arg(long)]
        root: Option<std::path::PathBuf>,
        /// Only these adapters (folder names under the root).
        #[arg(long)]
        adapter: Vec<String>,
    },
    /// Export / apply steps of the skills (same JSON as the MCP tools). Input JSON on stdin for apply-*.
    ExportMatches {
        #[arg(long)]
        all: bool,
        #[arg(long)]
        position: Vec<i64>,
        #[arg(long, default_value_t = 40)]
        limit: usize,
    },
    ApplyMatches,
    ExportSkills {
        #[arg(long)]
        all: bool,
        #[arg(long)]
        position: Vec<i64>,
        #[arg(long, default_value_t = 40)]
        limit: usize,
    },
    ApplySkills,
    ExportProfile,
    ApplyProfile,
    ExportTailor {
        position: i64,
    },
    ApplyTailor {
        position: i64,
        #[arg(long)]
        tex: std::path::PathBuf,
        #[arg(long, default_value = "tailored")]
        note: String,
    },
    ExportPrep {
        #[arg(long, default_value_t = 8)]
        limit: usize,
        #[arg(long, default_value_t = 70)]
        min_score: i32,
        #[arg(long)]
        position: Vec<i64>,
    },
    ApplyPrep {
        position: i64,
    },
    /// Serve the extension API and MCP endpoint until Ctrl-C.
    Serve {
        #[arg(long)]
        port: Option<u16>,
    },
    /// Import the Django app's data folder into this data dir.
    ImportDjango {
        /// The old repo's `data/` folder (contains db.sqlite3, snapshots/, documents/, uploads/).
        path: std::path::PathBuf,
        /// Wipe the target database first.
        #[arg(long)]
        replace: bool,
    },
    /// Fill an empty data folder with a fictional demo dataset (screenshots, demo mode).
    SeedDemo {
        /// Date every demo date is relative to (YYYY-MM-DD). Default: now.
        #[arg(long)]
        today: Option<chrono::NaiveDate>,
        /// Add the demo data even when the folder already has companies or positions (nothing is deleted).
        #[arg(long)]
        force: bool,
        /// Compile every document at the end (needs Tectonic; documents that fail keep their error).
        #[arg(long)]
        compile: bool,
    },
}

fn default_data_dir() -> std::path::PathBuf {
    if let Ok(p) = std::env::var("JOBTRACKER_DATA_DIR") {
        return p.into();
    }
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_else(|_| ".".into());
    if cfg!(target_os = "macos") {
        std::path::PathBuf::from(home).join("Library/Application Support/JobTracker")
    } else if cfg!(target_os = "windows") {
        std::env::var("LOCALAPPDATA")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|_| home.into())
            .join("JobTracker")
    } else {
        std::path::PathBuf::from(home).join(".local/share/jobtracker")
    }
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    if let Cmd::CheckFixtures { root, adapter } = &cli.cmd {
        let root = root.clone().unwrap_or_else(types::fixtures::fixtures_root);
        let report = fixtures::check(&root, adapter)?;
        println!("{}", serde_json::to_string_pretty(&report.json)?);
        if report.failed > 0 {
            std::process::exit(1);
        }
        return Ok(());
    }
    let data_dir = cli.data_dir.unwrap_or_else(default_data_dir);
    std::fs::create_dir_all(&data_dir)?;
    let db = model::Db::open(data_dir.join("jobtracker.sqlite3"))?;
    let core = mcp::Core::new(db, data_dir.clone());

    let out: Value = match cli.cmd {
        Cmd::ImportDjango { path, replace } => import_django::run(&core, &path, replace)?,
        Cmd::SeedDemo { today, force, compile } => seed_demo::run(&core, today, force, compile)?,
        Cmd::Fetch { url } => {
            let detected = adapters::detect_adapter(&url);
            eprintln!("adapter: {} {:?}", detected.adapter, detected.config);
            let http = scrape::ReqwestClient::new()?;
            let ctx = types::scrape::FetchContext::default();
            let res = scrape::fetch_company_listing(&http, &url, &ctx, &adapters::resolve)?;
            serde_json::to_value(res)?
        }
        // Handled above, before the data dir is opened.
        Cmd::CheckFixtures { .. } => anyhow::bail!("check-fixtures is handled before opening the data dir"),
        Cmd::Status => status(&core)?,
        Cmd::Scan {
            company,
            include_unscrapable,
        } => run_to_end(
            &core,
            "start_scan",
            json!({"company_ids": company, "include_unscrapable": include_unscrapable}),
        )?,
        Cmd::Details { limit, refetch_thin } => run_to_end(
            &core,
            "start_fetch_details",
            json!({"limit": limit, "refetch_thin": refetch_thin}),
        )?,
        Cmd::ExportMatches { all, position, limit } => tool(
            &core,
            "export_matches",
            json!({"all": all, "position_ids": position, "limit": limit}),
        )?,
        Cmd::ApplyMatches => tool(&core, "apply_matches", wrap_list(read_stdin_json()?, "matches"))?,
        Cmd::ExportSkills { all, position, limit } => tool(
            &core,
            "export_skills",
            json!({"all": all, "position_ids": position, "limit": limit}),
        )?,
        Cmd::ApplySkills => tool(&core, "apply_skills", read_stdin_json()?)?,
        Cmd::ExportProfile => tool(&core, "export_profile", json!({}))?,
        Cmd::ApplyProfile => tool(&core, "apply_profile", wrap_profile(read_stdin_json()?))?,
        Cmd::ExportTailor { position } => tool(&core, "export_tailor", json!({"position_id": position}))?,
        Cmd::ApplyTailor { position, tex, note } => {
            let tex = read_file(&tex)?;
            tool(
                &core,
                "apply_tailor",
                json!({"position_id": position, "tex": tex, "note": note}),
            )?
        }
        Cmd::ExportPrep {
            limit,
            min_score,
            position,
        } => tool(
            &core,
            "export_prep",
            json!({"limit": limit, "min_score": min_score, "position_ids": position}),
        )?,
        Cmd::ApplyPrep { position } => {
            let mut input = read_stdin_json()?;
            let Value::Object(map) = &mut input else {
                anyhow::bail!("apply-prep expects a JSON object on stdin ({{cv_tex, cover_letter, answers, note}})");
            };
            map.insert("position_id".into(), json!(position));
            tool(&core, "apply_prep", input)?
        }
        Cmd::Serve { port } => serve(core, port)?,
    };
    println!("{}", serde_json::to_string_pretty(&out)?);
    Ok(())
}

fn tool(core: &mcp::Core, name: &str, input: Value) -> anyhow::Result<Value> {
    eprintln!("tool {name}");
    Ok(mcp::call_tool(core, name, input)?)
}

/// Start a background run with `start_tool` and wait for it to end (the process must outlive the run): the
/// final `get_run` answer, with every result.
fn run_to_end(core: &mcp::Core, start_tool: &str, input: Value) -> anyhow::Result<Value> {
    let started = tool(core, start_tool, input)?;
    let id = started["run"]["id"]
        .as_i64()
        .ok_or_else(|| anyhow::anyhow!("{start_tool} returned no run id"))?;
    if started["already_running"] == true {
        eprintln!("run {id} was already running: waiting for it");
    }
    Ok(serde_json::to_value(mcp::runs::wait_until_done(core, id)?)?)
}

/// The `status` tool; falls back to `model::services::stats` while the tool is not registered yet.
fn status(core: &mcp::Core) -> anyhow::Result<Value> {
    match mcp::call_tool(core, "status", json!({})) {
        Err(types::Error::NotFound(m)) if m == "tool status" => {
            eprintln!("status tool not registered yet, using model::services::stats");
            Ok(serde_json::to_value(model::services::stats(&core.db)?)?)
        }
        other => Ok(other?),
    }
}

fn read_file(path: &Path) -> anyhow::Result<String> {
    std::fs::read_to_string(path).map_err(|e| anyhow::anyhow!("reading {}: {e}", path.display()))
}

fn read_stdin_json() -> anyhow::Result<Value> {
    let mut raw = String::new();
    std::io::stdin().read_to_string(&mut raw)?;
    if raw.trim().is_empty() {
        anyhow::bail!("expected JSON on stdin");
    }
    serde_json::from_str(&raw).map_err(|e| anyhow::anyhow!("stdin is not valid JSON: {e}"))
}

/// A bare array becomes `{key: [...]}`; an object is passed through.
fn wrap_list(input: Value, key: &str) -> Value {
    match input {
        Value::Array(_) => json!({ key: input }),
        other => other,
    }
}

/// The profile object itself, or `{"profile": {...}}` (the tool input) as is.
fn wrap_profile(input: Value) -> Value {
    match &input {
        Value::Object(m) if m.len() == 1 && m.contains_key("profile") => input,
        _ => json!({ "profile": input }),
    }
}

fn serve(core: mcp::Core, port: Option<u16>) -> anyhow::Result<Value> {
    let port = match port {
        Some(p) => p,
        None => server_settings::port(&core.db)?,
    };
    let token = server_settings::token(&core.db)?;
    let handle = server::Server::start(core, port, token.clone())?;
    let base = server_settings::base_url(handle.addr.port());
    let info = json!({"url": base, "mcp_url": format!("{base}/mcp"), "token": token});
    println!("{}", serde_json::to_string_pretty(&info)?);
    eprintln!("serving on {base} (Ctrl-C to stop)");
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    rt.block_on(tokio::signal::ctrl_c())?;
    eprintln!("stopping");
    server::Server::stop(handle);
    Ok(json!({"stopped": true}))
}
