# /match calibration

Read this before scoring. Everything about the candidate comes from the `export_matches` result: `profile` (stack,
seniority, domains, location, work authorization, gaps), `preferences` (free text: wanted locations, seniority,
salary floor, company types, dislikes) and `projects`. This file only fixes the scale so runs stay comparable; it
says nothing about who the candidate is.

## Score = probability-like judgement they should apply AND would plausibly get an interview
70+ apply, 45-69 worth a look, <45 probably skip. Weigh seniority fit, stack overlap, domain overlap, location, salary
if shown.

## Reference points (work these out from the export before scoring the batch)
- Core stack: the languages and frameworks the profile lists as expert or that carry the most recent roles.
  Adjacent stack: what it lists as proficient or familiar, and close relatives that are quick to learn.
- Level: the profile's seniority and years of experience.
- Domains and specific work: the profile's domains and highlights, plus `projects`.
- Location: where the candidate lives, where they may work without sponsorship (work authorization), and which
  places the preferences name as wanted, acceptable or excluded, including the remote scope.
- Deal-breakers and salary floor from the preferences.

Derive them, do not ask the user. If the preferences contain the user's own score anchors or calibration notes
("85: ...", "cap ... at 50"), those win over the bands below.

## Location and work authorization
- Wanted location, or remote that covers where the candidate lives: no adjustment.
- Not named in the preferences but workable without a permit and an easy move: 5 to 10 points lower.
- The candidate would need sponsorship or a visa they do not have: cap ~45-55 even for great fits, ~40 if the
  posting says no sponsorship, and say so.
- Excluded in the preferences, or on-site only in a region the candidate cannot work in and shows no interest in:
  <=15.
- Preferences silent on location: go by the profile's location and work authorization.
- Work authorization unknown: do not guess one. Score the rest, and when the role is in another country than the
  profile's location name it in the rationale as the thing to check.

## Level
- Two or more levels above the profile (e.g. staff/principal roles needing many more years or org-wide leadership
  than the profile shows): usually 15-40 depending on domain fit.
- Clearly below the candidate's level (e.g. junior or intern roles for a senior profile): cap ~35.

## Bands (stay consistent with these)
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
