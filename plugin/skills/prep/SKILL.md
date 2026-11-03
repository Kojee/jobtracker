---
name: prep
description: Prepare a batch of job applications at once (tailored CV, cover letter, answers to likely form questions) for the best-ranked positions in the job tracker, and put them in the Apply queue for the user to review and send. Use when the user says /prep, "prepare applications", "get the next batch ready", "prep the top N".
---

# /prep — prepare a batch of applications

Every step is a tool call on the `jobtracker` MCP server (the Job Tracker app must be running). Arguments
(optional): a number (batch size, default 8), a minimum score (default 70), or explicit position ids.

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

With more than 2 positions, spawn one general-purpose subagent per position, all in a single message, each told:
"Prepare the job application for position <id> (<company>, <title>) in the Job Tracker. Call the `export_tailor`
tool of the `jobtracker` MCP server with `{"position_id": <id>}` for its bundle and `export_prep` with
`{"position_ids": [<id>]}` for the saved answers and cover letter examples, then follow the 'Per-position instructions' section of
`${CLAUDE_PLUGIN_ROOT}/skills/prep/SKILL.md`, including the final `apply_prep` call for this position.
<If cv_sent: The CV for this position was already sent: do not touch the CV, leave `cv_tex` out.>
Reply with the note you saved and the `apply_prep` result (status and page_count of each document)."
With 1-2 positions, do them yourself.

### Per-position instructions

Call `export_tailor` with `{"position_id": <id>}` for the position's bundle (`context`, `base_tex`,
`current_tex`). Take the `saved_answers` and `cover_letter_examples` from the `export_prep` result (call
`export_prep` with `{"position_ids": [<id>]}` if you don't have it). Produce:

1. **`cv_tex`**: the tailored CV (full LaTeX source, starting from `current_tex`). Follow every rule in section 2
   of `${CLAUDE_PLUGIN_ROOT}/skills/tailor/SKILL.md`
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

## 3. Check

Collect every subagent's reply (and your own results). For any position whose `apply_prep` result was not `ok` with
one page per document, fix it and call `apply_prep` again for that position.

## 4. Report

Under 15 lines: one line per position (company, title, score, the letter's angle), anything skipped and why, and
a pointer to the Apply queue in the Job Tracker app, where the user reviews and sends them (the Chrome extension
fills the forms from there).
