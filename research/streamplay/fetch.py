"""Rate-limited, fully logged fetch helper for the Streamplay research.

Pure stdlib. Every request is appended to research/streamplay/raw/fetch_log.jsonl
as one JSON object: {ts,url,status,bytes,sha256,content_type,note}.

Usage:
    python3 research/streamplay/fetch.py <url> <outfile> [note] [--header 'K: V'] ...
"""
from __future__ import annotations

import hashlib
import json
import os
import sys
import time
import urllib.error
import urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
RAW = os.path.join(HERE, "raw")
LOG = os.path.join(RAW, "fetch_log.jsonl")
STATE = os.path.join(RAW, ".last_request")
MIN_INTERVAL = 1.6  # seconds between requests, hard floor

UA = (
    "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 "
    "(KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"
)


def wait_slot() -> None:
    os.makedirs(RAW, exist_ok=True)
    try:
        with open(STATE, "r", encoding="utf-8") as fh:
            last = float(fh.read().strip())
    except (OSError, ValueError):
        last = 0.0
    delta = time.time() - last
    if delta < MIN_INTERVAL:
        time.sleep(MIN_INTERVAL - delta)


def log(url: str, status: int, body: bytes, content_type: str, note: str) -> None:
    os.makedirs(RAW, exist_ok=True)
    rec = {
        "ts": time.strftime("%Y-%m-%dT%H:%M:%S%z"),
        "url": url,
        "status": status,
        "bytes": len(body),
        "sha256": hashlib.sha256(body).hexdigest(),
        "content_type": content_type,
        "note": note,
    }
    with open(LOG, "a", encoding="utf-8") as fh:
        fh.write(json.dumps(rec, ensure_ascii=False) + "\n")
    with open(STATE, "w", encoding="utf-8") as fh:
        fh.write(str(time.time()))


def fetch(url: str, headers: dict[str, str] | None = None,
          timeout: int = 25) -> tuple[int, bytes, dict[str, str]]:
    wait_slot()
    hdrs = {
        "User-Agent": UA,
        "Accept": "*/*",
        "Accept-Language": "en-US,en;q=0.9",
    }
    hdrs.update(headers or {})
    req = urllib.request.Request(url, headers=hdrs)
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            body = resp.read()
            return resp.status, body, dict(resp.headers.items())
    except urllib.error.HTTPError as exc:
        body = exc.read()
        return exc.code, body, dict(exc.headers.items())


def main(argv: list[str]) -> int:
    args = list(argv)
    headers: dict[str, str] = {}
    out = ""
    note = ""
    if "--header" in args:
        i = args.index("--header")
        # collect trailing --header pairs
        while "--header" in args:
            i = args.index("--header")
            if i + 1 >= len(args):
                break
            key, sep, val = args[i + 1].partition(":")
            if sep:
                headers[key.strip()] = val.strip()
            del args[i:i + 2]
    positional = [a for a in args if not a.startswith("--")]
    if len(positional) < 1:
        print("usage: fetch.py <url> [outfile] [note] [--header 'K: V']", file=sys.stderr)
        return 2
    url = positional[0]
    out = positional[1] if len(positional) > 1 else ""
    note = positional[2] if len(positional) > 2 else ""
    status, body, resp_headers = fetch(url, headers)
    ctype = ""
    for k, v in resp_headers.items():
        if k.lower() == "content-type":
            ctype = v
            break
    log(url, status, body, ctype, note)
    if out:
        path = out if os.path.isabs(out) else os.path.join(HERE, out)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "wb") as fh:
            fh.write(body)
        with open(path + ".headers.json", "w", encoding="utf-8") as fh:
            json.dump({"status": status, "headers": resp_headers}, fh,
                      indent=2, ensure_ascii=False)
    print(f"status={status} bytes={len(body)} type={ctype}")
    print(f"sha256={hashlib.sha256(body).hexdigest()}")
    if status != 200:
        print("BODY-SNIPPET:", body[:1200].decode("utf-8", errors="replace"))
    return 0 if status == 200 else 1


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
