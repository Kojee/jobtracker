---
name: tailor
description: "Tailor the user's LaTeX CV to one job posting in the job tracker, saving it as a revision of that position's CV so the user can review the diff and undo it in the editor. Use when the user says /tailor <position id>, \"tailor my CV for <role>\", \"adapt the CV to this job\"."
---

<!-- Generated from core/crates/mcp/prompts/tailor.md by `JOBTRACKER_BLESS=1 cargo test -p jobtracker-mcp antigravity`: edit that file, not this one. -->

# /tailor — adapt the CV to one posting

Every step is a tool call on the `jobtracker` MCP server (the Job Tracker app must be running).

Position: whatever the user gave with the request, if anything (Position id, or company/role words to search for)

Argument: a position
id (ask the user for one when it is empty above). If the user gave a company/role instead, find it with `find_positions` `{"query": "<words>"}` and confirm the
match from the list.

## 1. Export

Call `export_tailor` with `{"position_id": <id>}`. It returns:
- `context`: the posting (full description), match score and rationale (gaps already identified), your notes
  (comments), the structured profile and preferences, `projects` (Markdown the user wrote on the Profile page:
  work that didn't fit on the CV), and whether a tailored CV already exists (`tailored_cv`).
- `base_tex`: the base CV from the Profile page.
- `current_tex`: the position's tailored CV so far, or a copy of the base when none exists.

If `context.tailored_cv.sent` is true, the CV was already sent with an application: tell the user and ask before changing it
(the sent version stays frozen in the revisions either way).

## 2. Tailor

Read `context` and `current_tex`. Write the draft as a full LaTeX source, starting from `current_tex`.

Rules, in priority order:
1. **Truthful only.** Never invent employers, titles, dates, technologies, metrics or responsibilities. Every claim
   must be supported by `base_tex`, the structured profile or `projects`. You may rephrase, reorder, emphasise, condense or drop.
   Watch for small connective inferences too: do not attach a fact to a context the CV doesn't state (e.g. saying
   optimised queries sat "behind the REST API" when the CV only says they served call analytics).
2. **Lead with relevance.** Within each role, put the bullets that best match the posting first. Mirror the posting's
   terminology where it describes the same thing (e.g. "REST APIs" vs "HTTP services").
3. **Badges.** Reorder each role's technology badge so technologies the posting names come first. Only list
   technologies already shown for that role.
4. **Address the gaps** named in the match rationale only with genuine evidence (e.g. surface existing React/TypeScript
   work if React is a gap); if there is none, leave it.
5. **Projects.** Use an entry from `projects` only when it is clearly more relevant to the posting than what it
   displaces. Put it under the employer its entry names (as a bullet, adding its technologies to that role's badge);
   with no employer named, add it to a short "Projects" section instead. Use only the facts the entry states.
6. **Trim noise.** Shorten or drop bullets irrelevant to this role to make room; keep the CV to **one page**.
7. **Keep the LaTeX intact.** Same preamble, same macros, and keep the block marked
   `% pdfLaTeX (Overleaf) and XeTeX (Tectonic) compatibility` unchanged. Escape `%`, `&`, `$`, `#`, `_`.
8. Keep the language of the CV (English) unless the posting is in another language and the user asked otherwise.

## 3. Check the draft

Call `compile_latex` with `{"tex": "<full draft source>"}`. It compiles without saving and returns `ok`, `errors`
(with line numbers), `page_count` and `log_tail`.
Fix errors and anything over one page before saving, so the revision history only holds working versions.

## 4. Save as a revision

Call `apply_tailor` with `{"position_id": <id>, "tex": "<full draft source>", "note": "<10-word summary of the changes>"}`.
The output has `document_id`, `status`, `errors` and `page_count`. The previous version stays in the revision history.

## 5. Report

In under 12 lines: what you changed and why (tie each change to the posting), which `projects` entries you used, anything you deliberately did NOT add
because the CV has no evidence for it, and where to review it: the position's CV in the Job Tracker app's
document editor (Revisions panel shows the diff), where the user can restore the previous version if they disagree.
