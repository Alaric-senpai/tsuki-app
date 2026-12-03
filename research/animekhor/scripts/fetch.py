#!/usr/bin/env python3
"""Rate-limited, logged HTTP fetcher for animekhor.org research (stdlib only).

Usage:
  python3 fetch.py URL [URL ...]          # fetch each URL, log one JSON line
  python3 fetch.py --headers URL          # also print response headers
  python3 fetch.py --name NAME URL        # override raw filename

Every body is saved under raw/ (sha256 prefix + slug). One JSON line per
request is appended to fetch_log.jsonl. At least 1.05 s between requests.
"""
import hashlib
import json
import os
import re
import sys
import time
import urllib.error
import urllib.request
from datetime import datetime, timezone

BASE = "/tmp/opencode/ak-research"
RAW = os.path.join(BASE, "raw")
LOG = os.path.join(BASE, "fetch_log.jsonl")
UA = ("Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 "
      "(KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")
MIN_GAP = 1.05
_last = 0.0
os.makedirs(RAW, exist_ok=True)


def slug(url, status, sha):
    path = re.sub(r"^[a-z]+://", "", url.split("?", 1)[0])
    path = re.sub(r"[^A-Za-z0-9._~-]+", "_", path).strip("_")[-80:]
    return f"{status}_{sha[:10]}_{path or 'root'}.html"


def fetch(url, name=None, show_headers=False):
    global _last
    gap = MIN_GAP - (time.monotonic() - _last)
    if gap > 0 and _last:
        time.sleep(gap)
    req = urllib.request.Request(url, headers={
        "User-Agent": UA,
        "Accept": "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
        "Accept-Language": "en-US,en;q=0.9",
    })
    status, ctype, body, headers, final = 0, "", b"", {}, url
    try:
        with urllib.request.urlopen(req, timeout=30) as r:
            status = r.status
            body = r.read()
            ctype = r.headers.get("Content-Type", "")
            headers = dict(r.headers.items())
            final = r.geturl()
    except urllib.error.HTTPError as e:
        status = e.code
        body = e.read()
        ctype = e.headers.get("Content-Type", "")
        headers = dict(e.headers.items())
        final = e.geturl()
    except Exception as e:  # transport error: log with status 0
        status = 0
        body = str(e).encode()
        ctype = "transport-error"
        headers = {}
    _last = time.monotonic()
    sha = hashlib.sha256(body).hexdigest()
    fname = name or slug(url, status, sha)
    path = os.path.join(RAW, fname)
    with open(path, "wb") as f:
        f.write(body)
    rec = {"url": url, "final_url": final, "status": status, "bytes": len(body),
           "sha256": sha, "content_type": ctype,
           "fetched_at": datetime.now(timezone.utc).isoformat(timespec="seconds"),
           "file": fname, "headers": headers}
    with open(LOG, "a") as f:
        f.write(json.dumps(rec) + "\n")
    print(f"{status} {len(body):>8} {sha[:10]} {url}" + (f" -> {final}" if final != url else ""))
    if show_headers:
        for k, v in headers.items():
            print(f"    {k}: {v}")
    return rec


if __name__ == "__main__":
    args = sys.argv[1:]
    show_headers = "--headers" in args
    args = [a for a in args if a != "--headers"]
    name = None
    if "--name" in args:
        i = args.index("--name")
        name = args[i + 1]
        del args[i:i + 2]
    for u in args:
        fetch(u, name=name if len(args) == 1 else None, show_headers=show_headers)
