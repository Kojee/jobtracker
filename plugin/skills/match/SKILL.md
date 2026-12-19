---
name: match
description: Score open positions against the user's CV profile and preferences (0-100 with rationale) and store the scores in the job tracker. Use when the user says /match, "score the new positions", "how well do I fit", or after a /scan found new positions.
---

# /match — score positions against the profile

Every step is a tool call on the `jobtracker` MCP server (the Job Tracker app must be running).

## 1. Export

Call `export_matches` with `{}`.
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

Read `calibration.md` in this skill's folder first (`${CLAUDE_PLUGIN_ROOT}/skills/match/calibration.md`): it fixes
the scale (location rules and score bands, all relative to the exported profile and preferences). Then read the
export result. For each position produce:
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
