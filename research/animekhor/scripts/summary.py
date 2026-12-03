#!/usr/bin/env python3
"""Summarise every logged capture: cards, ids, next links, eplister rows."""
import json, os, re
BASE = "/tmp/opencode/ak-research"
RAW = os.path.join(BASE, "raw")


def strip(s):
    return re.sub(r"\s+", " ", re.sub(r"<[^>]+>", " ", s)).strip()


for line in open(os.path.join(BASE, "fetch_log.jsonl")):
    r = json.loads(line)
    if r["status"] != 200:
        print(f"{r['status']} {r['url']}")
        continue
    try:
        h = open(os.path.join(RAW, r["file"]), encoding="utf-8", errors="replace").read()
    except Exception:
        continue
    cards = re.findall(r'(?is)<article\s+class="bs".*?</article>', h)
    ids = re.findall(r'(?is)<a\s+href="([^"]+)"[^>]*itemprop="url"[^>]*class="tip"[^>]*rel="(\d+)"', h)
    slugs = re.findall(r'(?is)<a\s+href="https://animekhor.org/anime/([^/"?]+)/"[^>]*itemprop="url"', h)
    epl = re.findall(r'(?is)<li\b[^>]*>\s*<a\s+href="([^"]+)"[^>]*>(.*?)</a>', h)
    nxt = re.findall(r'(?is)<link[^>]+rel="next"[^>]*href="([^"]+)"', h)
    body_next = re.findall(r'(?is)<a\b[^>]*href="([^"]+)"[^>]*class="r"[^>]*>(.*?)</a>', h)
    print(f"\n{r['url']}  [{r['bytes']}b]")
    print(f"  cards={len(cards)} rel-ids={len(ids)} anime-slugs={len(slugs)} eplister-rows={len(epl)}")
    print(f"  first ids={[x[1] for x in ids[:4]]} first slugs={slugs[:2]}")
    print(f"  head next={nxt[:2]} body next={[(x[0], strip(x[1])[:40]) for x in body_next[:3]]}")
