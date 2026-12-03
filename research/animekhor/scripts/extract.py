#!/usr/bin/env python3
"""Ad-hoc extraction from a captured HTML file: usage extract.py FILE PATTERN [flags]."""
import re, sys, html
p = sys.argv[1]
pat = sys.argv[2]
flagstr = sys.argv[3] if len(sys.argv) > 3 else "is"
flags = 0
for ch in flagstr:
    flags |= getattr(re, ch.upper())
h = open(p, encoding="utf-8", errors="replace").read()
r = re.compile(pat, flags)
for m in r.finditer(h):
    s = m.group(0) if not m.groups() else " | ".join(html.unescape(g or "") for g in m.groups())
    print(re.sub(r"\s+", " ", s)[:1400])
print(f"-- {len(list(r.finditer(h)))} matches --")
