---
name: profile
description: "Build or refresh the structured candidate profile from the uploaded CV in the job tracker (skills, experience, seniority, domains, constraints). Use when the user says /profile, uploads a new CV, or when /match reports an empty profile."
---

<!-- Generated from core/crates/mcp/prompts/profile.md by `JOBTRACKER_BLESS=1 cargo test -p jobtracker-mcp antigravity`: edit that file, not this one. -->

# /profile — extract a structured profile from the CV

Every step is a tool call on the `jobtracker` MCP server (the Job Tracker app must be running).

## 1. Export

Call `export_profile` (no arguments).
It returns `cv_text` (raw text of the uploaded CV: LaTeX source, PDF text or
plain text), `current_profile`, `preferences`, `projects` and the scan filters. If `has_cv` is false, ask the user to upload
a CV on the Profile screen of the Job Tracker app, then call `export_profile` again.

## 2. Extract

Read the CV text (LaTeX: ignore formatting macros, read the content). Produce a JSON object. Be faithful to the
CV; do not invent skills or years. Suggested shape (keep keys that apply, add others if the CV warrants):

```json
{
  "name": "...",
  "headline": "one-line summary of who this candidate is",
  "location": "current city/country",
  "years_experience": 8,
  "seniority": "senior",
  "roles_held": ["Senior Software Engineer", "..."],
  "languages_programming": {"expert": ["Python"], "proficient": ["TypeScript"], "familiar": ["Go"]},
  "frameworks_tools": ["Django", "FastAPI", "Vue", "PostgreSQL", "Kubernetes", "AWS"],
  "domains": ["fintech", "AI evaluations", "..."],
  "strengths": ["3-6 bullets of what the CV evidences best"],
  "experience": [{"company": "...", "title": "...", "period": "2021-2024", "highlights": ["..."]}],
  "education": [{"degree": "...", "institution": "...", "year": 2015}],
  "spoken_languages": ["<language> (native)", "<language> (fluent)"],
  "work_authorization": "citizenship or visa status as the CV states it; omit the key when it does not",
  "ideal_roles": ["short list of role types this CV is strongest for"],
  "gaps_or_risks": ["things a recruiter may flag, e.g. no people management, no mobile"]
}
```
Use `preferences` and `projects` only for context; do not copy them into the profile (they are stored separately and
passed to `/match` and `/tailor` on their own).

## 3. Apply

Call `apply_profile` with `{"profile": { ...the object above... }}`.
This bumps the profile version, which marks all existing match scores as stale.

## 4. Report

Summarise the profile in 5-8 lines (headline, seniority, top stack, domains, notable gaps) and ask the user to
correct anything wrong. If the Preferences field in the app is empty, suggest filling it (locations, salary floor,
company types, deal-breakers) and then running `/match`. If the CV does not state the work authorization, ask the
user to add it to Preferences too (e.g. where they may work without sponsorship): `/match` uses it for its location
rules.
