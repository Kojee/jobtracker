---
name: skills
description: "Extract the technologies and skills each scanned job posting asks for, mark which ones the user already knows, and store them in the job tracker so the Skills page can rank the most requested ones the user doesn't know yet. Use when the user says /skills, \"which techs should I learn\", \"extract the technologies\", or after a /scan added positions."
---

<!-- Generated from core/crates/mcp/prompts/skills.md by `JOBTRACKER_BLESS=1 cargo test -p jobtracker-mcp antigravity`: edit that file, not this one. -->

# /skills — extract requested technologies from job descriptions

Every step is a tool call on the `jobtracker` MCP server (the Job Tracker app must be running).

## 1. Export

Call `export_skills` with `{}`.
It returns `profile` (structured CV), `projects` (Markdown list of the user's
projects), `vocabulary` (every skill recorded so far: name, category, aliases, level, level_set_by_user) and
`positions` (id, company, title, description truncated). By default it selects open positions with a description
and no extraction yet, 40 at a time (`remaining_after_this_batch` says if more are left). Options: `all: true`
(re-extract every open position), `include_closed: true`, `min_score: N` (only positions scoring N+), `position_ids: [<id>, ...]`, `limit: N`.

## 2. Extract

For each position list the concrete technologies and hard skills the posting asks for:
- **Include**: programming languages, frameworks and libraries, databases, cloud providers and services that
  matter (e.g. "AWS Lambda" only if called out specifically, else "AWS"), infra/devops tools, data and ML tools,
  protocols/standards with real learning cost (gRPC, GraphQL, OAuth), and named practices with a learnable body of
  knowledge (distributed systems, LLM evaluation, fine-tuning, CI/CD, observability).
- **Exclude**: soft skills, generic phrases ("software engineering", "coding", "problem solving", "APIs" alone),
  degrees, years of experience, spoken languages, the company's own product names, perks and benefits.
- `required`: false when the posting presents it as nice-to-have / bonus / "familiarity with is a plus"; true
  otherwise. Technologies only named in the company's stack description ("our stack: ...") count as required.
- Typically 3-15 per posting. Don't pad thin descriptions.
- If the description holds no job content (only a cookie banner, an error page, a login wall), give the position an
  empty `skills` list so it is not exported again, and mention it in the report (its description needs a refetch).

**Naming**: reuse a `vocabulary` name whenever it means the same thing (match on aliases too). New skills get a
canonical, commonly used name ("Kubernetes", not "k8s"; "PostgreSQL", not "Postgres"; "Go", not "Golang") and
the variants as `aliases`. Keep granularity useful for learning decisions: "React" and "Next.js" are separate,
"AWS S3" folds into "AWS".

**Categories**: language, framework, database, cloud, infra, ai_ml, data, tool, practice, other.

**Level** (new skills, and existing ones where `level_set_by_user` is false and your judgement changed): compare
against `profile` and `projects`:
- `known`: listed in the profile or clearly used in its experience / projects, including obvious equivalents
  (profile has "Django REST Framework" → "REST APIs" known).
- `learning`: only "familiar" level or a passing mention.
- `unknown`: no evidence.
Never change the level of a skill whose `level_set_by_user` is true; the user set it on the Skills page.

## 3. Apply

Call `apply_skills` with:
```json
{
  "skills": [{"name": "Kubernetes", "category": "infra", "aliases": ["k8s"], "level": "unknown"}],
  "positions": [{"id": 123, "skills": [{"name": "Kubernetes", "required": true}, {"name": "Go", "required": false}]}]
}
```
`skills` needs to list only new skills and existing ones you want to update; every name used in `positions` must
be either in `skills` or in the vocabulary (unknown names are created uncategorised).

Repeat steps 1-3 while `remaining_after_this_batch` > 0 (the vocabulary grows with each batch, so re-export
instead of reusing the first result).

## 4. Report

Call `list_skills` with `{}` (`include_closed: true` to count closed positions too). It returns
`positions_analysed`, `good_fit_positions`, `good_fit_score` and `skills` (name, category, level,
level_set_by_user, `positions`, `required`, `good_fit`). List the top 10 skills with level `unknown` or `learning`
by `positions`, with `required` and `good_fit` counts (good fit = match score `good_fit_score`+). Add one or two sentences on which ones look like the best learning
investment given the profile (adjacency to what the user already knows, how often they are required in good-fit
roles). Point to the Skills screen in the app for the full table. Under 20 lines.
