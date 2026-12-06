#!/usr/bin/env python3
"""Rate-limited, logged HTTP fetcher for animecube.live research (stdlib only).

Usage:
  python3 fetch.py URL [URL ...]
  python3 fetch.py --headers URL
  python3 fetch.py --name NAME URL
  python3 fetch.py --post JSON URL          # POST body (method=POST)
  python3 fetch.py --referer REF URL        # attach a Referer header
  python3 fetch.py --raw URL                # save body as-is, no slug suffix

Every body is saved under raw/ (status + sha256 prefix + slug). One JSON line
per request is appended to fetch_log.jsonl. At least 1.05 s between requests.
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

BASE = os.environ.get("AC_RESEARCH_DIR", os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "evidence"))
RAW = os.path.join(BASE, "raw")
LOG = os.path.join(BASE, "fetch_log.jsonl")
UA = ("Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 "
      "(KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")
MIN_GAP = 1.05
_last = 0.0
os.makedirs(RAW, exist_ok=True)


def slug(url, status, sha, ctype):
    ext = ".html"
    if "json" in ctype:
        ext = ".json"
    elif "javascript" in ctype:
        ext = ".js"
    elif "css" in ctype:
        ext = ".css"
    path = re.sub(r"^[a-z]+://", "", url.split("?", 1)[0])
    path = re.sub(r"[^A-Za-z0-9._~-]+", "_", path).strip("_")[-80:]
    return f"{status}_{sha[:10]}_{path or 'root'}{ext}"


def fetch(url, name=None, show_headers=False, post_body=None, referer=None, extra_headers=None):
    global _last
    gap = MIN_GAP - (time.monotonic() - _last)
    if gap > 0 and _last:
        time.sleep(gap)
    headers = {
        "User-Agent": UA,
        "Accept": "application/json, text/html;q=0.9, */*;q=0.8",
        "Accept-Language": "en-US,en;q=0.9",
    }
    if referer:
        headers["Referer"] = referer
    for h in extra_headers or []:
        k, _, v = h.partition(":")
        headers[k.strip()] = v.strip()
    data = None
    if post_body is not None:
        data = post_body.encode()
        headers["Content-Type"] = "application/json"
    req = urllib.request.Request(url, headers=headers, data=data,
                                 method="POST" if data else "GET")
    status, ctype, body, resp_headers, final = 0, "", b"", {}, url
    try:
        with urllib.request.urlopen(req, timeout=30) as r:
            status = r.status
            body = r.read()
            ctype = r.headers.get("Content-Type", "")
            resp_headers = dict(r.headers.items())
            final = r.geturl()
    except urllib.error.HTTPError as e:
        status = e.code
        body = e.read()
        ctype = e.headers.get("Content-Type", "")
        resp_headers = dict(e.headers.items())
        final = e.geturl()
    except Exception as e:
        status = 0
        body = str(e).encode()
        ctype = "transport-error"
    _last = time.monotonic()
    sha = hashlib.sha256(body).hexdigest()
    fname = name or slug(url, status, sha, ctype)
    with open(os.path.join(RAW, fname), "wb") as f:
        f.write(body)
    rec = {"url": url, "method": "POST" if data else "GET", "final_url": final,
           "status": status, "bytes": len(body), "sha256": sha,
           "content_type": ctype,
           "fetched_at": datetime.now(timezone.utc).isoformat(timespec="seconds"),
           "file": fname, "headers": resp_headers}
    with open(LOG, "a") as f:
        f.write(json.dumps(rec) + "\n")
    print(f"{status} {len(body):>8} {sha[:10]} {url}" + (f" -> {final}" if final != url else ""))
    if show_headers:
        for k, v in resp_headers.items():
            print(f"    {k}: {v}")
    return rec


if __name__ == "__main__":
    args = sys.argv[1:]
    show_headers = "--headers" in args
    args = [a for a in args if a != "--headers"]
    name = post = referer = None
    extra_headers = []
    for flag, keys in (("--name", ("name",)), ("--post", ("post",)), ("--referer", ("referer",)), ("--header", ("header",))):
        while flag in args:
            i = args.index(flag)
            val = args[i + 1]
            del args[i:i + 2]
            if flag == "--name":
                name = val
            elif flag == "--post":
                post = val
            elif flag == "--referer":
                referer = val
            else:
                extra_headers.append(val)
    for i, u in enumerate(args):
        fetch(u, name=name if len(args) == 1 else None, show_headers=show_headers,
              post_body=post, referer=referer, extra_headers=extra_headers)
