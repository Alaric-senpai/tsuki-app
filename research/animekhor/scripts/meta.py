#!/usr/bin/env python3
"""Extract stack/filter/JSON facts from existing captures (no network)."""
import json, os, re, sys
BASE = "/tmp/opencode/ak-research"
RAW = os.path.join(BASE, "raw")
logs = {}
for line in open(os.path.join(BASE, "fetch_log.jsonl")):
    r = json.loads(line)
    logs[r["url"]] = r


def body(url_part):
    for u, r in logs.items():
        if url_part in u:
            return open(os.path.join(RAW, r["file"]), encoding="utf-8", errors="replace").read()
    raise SystemExit("no capture for " + url_part)


def show(label, h, pat, limit=30, flags=re.I | re.S):
    vals = re.findall(pat, h, flags)
    print(f"== {label}: {len(vals)} ==")
    for v in vals[:limit]:
        print("  ", re.sub(r"\s+", " ", str(v))[:260])
    if len(vals) > limit:
        print("   ...", len(vals) - limit, "more")


mode = sys.argv[1] if len(sys.argv) > 1 else "all"
if mode in ("all", "filters"):
    h = body("/anime/")
    show("form selects/inputs", h, r"<(?:select|input|button)[^>]*(?:name|id)=\"[^\"]+\"[^>]*>")
    show("genre options", h, r'<option[^>]*value="([^"]*)"[^>]*>([^<]*)</option>', 12)
    show("filter form action", h, r'<form[^>]*>.{0,600}?</form>', 2)
    show("body next anchors", h, r'<a\b[^>]*(?:class="r"|next|page-numbers)[^>]*>.{0,90}?</a>', 10)
if mode in ("all", "json"):
    h = body("?p=51197")
    show("script types", h, r'<script[^>]*type="([^"]+)"[^>]*>', 20)
    show("inline script snippets with episode/json", h, r'<script(?![^>]*src)[^>]*>(.{0,400}?(?:episode|json|ajax|watch)[^<]{0,400})</script>', 20)
    show("application/ld+json", h, r'<script type="application/ld\+json"[^>]*>(.*?)</script>', 5)
    show("wp-json links", h, r'<link[^>]*rel="https://api\.w\.org/"[^>]*>', 5)
    show("eplister counts", h, r'<div\s+class="eplister"[^>]*>(.*?)</ul>', 2)
if mode in ("all", "rest"):
    t = body("wp/v2/types")
    print("== REST types ==")
    try:
        d = json.loads(t)
        for k, v in d.items():
            print(f"  {k}: rest_base={v.get('rest_base')} slug={v.get('slug')} name={v.get('name')}")
    except Exception as e:
        print("  parse error", e, t[:200])
    x = body("wp/v2/taxonomies")
    print("== REST taxonomies ==")
    d = json.loads(x)
    for k, v in d.items():
        print(f"  {k}: rest_base={v.get('rest_base')} types={v.get('types')}")
if mode in ("all", "feed"):
    h = body("/feed/")
    show("rss items", h, r"<item>.*?</item>", 3)
    show("feed self link", h, r'<atom:link[^>]+>', 3)
if mode in ("all", "stack"):
    h = body("/anime/")
    show("theme js/css", h, r"/wp-content/themes/[^'\"\s?]+", 30)
    show("plugins", h, r"/wp-content/plugins/([^/'\"]+)", 20)
    show("telegram links", h, r'href="(https://t\.me/[^"]+)"', 10)
    show("yoast graph ids", h, r'"@id":"([^"]+)"', 12)
