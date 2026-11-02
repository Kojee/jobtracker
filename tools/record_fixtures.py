#!/usr/bin/env python
"""Record HTTP fixtures for the Rust adapter tests by running the Django app's adapters once.

Run from the OLD repo so its virtualenv and settings are used:

    cd ~/repos/job-app && uv run python ~/repos/jobtracker/tools/record_fixtures.py [--out ~/repos/jobtracker/core/fixtures]
                                                                                     [--company <name>]... [--adapter <name>]...

Per company it writes core/fixtures/<adapter>/<slug>/:
  meta.json       company, careers_url, adapter, config (from detect_adapter), filters (profile scan filters), recorded_at
  responses.json  every HTTP request the adapter made: method, url (final, with params), status, content_type, body file,
                  payload (JSON body or form fields for POSTs)
  NNN.json|.html  response bodies
  expected.json   the FetchResult the Python adapter returned: adapter, jobs, complete, notes (+ text for generic pages)
  error.txt       instead of expected.json when the adapter raised

Playwright is disabled: the Rust port has no browser, so fixtures must reflect plain HTTP.
"""
from __future__ import annotations

import argparse
import dataclasses
import json
import os
import re
import shutil
import sys
import traceback
from datetime import datetime, timezone
from pathlib import Path

OLD_REPO = Path(__file__).resolve().parents[3] / "job-app" if (Path(__file__).resolve().parents[3] / "job-app").exists() else Path.cwd()
sys.path.insert(0, str(OLD_REPO / "backend"))
os.environ.setdefault("DJANGO_SETTINGS_MODULE", "config.settings")

import django  # noqa: E402

django.setup()

import requests  # noqa: E402

from tracker.models import Company, Profile, ScrapeStatus  # noqa: E402
from tracker.scrapers import adapters  # noqa: E402
from tracker.scrapers.filters import passes_filters  # noqa: E402


class Recorder:
    def __init__(self):
        self.entries: list[dict] = []
        self.bodies: list[tuple[str, str]] = []

    def install(self):
        original = requests.Session.request
        rec = self

        def request(self_, method, url, **kw):
            payload = None
            if kw.get("json") is not None:
                payload = kw["json"]
            elif kw.get("data") is not None:
                payload = {k: str(v) for k, v in dict(kw["data"]).items()}
            try:
                resp = original(self_, method, url, **kw)
            except requests.RequestException as e:
                rec.entries.append({"method": method.upper(), "url": url, "status": 0, "content_type": "", "body": "", "error": str(e), **({"payload": payload} if payload is not None else {})})
                raise
            ctype = resp.headers.get("Content-Type", "")
            ext = "json" if "json" in ctype or resp.text.lstrip().startswith(("{", "[")) else "html"
            name = f"{len(rec.entries) + 1:03d}.{ext}"
            rec.bodies.append((name, resp.text))
            entry = {"method": method.upper(), "url": resp.url, "status": resp.status_code, "content_type": ctype, "body": name}
            if payload is not None:
                entry["payload"] = payload
            rec.entries.append(entry)
            return resp

        requests.Session.request = request
        return original

    @staticmethod
    def uninstall(original):
        requests.Session.request = original


def slug(name: str) -> str:
    return re.sub(r"[^a-z0-9]+", "-", name.lower()).strip("-")[:60]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", default=str(Path(__file__).resolve().parents[1] / "core" / "fixtures"))
    ap.add_argument("--company", action="append", default=[])
    ap.add_argument("--adapter", action="append", default=[])
    ap.add_argument("--include-unscrapable", action="store_true")
    args = ap.parse_args()
    out_root = Path(args.out)

    profile = Profile.get()
    filters = {"keywords": profile.filter_keywords, "locations": profile.filter_locations,
               "exclude_locations": profile.filter_exclude_locations, "exclude_keywords": profile.filter_exclude_keywords}
    keep = lambda title, loc: passes_filters(title, loc, profile.filter_keywords, profile.filter_locations,  # noqa: E731
                                             profile.filter_exclude_locations, profile.filter_exclude_keywords)

    qs = Company.objects.exclude(careers_url="").order_by("name")
    if args.company:
        qs = qs.filter(name__in=args.company)
    elif not args.include_unscrapable:
        qs = qs.filter(scrape_status__in=[ScrapeStatus.OK, ScrapeStatus.UNTESTED])

    summary = []
    for c in qs:
        name, cfg = adapters.detect_adapter(c.careers_url)
        if args.adapter and name not in args.adapter:
            continue
        d = out_root / name / slug(c.name)
        shutil.rmtree(d, ignore_errors=True)
        d.mkdir(parents=True)
        rec = Recorder()
        original = rec.install()
        print(f"{name:15} {c.name} ...", file=sys.stderr, flush=True)
        try:
            res = adapters.fetch_company_listing(c.careers_url, keywords=profile.filter_keywords, allow_playwright=False,
                                                 keep=keep, locations=profile.filter_locations)
            expected = {"adapter": res.adapter, "complete": res.complete, "notes": res.notes,
                        "jobs": [dataclasses.asdict(j) for j in res.jobs] if res.jobs is not None else None}
            if res.jobs is None:
                expected["text"] = res.text
            (d / "expected.json").write_text(json.dumps(expected, indent=1, ensure_ascii=False), encoding="utf-8")
            status = f"ok jobs={len(res.jobs) if res.jobs is not None else 'page'}"
        except Exception as e:  # noqa: BLE001
            (d / "error.txt").write_text(f"{e}\n\n{traceback.format_exc()}", encoding="utf-8")
            status = f"error: {str(e)[:80]}"
        finally:
            Recorder.uninstall(original)
        for fname, body in rec.bodies:
            (d / fname).write_text(body, encoding="utf-8")
        (d / "responses.json").write_text(json.dumps(rec.entries, indent=1, ensure_ascii=False), encoding="utf-8")
        (d / "meta.json").write_text(json.dumps({
            "company": c.name, "careers_url": c.careers_url, "adapter": name, "config": cfg, "filters": filters,
            "recorded_at": datetime.now(timezone.utc).isoformat(timespec="seconds"),
        }, indent=1, ensure_ascii=False), encoding="utf-8")
        print(f"{name:15} {c.name}: {status} ({len(rec.entries)} requests)", file=sys.stderr, flush=True)
        summary.append({"company": c.name, "adapter": name, "status": status, "requests": len(rec.entries)})
    print(json.dumps(summary, indent=1))


if __name__ == "__main__":
    main()
