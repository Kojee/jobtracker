---
name: match
description: "Score open positions against the user's CV profile and preferences (0-100 with rationale) and store the scores in the job tracker. Use when the user says /match, \"score the new positions\", \"how well do I fit\", or after a /scan found new positions."
---

<!-- Generated from core/crates/mcp/prompts/match.md by `JOBTRACKER_BLESS=1 cargo test -p jobtracker-mcp antigravity`: edit that file, not this one. -->

# /match — score positions against the profile

Every step is a tool call on the `jobtracker` MCP server (the Job Tracker app must be running).

Positions requested by the user (may be empty): whatever the user gave with the request, if anything (Optional: position ids to (re)score, comma-separated. Empty: every unscored or stale position)

## 1. Export

Call `export_matches` with `{}` (or `{"position_ids": [...]}` when positions were requested above).
It returns `profile` (structured CV, built by `/profile`), `preferences` (free text
from the user), `projects` (Markdown list of the user's projects beyond the CV), and `positions` (id, company, title, location, salary, description truncated). By default it
selects open positions that are unscored or scored with an older profile version, excluding rejected / not
interested ones, 40 at a time (`remaining_after_this_batch` tells you if more are left). Options: `all: true`
(rescore everything), `position_ids: [<id>, ...]`, `limit: N`.

It also returns `decisions`: positions the user has already decided on, most recent first. `not_interested` ones
were turned down, with the user's `reason` when they gave one; `looking`, `applied`, `interviewed`, `offer` and
`rejected` (rejected by the company after applying) are ones they pursued. Each has the `score` it was given.

If `profile_empty` is true in the output, stop and tell the user to run `/profile` first (the `cv_text` field is
included as a fallback, but structured profile + preferences give much better scores).

## 2. Score

Read the calibration below first: it fixes the scale (location rules and score bands, all relative to the
exported profile and preferences). Then read the export result. For each position produce:
Treat `projects` as evidence on top of the profile: a project can close a gap the profile lists.
Before scoring, read `decisions`: they are what the user actually did, so they outrank your reading of the
preferences. Note what the turned-down positions have in common (their reasons first; without reasons, location,
company, role type, seniority) and what the pursued ones share. A new position that resembles turned-down ones on
the point the user gave as the reason scores lower, below 45 when the resemblance is close, and the rationale says
so ("like the Acme roles you passed on: France-only remote"). A turned-down position that still carries a high score
is a sign the scale is off for that kind of role, not a reason to ignore the decision. One decision without a
reason is weak evidence; a pattern across several is strong.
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

Everything about the candidate comes from the `export_matches` result: `profile` (stack,
seniority, domains, location, work authorization, gaps), `preferences` (free text: wanted locations, seniority,
salary floor, company types, dislikes) and `projects`. This section only fixes the scale so runs stay comparable; it
says nothing about who the candidate is.

### Score = probability-like judgement they should apply AND would plausibly get an interview
70+ apply, 45-69 worth a look, <45 probably skip. Weigh seniority fit, stack overlap, domain overlap, location, salary
if shown.

### Reference points (work these out from the export before scoring the batch)
- Core stack: the languages and frameworks the profile lists as expert or that carry the most recent roles.
  Adjacent stack: what it lists as proficient or familiar, and close relatives that are quick to learn.
- Level: the profile's seniority and years of experience.
- Domains and specific work: the profile's domains and highlights, plus `projects`.
- Location: where the candidate lives, where they may work without sponsorship (work authorization), and which
  places the preferences name as wanted, acceptable or excluded, including the remote scope.
- Deal-breakers and salary floor from the preferences.

Derive them, do not ask the user. If the preferences contain the user's own score anchors or calibration notes
("85: ...", "cap ... at 50"), those win over the bands below.

### Location and work authorization
- Wanted location, or remote that covers where the candidate lives: no adjustment.
- Not named in the preferences but workable without a permit and an easy move: 5 to 10 points lower.
- The candidate would need sponsorship or a visa they do not have: cap ~45-55 even for great fits, ~40 if the
  posting says no sponsorship, and say so.
- Excluded in the preferences, or on-site only in a region the candidate cannot work in and shows no interest in:
  <=15.
- Preferences silent on location: go by the profile's location and work authorization.
- Work authorization unknown: do not guess one. Score the rest, and when the role is in another country than the
  profile's location name it in the rationale as the thing to check.

### Level
- Two or more levels above the profile (e.g. staff/principal roles needing many more years or org-wide leadership
  than the profile shows): usually 15-40 depending on domain fit.
- Clearly below the candidate's level (e.g. junior or intern roles for a senior profile): cap ~35.

### Bands (stay consistent with these)
A role in the candidate's plain core discipline and one in a specialty they have evidence for sit on the SAME
scale: specific overlap adds a few points, it does not open a second scale.
- 88 Core stack, right level, wanted location, and the posting's main subject is something the profile or projects
  show the candidate has already built.
- 85 Core stack (language and main framework), right level, wanted location.
- 80 The same with one secondary gap that is learnable (another language or framework for part of the job): a gap,
  not a blocker.
- 75 Core language with a different framework, wanted location, any domain.
- 70 Core language mixed with a second primary language; or a full core-stack match in a location that is not
  listed but workable.
- 60 Strong domain fit, but the posting wants a background the profile lacks.
- 55 The specific topic matches, but the primary language is outside the candidate's stack.
- 50 Partial stack match; or a good fit with one hard requirement missing ("deep X required").
- 45 Good fit blocked by location or work authorization.
- 40 Perfect stack, blocked by location and the posting says no sponsorship.
- 35-45 Right discipline and level in a good location, but an entirely different stack (the stack is the gap, not
  the domain).
- 15-25 A different specialisation of the same profession, with nothing in the profile pointing to it.
- 8-18 Neighbouring roles that are not the candidate's job (pre-sales, solutions engineering, developer relations),
  unless the profile shows that work.
- 2-5 A different discipline altogether (sales, hardware, legal, manufacturing, facilities, design).

## 3. Apply

Call `apply_matches` with:
```json
{"matches": [{"id": 123, "score": 78, "rationale": "..."}]}
```
Repeat steps 1-3 while `remaining_after_this_batch` > 0, passing `"skip_decisions": true` on the later exports
(you already have them).

## 4. Report

List the positions scoring 70+ (company, title, score, one-line why), mention how many were scored in total,
and anything that looked like a strong fit but had a blocker worth a manual check. When the decisions show a pattern
the preferences don't state (e.g. every France-only remote role turned down), suggest the line to add to the
preferences in the Profile page, so later runs don't depend on inferring it. Under 20 lines.
