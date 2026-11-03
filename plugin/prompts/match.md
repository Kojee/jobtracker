---
name: match
description: Score open positions against the user's CV profile and preferences (0-100 with rationale) and store the scores in the job tracker. Use when the user says /match, "score the new positions", "how well do I fit", or after a /scan found new positions.
arguments:
  - name: position_ids
    description: "Optional: position ids to (re)score, comma-separated. Empty: every unscored or stale position."
    required: false
---

# /match — score positions against the profile

Every step is a tool call on the `jobtracker` MCP server (the Job Tracker app must be running).

Positions requested by the user (may be empty): {{position_ids}}

## 1. Export

Call `export_matches` with `{}` (or `{"position_ids": [...]}` when positions were requested above).
It returns `profile` (structured CV, built by `/profile`), `preferences` (free text
from the user), `projects` (Markdown list of the user's projects beyond the CV), and `positions` (id, company, title, location, salary, description truncated). By default it
selects open positions that are unscored or scored with an older profile version, excluding rejected / not
interested ones, 40 at a time (`remaining_after_this_batch` tells you if more are left). Options: `all: true`
(rescore everything), `position_ids: [<id>, ...]`, `limit: N`.

If `profile_empty` is true in the output, stop and tell the user to run `/profile` first (the `cv_text` field is
included as a fallback, but structured profile + preferences give much better scores).

## 2. Score

Read the calibration below first: it holds
the score anchors (plain backend and AI roles on the same scale). Then read the export result. For each position produce:
Treat `projects` as evidence on top of the profile: a project can close a gap the profile lists.
- `score` 0-100: the probability-like judgement that this is a role the user should apply to **and** would plausibly
  get an interview for. Weigh: seniority fit, core stack overlap, domain overlap, location/remote vs the
  preferences, salary when shown, visa/relocation hints, and any explicit dislikes in the preferences. A role in
  a location the user excluded, or a totally different discipline, scores below 25 even if the stack fits.
  70+ means "apply", 45-69 "worth a look", below 45 "probably skip".
- `rationale`: 2-4 sentences, concrete, in second person ("you", "your"). Name the strongest match points and the main gaps or red flags
  (e.g. "requires 5y Go, CV shows Python/TS", "on-site Berkeley only"). No filler.

Positions with an empty description: score from title + location + company only and say so in the rationale.
Be consistent across the batch: compare similar roles against each other before finalising.

## Calibration

The candidate profile comes from the `export_matches` result; these anchors fix the
scale so runs stay comparable. Keep them in sync with the Preferences field on the Profile page.

### Location rules
- UK-only roles: the candidate is an EU citizen and likely needs sponsorship: cap ~45-55 even for great fits, ~40 if the
  posting says no sponsorship, and say so.
- US/Canada/APAC-only roles: <=15.

### Score = probability-like judgement they should apply AND would plausibly get an interview
70+ apply, 45-69 worth a look, <45 probably skip. Weigh seniority fit, stack overlap, domain overlap, location, salary
if shown. A totally different discipline (sales, hardware, legal, pure research science, design) scores < 15.
Staff/principal roles needing 10-15+ years or org-wide leadership: usually 15-40 depending on domain fit.
Junior/intern/II-level roles: cap ~35 (below their level).

### Calibration anchors (stay consistent with these)
Plain backend (no AI component) and AI roles sit on the SAME scale:
- 85 Senior Python/Django backend engineer, product company, Berlin/Dublin/remote-EU, Postgres/Celery/AWS
  (e.g. Kraken senior Python/Django engineer in an EU office): core stack, right level, right place.
- 80 Senior Python/Django backend with a React frontend part, remote-EU (e.g. Sentry/PostHog product engineering):
  React is a learnable gap, not a blocker.
- 75 Senior Python backend (FastAPI/Flask/plain Python) in a preferred location, any domain.
- 70 Senior backend in Python + TypeScript/Node mix, or Python role in an unlisted but easy EU city (Paris, Vienna, Lisbon).
- 88 Kraken "Senior SE - AI Foundations", Berlin: Python AI platform (LLM gateways, MCP gateway, agent runtimes, evals).
- 82 Stripe "Software Engineer, Stripe Tax", Dublin: tax domain = their VAT pipeline.
- 80 Nvidia "Senior SE, Applied AI", Munich: production Python LLM/RAG/agentic systems.
- 78 Snowflake "Software Engineer", Warsaw: LLM agents + large-scale evaluations of internal tools.
- 60 Databricks "AI Forward Deployed Engineer", Amsterdam: GenAI fit but wants extensive data-science background.
- 55 Elastic "Senior SE - Integrations (Elastic MCP server)", remote Ireland: MCP match but primary language Go.
- 52 Databricks senior full-stack FDE Berlin: good fit except deep Spark required.
- 50 Spotify Senior Fullstack, Stockholm: React + Java stack, partial match.
- 45 Cloudflare Senior ML Engineer (LLM inference), London/Austin: good domain, UK blocker.
- 40 Kraken Senior SE Python/Django, London, "no visa sponsorship": perfect stack, blocked by UK + no sponsorship.
- 35-45 senior backend roles in Java/Scala/Go/Ruby-only stacks in good locations (stack is the gap, not the domain).
- 15-25 Rust/C++ systems, kernel/networking, search-engine internals.
- 8-18 pre-sales / solutions engineer / developer relations.
- 2-5 hardware, manufacturing, facilities, sales.

## 3. Apply

Call `apply_matches` with:
```json
{"matches": [{"id": 123, "score": 78, "rationale": "..."}]}
```
Repeat steps 1-3 while `remaining_after_this_batch` > 0.

## 4. Report

List the positions scoring 70+ (company, title, score, one-line why), mention how many were scored in total,
and anything that looked like a strong fit but had a blocker worth a manual check. Under 20 lines.
