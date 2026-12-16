//! Scan tools (package 10): scan_companies, get_snapshot_text, apply_scan, create_company, update_company,
//! list_captures, get_capture_text, apply_capture, skip_capture, fetch_details, status.
//! Ports `fetch_listings.py`, `apply_scan.py`, `captures.py`, `fetch_details.py`, `status.py` over
//! `model` + `scrape` + `adapters`. Snapshot files go under `<data_dir>/snapshots/<yyyymmdd>/`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Condvar, Mutex};

use model::captures::{self, CapturePatch};
use model::companies::{self, CompanyPatch, NewCompany};
use model::scans::{self, NewSnapshot, SnapshotPatch};
use model::{positions, profile, services};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use types::domain::{CaptureStatus, Company, Id, Position, ScanSummary, ScrapeStatus, SnapshotStatus, Source};
use types::mcp::{
    ApplyCaptureInput, ApplyCaptureOutput, ApplyScanInput, ApplyScanOutput, CaptureSummary, CreateCompanyInput,
    CreateCompanyOutput, FetchDetailResult, FetchDetailsInput, GetCaptureTextInput, GetSnapshotTextInput,
    ScanCompaniesInput, ScanCompaniesOutput, ScanCompanyResult, ScanResultStatus, SkipCaptureInput, StatusOutput,
    TextChunk, UpdateCompanyInput, UpdateCompanyOutput,
};
use types::scrape::{FetchContext, FetchResult};
use types::{Error, Result};

use crate::ops::{self, Actor};
use crate::{tool, Core, Tool};

/// Companies fetched in parallel by `scan_companies`.
const SCAN_WORKERS: usize = 6;
/// Concurrent detail downloads per host in `fetch_details`.
const PER_HOST: usize = 2;
/// Default page size of `get_snapshot_text` / `get_capture_text`.
const DEFAULT_TEXT_LINES: usize = 2000;
/// `has_job_text` default from `text.py`.
const JOB_TEXT_MARKERS: usize = 2;

/// Input of tools that take no arguments (`list_captures`, `status`).
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
pub struct NoInput {}

/// `skip_capture` result: the capture id and its new status (`skipped`).
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct SkipCaptureOutput {
    pub id: Id,
    pub status: String,
}

pub fn tools() -> Vec<Tool> {
    vec![
        tool(
            "scan_companies",
            "Fetch the careers page of every scannable company (or only `company_ids`; `include_unscrapable` also \
             retries unscrapable ones). ATS boards are parsed and upserted automatically; other pages come back in \
             `snapshots_to_review` with a `snapshot_id` to read with get_snapshot_text and record with apply_scan.",
            scan_companies,
        ),
        tool(
            "get_snapshot_text",
            "Read the text rendering of a scan snapshot (`snapshot_id`), links written as [anchor](url). Returns up \
             to `limit` lines (default 2000) from line `offset`; `truncated` says whether more follow.",
            get_snapshot_text,
        )
        .read_only(),
        tool(
            "apply_scan",
            "Record what a needs_review snapshot contains: give exactly one of `jobs` ([{title, url, location, \
             description?}], with `complete: true` when it is the full list), `empty: true` (legible page, no \
             matching roles) or `illegible: \"reason\"` (marks the company unscrapable).",
            apply_scan,
        ),
        tool(
            "create_company",
            "Add a company to follow: `name` (required), `careers_url` (the page listing its open positions, what \
             scan_companies fetches), `website`, `notes`. A company with the same name (case-insensitive) is not \
             duplicated: it comes back unchanged with `created: false`; change it with update_company. Returns \
             {created, company}.",
            create_company,
        ),
        tool(
            "update_company",
            "Change a company's fields by `company_id`: `careers_url` (resets scrape_status to untested), `name`, \
             `website`, `scrape_status` (untested/ok/unscrapable/paused), `scrape_note`, `notes`, and `checked_today: true` \
             when the user checked its site by hand. Returns the company and its `change_id`.",
            update_company,
        ),
        tool(
            "list_captures",
            "List pending pages captured by the browser extension (id, url, title, created_at). Read each with \
             get_capture_text, then apply_capture or skip_capture.",
            list_captures,
        )
        .read_only(),
        tool(
            "get_capture_text",
            "Read the text of a browser-extension capture (`capture_id`), with optional line `offset` and `limit` \
             (default 2000 lines); `truncated` says whether more follow.",
            get_capture_text,
        )
        .read_only(),
        tool(
            "apply_capture",
            "Record the positions found in a capture: `capture_id`, `company` name (created if missing, matched \
             case-insensitively), optional `careers_url`, `jobs` [{title, url, location, description?}], `note`. \
             Captured jobs are never filtered.",
            apply_capture,
        ),
        tool(
            "skip_capture",
            "Mark a capture (`capture_id`) as skipped, with an optional `note` saying why. Returns {id, status}.",
            skip_capture,
        ),
        tool(
            "fetch_details",
            "Download the detail page of open positions that have a URL but no description (`refetch_thin` also \
             retries descriptions with no recognisable job text), optionally only `position_ids` / `company_ids`, \
             at most `limit` (default 50). Saves the text when it improves on the stored description.",
            fetch_details,
        ),
        tool(
            "status",
            "Counts of what needs doing: companies untested/unscrapable, open/new/unscored positions, pending \
             captures, snapshots needing review, the Apply queue, whether the profile needs extraction, last scan.",
            status,
        )
        .read_only(),
    ]
}

// --------------------------------------------------------------------------------------- scan_companies

fn scan_companies(core: &Core, input: ScanCompaniesInput) -> Result<ScanCompaniesOutput> {
    let db = &core.db;
    let filters = profile::scan_filters(db)?;
    let companies = companies::list_scannable(db, &input.company_ids, input.include_unscrapable)?;
    let run = scans::create_run(db)?;
    // Python supersedes each company's unreviewed snapshots right before fetching it; doing it for all of
    // them before the parallel fetch is equivalent.
    for c in &companies {
        scans::supersede_needs_review(db, c.id)?;
    }
    let ctx = FetchContext {
        filters: filters.clone(),
    };

    let mut slots: Vec<Option<ScanCompanyResult>> = vec![None; companies.len()];
    let mut processing_error: Option<Error> = None;
    let next = AtomicUsize::new(0);
    let (tx, rx) = mpsc::channel::<(usize, Result<FetchResult>)>();
    std::thread::scope(|s| {
        for _ in 0..SCAN_WORKERS.min(companies.len()) {
            let tx = tx.clone();
            let (next, companies, ctx) = (&next, &companies, &ctx);
            s.spawn(move || loop {
                let i = next.fetch_add(1, Ordering::SeqCst);
                let Some(c) = companies.get(i) else { break };
                let res = scrape::fetch_company_listing(core.http.as_ref(), &c.careers_url, ctx, &adapters::resolve);
                if tx.send((i, res)).is_err() {
                    break;
                }
            });
        }
        drop(tx);
        // DB writes stay on the calling thread, in completion order.
        for (i, res) in rx {
            if processing_error.is_some() {
                continue;
            }
            match record_listing(core, run.id, &companies[i], res) {
                Ok(entry) => slots[i] = Some(entry),
                Err(e) => processing_error = Some(e),
            }
        }
    });
    if let Some(e) = processing_error {
        return Err(e);
    }

    let results: Vec<ScanCompanyResult> = slots.into_iter().flatten().collect();
    let review: Vec<ScanCompanyResult> = results
        .iter()
        .filter(|r| r.status == ScanResultStatus::NeedsReview)
        .cloned()
        .collect();
    let count = |s: ScanResultStatus| results.iter().filter(|r| r.status == s).count() as u32;
    let summary = ScanSummary {
        companies: results.len() as u32,
        auto: count(ScanResultStatus::Auto),
        needs_review: review.len() as u32,
        errors: count(ScanResultStatus::Error),
        new_positions_auto: results.iter().filter_map(|r| r.counts).map(|c| c.new).sum(),
    };
    scans::finish_run(db, run.id, &summary)?;
    Ok(ScanCompaniesOutput {
        run_id: run.id,
        summary,
        filters,
        results,
        snapshots_to_review: review,
    })
}

/// One company's fetch outcome â†’ DB rows and the result entry (the body of the loop in fetch_listings.py).
fn record_listing(core: &Core, run_id: Id, c: &Company, res: Result<FetchResult>) -> Result<ScanCompanyResult> {
    let db = &core.db;
    let mut entry = ScanCompanyResult {
        company_id: c.id,
        company: c.name.clone(),
        url: c.careers_url.clone(),
        status: ScanResultStatus::Error,
        adapter: None,
        error: None,
        snapshot_id: None,
        text_chars: None,
        notes: Vec::new(),
        counts: None,
    };
    let res = match res {
        Ok(r) => r,
        Err(e) => {
            let msg = e.to_string();
            let mut snap = NewSnapshot::new(run_id, c.id, SnapshotStatus::Error);
            snap.error = msg.clone();
            let snap = scans::create_snapshot(db, &snap)?;
            companies::mark_scanned(db, c.id, None)?;
            entry.error = Some(msg);
            entry.snapshot_id = Some(snap.id);
            return Ok(entry);
        }
    };
    entry.adapter = Some(res.adapter.clone());
    entry.notes = res.notes.clone();
    if let Some(jobs) = &res.jobs {
        let counts = services::upsert_jobs(db, c.id, jobs, Source::Scan, res.complete, true)?;
        let mut snap = NewSnapshot::new(run_id, c.id, SnapshotStatus::Auto);
        snap.adapter = res.adapter.clone();
        snap.jobs_found = counts.found as i32;
        snap.jobs_kept = counts.kept as i32;
        snap.jobs_new = counts.new as i32;
        scans::create_snapshot(db, &snap)?;
        companies::mark_company_ok(db, c.id, &res.adapter)?;
        entry.status = ScanResultStatus::Auto;
        entry.counts = Some(counts);
    } else {
        let (hp, tp) = write_snapshot_files(&core.data_dir, &c.name, &res.html, &res.text)?;
        let mut snap = NewSnapshot::new(run_id, c.id, SnapshotStatus::NeedsReview);
        snap.adapter = res.adapter.clone();
        snap.html_path = hp;
        snap.text_path = tp;
        let snap = scans::create_snapshot(db, &snap)?;
        companies::mark_scanned(db, c.id, Some(&res.adapter))?;
        entry.status = ScanResultStatus::NeedsReview;
        entry.snapshot_id = Some(snap.id);
        entry.text_chars = Some(res.text.chars().count());
    }
    Ok(entry)
}

/// `services.write_snapshot_files`: `<data_dir>/snapshots/<yyyymmdd>/<slug>-<yyyymmdd-HHMMSS>.{html,txt}`
/// (local time, like Python's `datetime.now()`). Returns the absolute (html, text) paths.
fn write_snapshot_files(data_dir: &Path, prefix: &str, html: &str, text: &str) -> Result<(String, String)> {
    let ts = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let dir = absolute(&data_dir.join("snapshots").join(&ts[..8]));
    std::fs::create_dir_all(&dir)?;
    let safe = slug(prefix);
    let hp = dir.join(format!("{safe}-{ts}.html"));
    let tp = dir.join(format!("{safe}-{ts}.txt"));
    std::fs::write(&hp, html)?;
    std::fs::write(&tp, text)?;
    Ok((hp.to_string_lossy().into_owned(), tp.to_string_lossy().into_owned()))
}

fn absolute(p: &Path) -> PathBuf {
    if p.is_absolute() {
        return p.to_path_buf();
    }
    std::env::current_dir()
        .map(|d| d.join(p))
        .unwrap_or_else(|_| p.to_path_buf())
}

/// `re.sub(r"[^a-z0-9]+", "-", prefix.lower()).strip("-")[:60]`.
fn slug(prefix: &str) -> String {
    let mut out = String::new();
    let mut gap = false;
    for ch in prefix.to_lowercase().chars() {
        if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
            if gap && !out.is_empty() {
                out.push('-');
            }
            gap = false;
            out.push(ch);
        } else {
            gap = true;
        }
    }
    out.chars().take(60).collect()
}

// ------------------------------------------------------------------------------------------ text chunks

struct ChunkSource<'a> {
    what: &'static str,
    id: Id,
    path: &'a str,
    company: String,
    url: String,
}

fn read_chunk(src: ChunkSource, offset: Option<usize>, limit: Option<usize>) -> Result<TextChunk> {
    let ChunkSource {
        what,
        id,
        path,
        company,
        url,
    } = src;
    if path.is_empty() {
        return Err(Error::NotFound(format!("{what} {id} has no text file")));
    }
    let raw = std::fs::read_to_string(path).map_err(|e| Error::NotFound(format!("{what} {id} text {path}: {e}")))?;
    let lines: Vec<&str> = raw.lines().collect();
    let total = lines.len();
    let offset = offset.unwrap_or(0);
    let limit = limit.unwrap_or(DEFAULT_TEXT_LINES);
    let start = offset.min(total);
    let end = start.saturating_add(limit).min(total);
    Ok(TextChunk {
        id,
        company,
        url,
        text: lines[start..end].join("\n"),
        total_lines: total,
        offset,
        truncated: end < total,
    })
}

fn get_snapshot_text(core: &Core, input: GetSnapshotTextInput) -> Result<TextChunk> {
    let s = scans::get_snapshot(&core.db, input.snapshot_id)?;
    read_chunk(
        ChunkSource {
            what: "snapshot",
            id: s.snapshot.id,
            path: &s.snapshot.text_path,
            company: s.company_name,
            url: s.company_url,
        },
        input.offset,
        input.limit,
    )
}

fn get_capture_text(core: &Core, input: GetCaptureTextInput) -> Result<TextChunk> {
    let c = captures::get(&core.db, input.capture_id)?;
    read_chunk(
        ChunkSource {
            what: "capture",
            id: c.capture.id,
            path: &c.capture.text_path,
            company: c.company_name.unwrap_or_default(),
            url: c.capture.url.clone(),
        },
        input.offset,
        input.limit,
    )
}

// ------------------------------------------------------------------------------------------- apply_scan

fn apply_scan(core: &Core, input: ApplyScanInput) -> Result<ApplyScanOutput> {
    let db = &core.db;
    let illegible = input.illegible.filter(|s| !s.is_empty());
    let given = usize::from(input.jobs.is_some()) + usize::from(input.empty) + usize::from(illegible.is_some());
    if given != 1 {
        return Err(Error::Invalid(
            "apply_scan: exactly one of jobs, empty, illegible is required".into(),
        ));
    }
    let snap = scans::get_snapshot(db, input.snapshot_id)?;
    let company_id = snap.snapshot.company_id;
    if let Some(reason) = illegible {
        scans::update_snapshot(
            db,
            snap.snapshot.id,
            &SnapshotPatch {
                status: Some(SnapshotStatus::Illegible),
                error: Some(reason.clone()),
                ..Default::default()
            },
        )?;
        let c = companies::mark_company_unscrapable(db, company_id, &reason)?;
        return Ok(ApplyScanOutput {
            company: c.name,
            scrape_status: Some(c.scrape_status.as_str().to_string()),
            note: Some(reason),
            counts: None,
        });
    }
    let jobs = input.jobs.unwrap_or_default();
    let counts = services::upsert_jobs(db, company_id, &jobs, Source::Scan, input.complete, true)?;
    scans::update_snapshot(
        db,
        snap.snapshot.id,
        &SnapshotPatch {
            status: Some(SnapshotStatus::Legible),
            jobs_found: Some(counts.found as i32),
            jobs_kept: Some(counts.kept as i32),
            jobs_new: Some(counts.new as i32),
            ..Default::default()
        },
    )?;
    let adapter = if snap.snapshot.adapter.is_empty() {
        "html"
    } else {
        snap.snapshot.adapter.as_str()
    };
    let c = companies::mark_company_ok(db, company_id, adapter)?;
    Ok(ApplyScanOutput {
        company: c.name,
        scrape_status: None,
        note: None,
        counts: Some(counts),
    })
}

// --------------------------------------------------------------------------------------- create_company

fn create_company(core: &Core, input: CreateCompanyInput) -> Result<CreateCompanyOutput> {
    if input.name.trim().is_empty() {
        return Err(Error::Invalid("create_company: name is required".into()));
    }
    let new = NewCompany {
        name: input.name,
        careers_url: input.careers_url,
        website: input.website,
        notes: input.notes,
    };
    let ((company, created), change_id) = ops::create_company(core, Actor::Agent, new)?;
    Ok(CreateCompanyOutput {
        created,
        company,
        change_id,
    })
}

// --------------------------------------------------------------------------------------- update_company

/// Returns the updated company row (`types::domain::Company`) and the change id.
fn update_company(core: &Core, input: UpdateCompanyInput) -> Result<UpdateCompanyOutput> {
    let scrape_status = input
        .scrape_status
        .as_deref()
        .map(|s| {
            ScrapeStatus::parse(s).ok_or_else(|| {
                Error::Invalid(format!(
                    "scrape_status must be one of untested, ok, unscrapable, paused (got {s:?})"
                ))
            })
        })
        .transpose()?;
    let patch = CompanyPatch {
        name: input.name,
        careers_url: input.careers_url,
        website: input.website,
        scrape_status,
        scrape_note: input.scrape_note,
        notes: input.notes,
    };
    let (company, change_id) = ops::update_company(core, Actor::Agent, input.company_id, patch, input.checked_today)?;
    Ok(UpdateCompanyOutput { company, change_id })
}

// ---------------------------------------------------------------------------------------------- captures

fn list_captures(core: &Core, _: NoInput) -> Result<Vec<CaptureSummary>> {
    Ok(captures::list(&core.db, Some(CaptureStatus::Pending))?
        .into_iter()
        .map(|c| CaptureSummary {
            id: c.capture.id,
            url: c.capture.url,
            title: c.capture.title,
            created_at: c.capture.created_at,
        })
        .collect())
}

fn apply_capture(core: &Core, input: ApplyCaptureInput) -> Result<ApplyCaptureOutput> {
    let db = &core.db;
    let cap = captures::get(db, input.capture_id)?;
    if input.company.trim().is_empty() {
        return Err(Error::Invalid("apply_capture: company is required".into()));
    }
    let (company, created) = companies::get_or_create_by_name(db, &input.company, &input.careers_url)?;
    // Captures are user-chosen pages: never filter them out.
    let counts = services::upsert_jobs(db, company.id, &input.jobs, Source::Extension, false, false)?;
    captures::update(
        db,
        cap.capture.id,
        &CapturePatch {
            status: Some(CaptureStatus::Processed),
            company_id: Some(Some(company.id)),
            note: Some(input.note),
        },
    )?;
    Ok(ApplyCaptureOutput {
        company: company.name,
        company_created: created,
        counts,
    })
}

fn skip_capture(core: &Core, input: SkipCaptureInput) -> Result<SkipCaptureOutput> {
    let c = captures::update(
        &core.db,
        input.capture_id,
        &CapturePatch {
            status: Some(CaptureStatus::Skipped),
            company_id: None,
            note: Some(input.note),
        },
    )?;
    Ok(SkipCaptureOutput {
        id: c.capture.id,
        status: c.capture.status.as_str().to_string(),
    })
}

// ----------------------------------------------------------------------------------------- fetch_details

/// `urlparse(url).netloc`.
fn netloc(url: &str) -> &str {
    let rest = url.split_once("://").map_or("", |(_, r)| r);
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    &rest[..end]
}

/// At most `PER_HOST` concurrent holders per host.
#[derive(Default)]
struct HostLimiter {
    busy: Mutex<HashMap<String, usize>>,
    freed: Condvar,
}

impl HostLimiter {
    fn run<T>(&self, host: &str, f: impl FnOnce() -> T) -> T {
        {
            let mut busy = self.busy.lock().unwrap_or_else(|e| e.into_inner());
            while busy.get(host).copied().unwrap_or(0) >= PER_HOST {
                busy = self.freed.wait(busy).unwrap_or_else(|e| e.into_inner());
            }
            *busy.entry(host.to_string()).or_insert(0) += 1;
        }
        let out = f();
        let mut busy = self.busy.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(n) = busy.get_mut(host) {
            *n = n.saturating_sub(1);
        }
        self.freed.notify_all();
        out
    }
}

fn fetch_details(core: &Core, input: FetchDetailsInput) -> Result<Vec<FetchDetailResult>> {
    let db = &core.db;
    let limit = input.limit.unwrap_or(50);
    let workers = input.workers.unwrap_or(4).max(1);
    let candidates = positions::detail_candidates(db, &input.position_ids, &input.company_ids, !input.refetch_thin)?;
    let todo: Vec<Position> = candidates
        .into_iter()
        .filter(|p| {
            !input.refetch_thin || p.description.is_empty() || {
                let head: String = p.description.chars().take(3000).collect();
                !scrape::has_job_text(&head, JOB_TEXT_MARKERS)
            }
        })
        .take(limit)
        .collect();

    let limiter = HostLimiter::default();
    let next = AtomicUsize::new(0);
    let (tx, rx) = mpsc::channel::<(usize, Result<String>)>();
    let mut out = Vec::new();
    let mut save_error: Option<Error> = None;
    std::thread::scope(|s| {
        for _ in 0..workers.min(todo.len()) {
            let tx = tx.clone();
            let (next, todo, limiter) = (&next, &todo, &limiter);
            s.spawn(move || loop {
                let i = next.fetch_add(1, Ordering::SeqCst);
                let Some(p) = todo.get(i) else { break };
                let res = limiter.run(netloc(&p.url), || scrape::fetch_page_text(core.http.as_ref(), &p.url));
                if tx.send((i, res)).is_err() {
                    break;
                }
            });
        }
        drop(tx);
        // Results in completion order (Python's as_completed); DB writes on this thread.
        for (i, res) in rx {
            let pos = &todo[i];
            let text = match res {
                Ok(t) => t,
                Err(e) => {
                    out.push(FetchDetailResult::Failed {
                        error: e.to_string().chars().take(200).collect(),
                    });
                    continue;
                }
            };
            let job_text = scrape::has_job_text(&text, JOB_TEXT_MARKERS);
            let chars = text.chars().count();
            let improved = job_text || chars > pos.description.chars().count();
            if improved && save_error.is_none() {
                if let Err(e) = positions::set_description(db, pos.id, &text) {
                    save_error = Some(e);
                }
            }
            out.push(FetchDetailResult::Done {
                id: pos.id,
                title: pos.title.clone(),
                chars,
                job_text,
                saved: improved,
            });
        }
    });
    if let Some(e) = save_error {
        return Err(e);
    }
    Ok(out)
}

// ------------------------------------------------------------------------------------------------ status

fn status(core: &Core, _: NoInput) -> Result<StatusOutput> {
    services::stats(&core.db)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slug_matches_python() {
        assert_eq!(slug("Black Forest Labs!"), "black-forest-labs");
        assert_eq!(slug("--Ãœnox S.p.A."), "nox-s-p-a");
        assert_eq!(slug(&"a b".repeat(40)).chars().count(), 60);
    }

    #[test]
    fn netloc_like_urlparse() {
        assert_eq!(netloc("https://jobs.example.com:8443/x?y#z"), "jobs.example.com:8443");
        assert_eq!(netloc("https://a.com"), "a.com");
        assert_eq!(netloc("nope"), "");
    }

    #[test]
    fn tool_names_and_order() {
        let names: Vec<_> = tools().iter().map(|t| t.name).collect();
        assert_eq!(names, crate::TOOL_NAMES[..11].to_vec());
    }
}
