---
name: prep
description: "Prepare a batch of job applications at once (tailored CV, cover letter, answers to likely form questions) for the best-ranked positions in the job tracker, and put them in the Apply queue for the user to review and send. Use when the user says /prep, \"prepare applications\", \"get the next batch ready\", \"prep the top N\"."
---

<!-- Generated from core/crates/mcp/prompts/prep.md by `JOBTRACKER_BLESS=1 cargo test -p jobtracker-mcp antigravity`: edit that file, not this one. -->

# /prep — prepare a batch of applications

Every step is a tool call on the `jobtracker` MCP server (the Job Tracker app must be running). Arguments
(optional): a number (batch size, default 8), a minimum score (default 70), or explicit position ids.

Arguments given by the user (may be empty): whatever the user gave with the request, if anything (Optional: batch size (default 8), a minimum score, or explicit position ids)

## 1. Export

Call `export_prep` with `{"limit": 8}` (add `"min_score": N` if the user gave one), or with
`{"position_ids": [123, 456]}` for explicit positions (prepared even if they were already).
Picks open positions with status new/looking, not prepared yet, score >= min, ranked by priority (match score plus
a bonus for fresh postings). It returns:
- `positions`: one row per position (id, company, title, score, priority, posted, `already_prepared`, `cv_sent`).
  No bundles by default: each position's `context`, `base_tex` and `current_tex` come from `export_tailor`
  `{"position_id": <id>}` when that position is prepared.
- `saved_answers`: the user's own wording for common form questions.
- `cover_letter_examples`: earlier letters, sent ones first; the user's voice.

If a row has `cv_sent: true`, that CV already went out with an application: skip the CV for it (no `cv_tex` in
`apply_prep`) and say so in the report.

## 2. Prepare each position

Prepare the positions one at a time, in priority order: for each one follow the 'Per-position instructions' below
from start to finish, ending with its `apply_prep` call, before moving to the next. Keep only the short note and
the `apply_prep` result of a finished position in mind; the next position's bundle (fetched with
`export_tailor` right before working on it) is all you need for it.

If your client can run parallel sub-agents that have access to the `jobtracker` tools, you may instead hand each
position to its own sub-agent with these instructions and the position id; each sub-agent fetches its bundle with
`export_tailor` `{"position_id": <id>}`, the saved answers and examples with `export_prep`
`{"position_ids": [<id>]}`, and calls `apply_prep` itself.

### Per-position instructions

Call `export_tailor` with `{"position_id": <id>}` for the position's bundle (`context`, `base_tex`,
`current_tex`). Take the `saved_answers` and `cover_letter_examples` from the `export_prep` result (call
`export_prep` with `{"position_ids": [<id>]}` if you don't have it). Produce:

1. **`cv_tex`**: the tailored CV (full LaTeX source, starting from `current_tex`). Follow every tailoring rule listed
   under 'CV tailoring rules' below
   (truthful only, lead with relevance, badges, gaps, projects, trim, LaTeX intact, one page). Take wording from
   `base_tex` and `projects`; descriptive adjectives that appear only in the structured profile are suspect, don't
   add them. Check it compiles and fits one page: call `compile_latex` with `{"tex": "<draft>"}`; fix any
   `errors` and make sure `page_count` is 1. Skip the CV entirely when `cv_sent` is true.
2. **`cover_letter`**: plain text, no LaTeX (the app wraps it in a letter template with name, date, company
   and role). Match the voice of `cover_letter_examples`: "Dear <Company> team,", an opening that ties what the
   company does to concrete work from the CV, 2-3 body paragraphs each built on one specific piece of evidence
   (numbers and names as the CV states them), one closing line, "Best regards," and the name from `profile.name`. 250-380 words.
   Same truthfulness rule as the CV: every claim must be backed by `base_tex`, the profile or `projects`; name a
   real gap honestly rather than papering over it. No buzzwords, no "I am excited to apply", no restating the
   job ad back to them. Don't copy paragraphs from the examples verbatim; reuse facts, not sentences.
3. **`answers`**: `[{"question": "...", "answer": "..."}]` for questions this posting's form is likely to
   ask that the saved answers can't cover as-is: always "Why do you want to work at <Company>?" (3-5 sentences,
   specific to the company and role), plus any question the description itself asks applicants to address.
   When a saved answer covers a question generally, write the posting-specific version only if it would
   materially change. Keep the user's tone from the saved answers. Never invent salary figures, dates or legal
   facts (notice period, visa): leave those to the saved answers.
4. **`note`**: at most 5 short lines for the user reviewing the queue: the main CV changes, the angle of the
   letter, and anything to double-check before sending (a gap you named, a claim close to the edge, an
   unusual form requirement in the posting such as a portfolio or a test task).

Then save them with `apply_prep`:
```json
{"position_id": 123, "cv_tex": "...", "cover_letter": "...", "answers": [{"question": "...", "answer": "..."}], "note": "..."}
```
It saves the CV and cover letter as new revisions of the position's documents (compiled; earlier revisions stay
restorable), stores the answers and note, and moves the position to "looking". Check the result: `status`
must be `ok` and `page_count` 1 for both `cv` and `cover_letter`; fix the content and call `apply_prep` again for
that position if not.

### CV tailoring rules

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

## 3. Check

Go over the `apply_prep` results. For any position whose `apply_prep` result was not `ok` with
one page per document, fix it and call `apply_prep` again for that position.

## 4. Report

Under 15 lines: one line per position (company, title, score, the letter's angle), anything skipped and why, and
a pointer to the Apply queue in the Job Tracker app, where the user reviews and sends them (the Chrome extension
fills the forms from there).
