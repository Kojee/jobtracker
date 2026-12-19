//! Background runs: `start_scan` and `start_fetch_details` return at once with a run, a worker thread does the
//! fetching, and `get_run` / `list_runs` / `cancel_run` follow it. The worker records every finished company or
//! position as it lands, so an agent can review a scan's pages while the rest are still being fetched, and a client
//! that gives up waiting loses nothing. One run per kind at a time: starting another returns the running one.
//!
//! `scan_companies` and `fetch_details` remain for older skills: they start (or join) a run and wait for it a
//! little, then answer like `get_run`.

use std::collections::HashSet;
use std::panic::AssertUnwindSafe;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use model::runs::{self, Run};
use model::{profile, scans};
use serde::Serialize;
use serde_json::Value;
use types::domain::{Id, RunKind, RunStatus};
use types::filters::ScanFilters;
use types::mcp::{CancelRunInput, FetchDetailsInput, GetRunInput, ListRunsInput, ScanCompaniesInput};
use types::{Error, Result};

use crate::scan::{execute_details, execute_scan, plan_details, plan_scan};
use crate::{tool, Core, Tool};

/// How long `get_run` may hold its answer waiting for news.
const MAX_WAIT_SECS: u64 = 25;
/// How long `scan_companies` / `fetch_details` wait before answering with the run so far.
const COMPAT_WAIT_SECS: u64 = 20;
const POLL: Duration = Duration::from_millis(250);
const HEARTBEAT: Duration = Duration::from_secs(10);
const DEFAULT_RESULTS: usize = 200;
/// Parallel description downloads when the input doesn't say.
const DEFAULT_DETAIL_WORKERS: usize = 4;

#[derive(Debug, Clone, Serialize)]
pub struct StartRunOutput {
    pub run: Run,
    /// A run of this kind was already going: this is that run, not a new one with your parameters.
    pub already_running: bool,
    /// Pass as get_run's `after` for the first time: 0, so every result of the run comes back.
    pub next_after: Id,
    /// The active scan filters (scans only), to apply while reviewing pages.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filters: Option<ScanFilters>,
}

#[derive(Debug, Clone, Serialize)]
pub struct GetRunOutput {
    pub run: Run,
    /// Finished items with `seq` above `after`, oldest first: a scan's per-company results, a description
    /// fetch's per-position results. Each carries its `seq`.
    pub results: Vec<Value>,
    /// Pass as `after` next time to get only newer results.
    pub next_after: Id,
    /// Scans: the pages of this run still waiting for apply_scan, whatever `after` says.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snapshots_to_review: Option<Vec<Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filters: Option<ScanFilters>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ListRunsOutput {
    pub runs: Vec<Run>,
}

pub fn tools() -> Vec<Tool> {
    vec![
        tool(
            "start_scan",
            "Start fetching careers pages in the background and return at once with the `run` (id, status, \
             total). Every scannable company, or only `company_ids`; `include_unscrapable` also retries unscrapable \
             ones. ATS boards are parsed and saved automatically; other pages wait for review. Follow it with \
             get_run. If a scan is already running you get that one (`already_running: true`); wait for it to \
             finish before starting another.",
            start_scan,
        )
        .destructive(false),
        tool(
            "start_fetch_details",
            "Start downloading job descriptions in the background (open positions with a URL and no description; \
             `refetch_thin` also retries descriptions with no recognisable job text; optionally only \
             `position_ids` / `company_ids`; at most `limit`, default 50). Returns at once with the `run`; follow \
             it with get_run. A description is saved when it improves on the stored one.",
            start_fetch_details,
        )
        .destructive(false),
        tool(
            "get_run",
            "A background run (`run_id`): status (running, finished, cancelled, failed, interrupted), progress \
             (`total`, `done`, `failed`), the `results` finished since `after` (pass the previous `next_after`), and \
             for scans `snapshots_to_review` (its pages still waiting for apply_scan) and the active `filters`. \
             `wait_seconds` (at most 25) holds the answer until a new result arrives or the run ends.",
            get_run,
        )
        .read_only(),
        tool(
            "list_runs",
            "Background runs, newest first: optionally only `kind` (scan, details) and/or `status` (running, \
             finished, cancelled, failed, interrupted); `limit` default 20.",
            list_runs,
        )
        .read_only(),
        tool(
            "cancel_run",
            "Stop a running run (`run_id`) once the items in flight finish; everything done so far stays saved. \
             The run ends as cancelled; one that already ended is returned unchanged.",
            cancel_run,
        )
        .destructive(false),
    ]
}

// ------------------------------------------------------------------------------------------------ start

pub fn start_scan(core: &Core, input: ScanCompaniesInput) -> Result<StartRunOutput> {
    let plan = plan_scan(core, &input)?;
    let filters = plan.filters.clone();
    let params = serde_json::to_value(&input)?;
    let (run, already_running) = runs::start(&core.db, RunKind::Scan, &params, plan.companies.len())?;
    if !already_running {
        spawn(core, &run, move |core, id| {
            let (status, summary) = execute_scan(core, id, plan)?;
            Ok((status, serde_json::to_value(summary)?))
        })?;
    }
    Ok(StartRunOutput {
        run: runs::get(&core.db, run.id)?,
        already_running,
        next_after: 0,
        filters: Some(filters),
    })
}

pub fn start_fetch_details(core: &Core, input: FetchDetailsInput) -> Result<StartRunOutput> {
    let todo = plan_details(core, &input)?;
    let workers = input.workers.unwrap_or(DEFAULT_DETAIL_WORKERS);
    let params = serde_json::to_value(&input)?;
    let (run, already_running) = runs::start(&core.db, RunKind::Details, &params, todo.len())?;
    if !already_running {
        spawn(core, &run, move |core, id| execute_details(core, id, todo, workers))?;
    }
    Ok(StartRunOutput {
        run: runs::get(&core.db, run.id)?,
        already_running,
        next_after: 0,
        filters: None,
    })
}

/// Run `work` on its own thread with a copy of the core, keeping the run's heartbeat fresh, and end the run with
/// what it returns (an error or a panic ends it as failed).
fn spawn<F>(core: &Core, run: &Run, work: F) -> Result<()>
where
    F: FnOnce(&Core, Id) -> Result<(RunStatus, Value)> + Send + 'static,
{
    let worker_core = core.clone();
    let id = run.id;
    let spawned = std::thread::Builder::new()
        .name(format!("jobtracker-{}-{id}", run.kind))
        .spawn(move || {
            let core = worker_core;
            let stop = AtomicBool::new(false);
            let outcome = std::thread::scope(|s| {
                s.spawn(|| heartbeat(&core, id, &stop));
                let outcome = std::panic::catch_unwind(AssertUnwindSafe(|| work(&core, id)));
                stop.store(true, Ordering::SeqCst);
                outcome
            });
            let (status, error, summary) = match outcome {
                Ok(Ok((status, summary))) => (status, String::new(), summary),
                Ok(Err(e)) => (RunStatus::Failed, e.to_string(), Value::Object(Default::default())),
                Err(_) => (
                    RunStatus::Failed,
                    "the run crashed".to_string(),
                    Value::Object(Default::default()),
                ),
            };
            // Nothing is left to tell if even this fails: the stale heartbeat marks the run interrupted.
            let _ = runs::finish(&core.db, id, status, &error, &summary);
        });
    if let Err(e) = spawned {
        let msg = format!("could not start the run: {e}");
        runs::finish(
            &core.db,
            id,
            RunStatus::Failed,
            &msg,
            &Value::Object(Default::default()),
        )?;
        return Err(Error::Other(msg));
    }
    Ok(())
}

fn heartbeat(core: &Core, id: Id, stop: &AtomicBool) {
    let mut last = Instant::now();
    while !stop.load(Ordering::SeqCst) {
        std::thread::sleep(POLL);
        if last.elapsed() >= HEARTBEAT {
            let _ = runs::heartbeat(&core.db, id);
            last = Instant::now();
        }
    }
}

// ------------------------------------------------------------------------------------------------- read

fn get_run(core: &Core, input: GetRunInput) -> Result<GetRunOutput> {
    let wait = Duration::from_secs(input.wait_seconds.unwrap_or(0).min(MAX_WAIT_SECS));
    let after = input.after.unwrap_or(0);
    let limit = input.limit.unwrap_or(DEFAULT_RESULTS).max(1);
    let deadline = Instant::now() + wait;
    loop {
        let run = runs::get(&core.db, input.run_id)?;
        let results = runs::results(&core.db, run.id, after, limit)?;
        if !results.is_empty() || run.status != RunStatus::Running || Instant::now() >= deadline {
            return describe(core, run, results, after);
        }
        std::thread::sleep(POLL);
    }
}

fn describe(core: &Core, run: Run, results: Vec<runs::RunResult>, after: Id) -> Result<GetRunOutput> {
    let next_after = results.last().map_or(after, |r| r.seq);
    let results = results.into_iter().map(|r| with_seq(r.data, r.seq)).collect();
    let (snapshots_to_review, filters) = if run.kind == RunKind::Scan {
        let pending: HashSet<Id> = scans::pending_review_ids(&core.db, run.id)?.into_iter().collect();
        let review = if pending.is_empty() {
            Vec::new()
        } else {
            runs::results(&core.db, run.id, 0, usize::MAX)?
                .into_iter()
                .filter(|r| {
                    r.data
                        .get("snapshot_id")
                        .and_then(Value::as_i64)
                        .is_some_and(|id| pending.contains(&id))
                })
                .map(|r| with_seq(r.data, r.seq))
                .collect()
        };
        (Some(review), Some(profile::scan_filters(&core.db)?))
    } else {
        (None, None)
    };
    Ok(GetRunOutput {
        run,
        results,
        next_after,
        snapshots_to_review,
        filters,
    })
}

fn with_seq(mut data: Value, seq: Id) -> Value {
    if let Value::Object(map) = &mut data {
        map.insert("seq".into(), Value::from(seq));
    }
    data
}

fn list_runs(core: &Core, input: ListRunsInput) -> Result<ListRunsOutput> {
    let kind = input.kind.as_deref().map(str::parse::<RunKind>).transpose()?;
    let status = input.status.as_deref().map(str::parse::<RunStatus>).transpose()?;
    Ok(ListRunsOutput {
        runs: runs::list(&core.db, kind, status, input.limit.unwrap_or(20))?,
    })
}

fn cancel_run(core: &Core, input: CancelRunInput) -> Result<Run> {
    runs::request_cancel(&core.db, input.run_id)
}

// -------------------------------------------------------------------------------------------- old tools

/// Wait for a run to end, at most `secs` (`None`: however long it takes), then answer with everything it has.
fn wait_for(core: &Core, run_id: Id, secs: Option<u64>) -> Result<GetRunOutput> {
    let deadline = secs.map(|s| Instant::now() + Duration::from_secs(s));
    loop {
        let run = runs::get(&core.db, run_id)?;
        if run.status != RunStatus::Running || deadline.is_some_and(|d| Instant::now() >= d) {
            let results = runs::results(&core.db, run.id, 0, usize::MAX)?;
            return describe(core, run, results, 0);
        }
        std::thread::sleep(POLL);
    }
}

pub(crate) fn scan_companies(core: &Core, input: ScanCompaniesInput) -> Result<GetRunOutput> {
    let started = start_scan(core, input)?;
    wait_for(core, started.run.id, Some(COMPAT_WAIT_SECS))
}

pub(crate) fn fetch_details(core: &Core, input: FetchDetailsInput) -> Result<GetRunOutput> {
    let started = start_fetch_details(core, input)?;
    wait_for(core, started.run.id, Some(COMPAT_WAIT_SECS))
}

/// Wait for a run to end, however long it takes (the CLI, which has no client timeout).
pub fn wait_until_done(core: &Core, run_id: Id) -> Result<GetRunOutput> {
    wait_for(core, run_id, None)
}
