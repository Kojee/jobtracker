---
name: scan
description: "Daily job scan. Fetches every scannable company's careers page, reads the pages that are not standard job boards to extract new positions (or marks the company unscrapable), processes browser-extension captures, and fetches missing job descriptions. Use when the user says /scan, \"scan for new jobs\", \"check the careers pages\", \"process captures\"."
---

<!-- Generated from core/crates/mcp/prompts/scan.md by `JOBTRACKER_BLESS=1 cargo test -p jobtracker-mcp antigravity`: edit that file, not this one. -->

# /scan — find new positions

Every step is a tool call on the `jobtracker` MCP server (the Job Tracker app must be running). Every tool returns
JSON. Work autonomously; only stop for questions you truly cannot answer.

## 1. Fetch

Call `start_scan` with `{}`. It returns at once with a `run` (`id`, `status: running`, `total` companies) and the
active `filters`; the pages are fetched in the background.
Options: `company_ids: [<id>, ...]` to scan specific companies, `include_unscrapable: true` to retry blocked ones.
If `already_running` is true, a scan was already going (perhaps from an earlier attempt): follow that run, and
start your own once it has ended if it didn't cover the companies you wanted. Never start a scan just because a
call seemed slow: check `list_runs` with `{"status": "running"}` first.

To follow a company the tracker does not have yet (the user names one, or the run's `total` is 0 because no companies
are tracked), add it with `create_company` `{"name": "...", "careers_url": "<page listing its open positions>"}`
(`website` and `notes` optional). A name already in the tracker comes back with `created: false` and is left as it
was. Then scan the new ones with `start_scan` `{"company_ids": [<id>, ...]}`.

Follow the run with `get_run` `{"run_id": <id>, "wait_seconds": 20, "after": <next_after>}` (the first time,
`next_after` is the one `start_scan` returned). Each answer brings the `results` finished since the last one (pass its `next_after` the next time), the
run's progress (`done` of `total`), `snapshots_to_review` (this run's pages still waiting for you) and `filters`
(title keywords, excluded title keywords, allowed locations, excluded locations). Review pages as they arrive
(step 2) between calls: you don't need to wait for the whole scan. The run is over when `run.status` is no longer
`running`: `finished`, `cancelled`, `failed` (see `run.error`) or `interrupted` (the app stopped; start a new
scan for the companies not in its results).

Companies on a known ATS (Ashby, Lever, Greenhouse, Workable, SmartRecruiters, Workday, Deel, Gem, ...) are parsed
and saved automatically (`status: auto`). Companies with `status: error` could not be fetched at all. The rest are
`needs_review` and have a `snapshot_id` (and `text_chars`, the length of the page text): a readable text rendering
of the page where links are written as `[anchor text](absolute url)`.

## 2. Review each page in `snapshots_to_review`

Read the page with `get_snapshot_text` `{"snapshot_id": <id>}`. For long pages (`truncated: true`; `total_lines`
tells you the size) read on in chunks with `offset` and `limit` (0-based line numbers), e.g. 2000 lines at a time.
Decide:

**Legible listing** – the page shows job titles with links (or clearly structured job entries). Build the jobs list:
```json
[{"title": "Senior Software Engineer", "url": "https://...", "location": "Berlin, Germany", "description": ""}]
```
Rules:
- Only include real job postings (not nav links, blog posts, "general application" entries are fine to include).
- Apply the active filters yourself to save work: skip titles that contain none of the keywords or contain an excluded keyword, and skip
  locations that contain none of the configured locations or contain an excluded one. Unknown location: include it. (The tool re-applies
  the filters anyway, so being generous is safe.)
- `url` must be absolute. If a listing has no per-job link, use the listing URL and put the distinguishing info in the title.
- Leave `description` empty unless the snapshot already contains the full description (single-posting pages).
- Set `complete: true` only when the snapshot shows the company's full list of openings (no pagination, no "load more",
  no search form hiding results). With `complete: true`, positions no longer listed are marked closed.

Call `apply_scan` with `{"snapshot_id": <id>, "jobs": [...], "complete": false}`.

**Legible, but no (matching) jobs** – e.g. the page says there are no openings:
`apply_scan` with `{"snapshot_id": <id>, "empty": true}`.

**Illegible** – cookie wall, login wall, bot-protection page, empty SPA shell with no job data,
a search form that needs user input to show results, or the page is clearly not a listing. Mark it; this blocks
future scans and puts the company on the "check manually" list in the app:
`apply_scan` with `{"snapshot_id": <id>, "illegible": "Listing is rendered from a search API that requires interaction"}`.
(Pages that only render in a real browser can still be added by the user with the Chrome extension's "Capture this
page" button; mention such companies in the report.)

Before marking illegible, check whether the text contains a link to the *real* listing page (e.g. a "View all
jobs" link to an ATS board or a `/jobs/search` page). If so, update the company's careers URL instead and
rescan just that company (`company_id` is in the snapshot's entry):
1. `update_company` with `{"company_id": <id>, "careers_url": "<better url>"}`
2. `start_scan` with `{"company_ids": [<id>]}` once the current scan has ended (one scan runs at a time), then
   follow it with `get_run`

(The app recognises the classic ATS URL shapes (Ashby, Lever, Greenhouse, Workable, SmartRecruiters, Workday, Oracle
HCM, Deel, Gem). Besides those it knows Amazon's search API and Eightfold sites such as Netflix. It also has site
adapters for Intervieweb/InRecruiting boards (`*.intervieweb.it/.../career`),
Allibo widgets (use the `joblink.allibo.com/.../connector.aspx` URL embedded in the careers page), SuccessFactors
"Unify" sites, Reply, Generali and Bending Spoons. Phenom-based sites, such as Cisco's,
often link every job to a Workday board: use that board URL.)

If a listing is legible but paginated, check whether the page number is a URL parameter. If it is, set the careers URL
with a `{page}` placeholder (or `{offset:25}` for sites that page by row offset, e.g. SAP's `startrow`), for example `https://jobs.example.com/jobs?category=Engineering&page={page}`. Scans then
fetch every page into one snapshot, and you can pass `complete: true` when the snapshot notes say pagination ended.

For `status: error` companies: if the error looks transient (timeout, 5xx) leave the company as is and mention it.
If it looks permanent (DNS failure, 404, 403) mark the snapshot illegible with the reason.

## 3. Browser captures

Call `list_captures` (no arguments). For each pending capture read its text with `get_capture_text`
`{"capture_id": <id>}` (same `offset`/`limit` chunking as snapshots). A capture is either a single posting or a listing page.
- Single posting: jobs list with one entry whose `description` is the full job text (cleaned, keep sections like
  responsibilities / requirements / salary, drop navigation and legal boilerplate), `location` and the posting `url`.
- Listing: same as step 2 (titles + urls, empty descriptions).
Determine the company name from the page (and the careers URL if obvious), then call `apply_capture` with
`{"capture_id": <id>, "company": "Acme", "careers_url": "https://acme.com/jobs", "jobs": [...]}`.
Captures are never filtered: the user chose that page deliberately. For junk call `skip_capture` with
`{"capture_id": <id>, "note": "..."}`.

## 4. Descriptions

Positions discovered from HTML listings have no description yet. Fetch them (detail pages are downloaded and
converted to text; this is scripted, you do not need to read them): `start_fetch_details` with
`{"workers": 6, "limit": 300}`, and follow the run with `get_run` (`wait_seconds: 20`) until it ends. You can start
it as soon as the scan has ended, and review remaining pages while it runs.
Then refetch descriptions that came back as navigation/boilerplate (no job text): `start_fetch_details` with
`{"refetch_thin": true, "workers": 6, "limit": 300}`, followed the same way. Positions whose description changes
after scoring should be re-scored by `/match` for those position ids.

## 5. Report

Call `status` and finish with a short summary: new positions per company (name the
interesting ones), companies newly marked unscrapable and why, errors, and remind the user to run `/match` if there
are unscored positions. Keep it under 20 lines.
