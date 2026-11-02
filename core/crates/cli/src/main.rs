//! `jobtracker` CLI. Package 7 (wave 1) owns `import_django.rs`; package 14 (wave 2) owns the rest.
//! Every subcommand prints JSON on stdout (the same structs the MCP tools return) and logs on stderr, so
//! the old skills' `2>/dev/null` habit keeps working during the transition.

use clap::{Parser, Subcommand};

mod import_django;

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
    CheckFixtures,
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
    let data_dir = cli.data_dir.unwrap_or_else(default_data_dir);
    std::fs::create_dir_all(&data_dir)?;
    let db = model::Db::open(data_dir.join("jobtracker.sqlite3"))?;
    let core = mcp::Core::new(db, data_dir.clone());

    match cli.cmd {
        Cmd::ImportDjango { path, replace } => {
            let report = import_django::run(&core, &path, replace)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        Cmd::Fetch { url } => {
            let detected = adapters::detect_adapter(&url);
            eprintln!("adapter: {} {:?}", detected.adapter, detected.config);
            let http = scrape::ReqwestClient::new()?;
            let ctx = types::scrape::FetchContext::default();
            let res = scrape::fetch_company_listing(&http, &url, &ctx, &|name| adapters::adapter_for(name))?;
            println!("{}", serde_json::to_string_pretty(&res)?);
        }
        _ => anyhow::bail!("not implemented yet (package 14)"),
    }
    Ok(())
}
