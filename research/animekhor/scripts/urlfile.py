#!/usr/bin/env python3
"""Print raw-file path(s) for a URL substring from fetch_log.jsonl."""
import json, sys
q = sys.argv[1]
for line in open("/tmp/opencode/ak-research/fetch_log.jsonl"):
    r = json.loads(line)
    if q in r["url"]:
        print(f"{r['status']:>4} {r['bytes']:>8}  {r['url']}  -> raw/{r['file']}")
