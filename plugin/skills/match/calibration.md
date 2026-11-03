# /match calibration

Read this before scoring. The candidate profile comes from the `export_matches` result; this file fixes the
scale so runs stay comparable. Keep it in sync with the Preferences field on the Profile page.

## Location rules
- UK-only roles: the candidate is an EU citizen and likely needs sponsorship: cap ~45-55 even for great fits, ~40 if the
  posting says no sponsorship, and say so.
- US/Canada/APAC-only roles: <=15.

## Score = probability-like judgement they should apply AND would plausibly get an interview
70+ apply, 45-69 worth a look, <45 probably skip. Weigh seniority fit, stack overlap, domain overlap, location, salary
if shown. A totally different discipline (sales, hardware, legal, pure research science, design) scores < 15.
Staff/principal roles needing 10-15+ years or org-wide leadership: usually 15-40 depending on domain fit.
Junior/intern/II-level roles: cap ~35 (below their level).

## Calibration anchors (stay consistent with these)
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

