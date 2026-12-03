#!/usr/bin/env python3
"""Small stdlib analysis helpers for animekhor captures."""
import base64
import html
import os
import re
import sys
from collections import Counter

RAW = "/tmp/opencode/ak-research/raw"


def read(path):
    if os.path.isabs(path):
        return open(path, encoding="utf-8", errors="replace").read()
    if path.startswith("raw/") or path.startswith("./raw/"):
        return open(path, encoding="utf-8", errors="replace").read()
    return open(os.path.join(RAW, path), encoding="utf-8", errors="replace").read()


def find(fname, frag=""):
    for name in os.listdir(RAW):
        if frag in name and fname in name:
            return os.path.join(RAW, name)
    raise SystemExit(f"no file matching {fname!r} {frag!r}")


def stack(file):
    h = read(file)
    print("== generators ==")
    for m in re.finditer(r'(?is)<meta[^>]*name="generator"[^>]*>', h):
        print("  ", m.group(0)[:200])
    print("== wp-content plugin slugs ==")
    plugs = Counter(re.findall(r'(?i)/wp-content/plugins/([^/\'"\s?]+)', h))
    for k, v in plugs.most_common():
        print(f"  {v:>4} {k}")
    print("== theme ==")
    print("  ", Counter(re.findall(r'(?i)/wp-content/themes/([^/\'"\s?]+)', h)).most_common(10))
    print("== wp-json / api links ==")
    for m in re.finditer(r'(?i)<link[^>]*rel="[^"]*"[^>]*href="([^"]*(?:wp-json|api)[^"]*)"', h):
        print("  ", m.group(1))
    print("== version hints ==")
    for pat in [r'(?i)wp-includes/js/[^\'"\s]*ver=[^\'"\s]*', r'(?i)[?&]ver=([\d.]+)',
                r'(?i) WordPress [\d.]+', r'(?i)yoast[^<"\']{0,60}',
                r'(?i)litespeed[^<"\']{0,60}', r'(?i)wordfence[^<"\']{0,60}']:
        vals = Counter(re.findall(pat, h))
        print(f"  {pat}: {vals.most_common(12)}")
    print("== head links ==")
    for m in re.finditer(r'(?is)<link\b[^>]+>', h):
        t = m.group(0)
        if any(x in t.lower() for x in ['rel="canonical"', 'rel="next"', 'rel="prev"',
                                        'alternate', 'shortlink', 'pingback', 'apple-touch']):
            print("  ", re.sub(r"\s+", " ", t)[:300])
    print("== admin-ajax occurrences ==")
    print("  ", len(re.findall(r'(?i)admin-ajax\.php', h)))
    for m in list(re.finditer(r'(?i).{0,140}admin-ajax\.php.{0,140}', h))[:6]:
        print("   ", re.sub(r"\s+", " ", m.group(0))[:290])
    print("== t.me / telegram ==")
    print("  ", Counter(re.findall(r'(?i)(?:t\.me/|telegram[^<"\'\s]{0,40})', h)).most_common(10))
    print("== robots/meta ==")
    for m in re.finditer(r'(?is)<meta[^>]+>', h):
        t = m.group(0)
        if any(x in t.lower() for x in ['robots', 'description', 'og:', 'twitter:']):
            print("  ", re.sub(r"\s+", " ", t)[:250])


def cards(file):
    h = read(file)
    arts = re.findall(r'(?is)<article\s+class="bs".*?</article>', h)
    print(f"== cards: {len(arts)} ==")
    for a in arts[:3]:
        print("  CARD:", re.sub(r"\s+", " ", a)[:1200])
    hrefs = re.findall(r'(?is)<a\s+href="([^"]+)"[^>]*itemprop="url"', h)
    print("  itemprop urls:", len(hrefs), hrefs[:5])
    print("  /anime/ article links:", len(re.findall(r'href="https://animekhor.org/anime/', h)))
    print("== pagination anchors ==")
    for m in re.finditer(r'(?is)<a\b[^>]*(?:class="[^"]*(?:r|next|page-numbers)[^"]*"|rel="next")[^>]*>[^<]*(?:next|»|&raquo;|older)[^<]*</a>', h):
        print("  ", re.sub(r"\s+", " ", m.group(0))[:250])
    for m in re.finditer(r'(?is)<link[^>]+rel="next"[^>]*>', h):
        print("  head:", m.group(0)[:250])
    print("  ?page= occurrences:", Counter(re.findall(r'(?i)[?&]page=(\d+)', h)).most_common(12))
    print("  /page/N/ occurrences:", Counter(re.findall(r'(?i)/page/(\d+)/', h)).most_common(12))


def mirrors(file):
    h = read(file)
    print("== mirrors/players in", file, "==")
    for m in re.finditer(r'(?is)<select[^>]*class="mirror"[^>]*>(.*?)</select>', h):
        print("  SELECT:", re.sub(r"\s+", " ", m.group(0))[:300])
        for o in re.finditer(r'(?is)<option\s+value="([^"]*)"([^>]*)>(.*?)</option>', m.group(1)):
            val = html.unescape(o.group(1)).strip()
            pad = "=" * (-len(val) % 4)
            try:
                dec = base64.b64decode(val + pad).decode("utf-8", "replace")
            except Exception as e:
                dec = f"<decode error: {e}>"
            print(f"   OPT {o.group(2)[:60]!r} label={html.unescape(re.sub('<[^>]+>', '', o.group(3))).strip()!r}")
            print("     decoded:", re.sub(r"\s+", " ", dec)[:500])
    print("  iframes:")
    for m in re.finditer(r'(?is)<iframe\b[^>]*>', h):
        t = m.group(0)
        if 'lazyload' in t.lower() or 'about:blank' in t.lower() or 'youtube' in t.lower():
            continue
        print("   ", re.sub(r"\s+", " ", t)[:400])
    print("  data-litespeed-src:", Counter(re.findall(r'data-litespeed-src="([^"]+)"', h)).most_common(8))
    print("  select.mirror:", len(re.findall(r'(?is)<select[^>]*class="mirror"', h)))
    print("  option value count:", len(re.findall(r'(?is)<option[^>]*value="[^"]{40,}"', h)))


def series(file):
    h = read(file)
    print("== series in", file, "==")
    block = re.search(r'(?is)<div\s+class="spe"[^>]*>(.*?)</div>', h)
    print("  spe block:", re.sub(r"\s+", " ", block.group(1))[:1500] if block else None)
    print("  spans with b:", [re.sub(r"\s+", " ", a + ": " + b)[:200] for a, b in re.findall(r'(?is)<span[^>]*>\s*<b>([^<]+):</b>(.*?)</span>', h)[:30]])
    g = re.search(r'(?is)<div\s+class="genxed"[^>]*>(.*?)</div>', h)
    print("  genxed:", re.sub(r"\s+", " ", g.group(1))[:500] if g else None)
    rows = re.findall(r'(?is)<li\b[^>]*>\s*<a\s+href="([^"]+)"[^>]*>(.*?)</a>', h)
    print("  eplister li rows:", len(rows))
    for u, b in rows[:5]:
        print("   ", u, "|", re.sub(r"\s+", " ", re.sub(r"<[^>]+>", " ", b)).strip()[:160])
    print("  epl-num:", Counter(re.findall(r'(?is)<div\s+class="epl-num"[^>]*>(.*?)</div>', h)).most_common(5))


if __name__ == "__main__":
    cmd, *args = sys.argv[1:]
    globals()[cmd](*args)
