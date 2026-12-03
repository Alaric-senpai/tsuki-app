#!/usr/bin/env python3
"""Detailed per-page extraction: series / episode structure, no network."""
import base64, html, json, os, re, sys
BASE = "/tmp/opencode/ak-research"
RAW = os.path.join(BASE, "raw")
logs = [json.loads(l) for l in open(os.path.join(BASE, "fetch_log.jsonl"))]


def body(urlpart):
    for r in logs:
        if urlpart in r["url"] and r["status"] == 200:
            return open(os.path.join(RAW, r["file"]), encoding="utf-8", errors="replace").read(), r
    raise SystemExit("no capture: " + urlpart)


def norm(s):
    return re.sub(r"\s+", " ", re.sub(r"<[^>]+>", " ", s)).strip()


def series(urlpart):
    h, r = body(urlpart)
    print("### SERIES", r["url"], r["bytes"], "b")
    print("canonical:", re.findall(r'(?is)<link[^>]*rel="canonical"[^>]*>', h)[:1])
    print("title:", norm(re.search(r'(?is)<h1 class="entry-title"[^>]*>(.*?)</h1>', h).group(1)))
    spe = re.search(r'(?is)<div\s+class="spe"[^>]*>(.*?)</div>', h)
    print("spe keys:", [a.strip() for a, b in re.findall(r'(?is)<b>([^<]+):</b>', spe.group(1))])
    m = re.search(r'(?is)<div\s+class="eplister"[^>]*>(.*?)</ul>', h)
    blk = m.group(1) if m else ""
    rows = re.findall(r'(?is)<li\b[^>]*>\s*<a\s+href="([^"]+)"[^>]*>(.*?)</a>', blk)
    print("eplister rows:", len(rows))
    print("first row verbatim:", re.sub(r"\s+", " ", rows[0][1])[:600] if rows else None)
    nums = [norm(re.search(r'(?is)<div class="epl-num"[^>]*>(.*?)</div>', b).group(1))
            if re.search(r'(?is)<div class="epl-num"[^>]*>(.*?)</div>', b) else "" for _, b in rows]
    print("first/last nums:", nums[:5], nums[-5:])
    print("pagination inside eplister:", bool(re.search(r'(?i)(?:next|page-numbers|pagg)', blk)))
    print("pagination in page:", re.findall(r'(?is)<a[^>]*(?:class="r"|page-numbers|rel="next")[^>]*>.{0,80}?</a>', h)[:4])
    print("episode-count metadata:", re.findall(r'(?is)<span><b>Episodes:</b>(.*?)</span>', h)[:2])
    print("related blocks:", re.findall(r'(?is)<div class="(related[^"]*|recommend[^"]*|besides[^"]*)"', h)[:8])
    print("prev/next_episode links:", re.findall(r'(?is)<a[^>]*(?:class="[^"]*(?:prev|next)[^"]*"|rel="(?:prev|next)")[^>]*>[^<]{0,60}</a>', h)[:6])
    print("script ld+json count:", len(re.findall(r'<script[^>]*application/ld\+json', h)))
    print("inline scripts mentioning episode ids:", [re.sub(r"\s+", " ", x)[:200] for x in re.findall(r'(?is)<script(?![^>]*src=)[^>]*>([^<]{0,2000}?(?:episodes?|watch|player)[^<]{0,2000})</script>', h)[:5]])
    print("ts_config:", re.sub(r"\s+", " ", (re.search(r'const ts_config = (\{.*?\});', h) or [None, ""])[1])[:600])


def episode(urlpart):
    h, r = body(urlpart)
    print("\n### EPISODE", r["url"], r["bytes"], "b")
    print("canonical:", re.findall(r'(?is)<link[^>]*rel="canonical"[^>]*>', h)[:1])
    print("title:", norm((re.search(r'(?is)<h1 class="entry-title"[^>]*>(.*?)</h1>', h) or [None, ""])[1])[:160])
    print("meta episodeNumber:", re.findall(r'(?is)<meta[^>]*itemprop="episodeNumber"[^>]*>', h)[:3])
    print("breadcrumbs:", norm((re.search(r'(?is)<div class="breadcrumb"[^>]*>(.*?)</div>', h) or [None, ""])[1])[:300])
    print("prev/next:", re.findall(r'(?is)<a[^>]*(?:class="[^"]*(?:prev|next)[^"]*"|rel="(?:prev|next)")[^>]*>[^<]{0,80}</a>', h)[:8])
    sel = re.search(r'(?is)<select[^>]*class="mirror"[^>]*>(.*?)</select>', h)
    print("select attrs:", re.sub(r"\s+", " ", (re.search(r'(?is)<select[^>]*class="mirror"[^>]*>', h) or [None, ""])[0])[:300])
    opts = re.findall(r'(?is)<option\s+value="([^"]*)"([^>]*)>(.*?)</option>', sel.group(1)) if sel else []
    print("options:", len(opts))
    for v, attrs, label in opts:
        val = html.unescape(v).strip()
        pad = "=" * (-len(val) % 4)
        try:
            dec = base64.b64decode(val + pad).decode("utf-8", "replace")
        except Exception as e:
            dec = f"<decode error: {e}>"
        srcs = re.findall(r'(?is)\b(?:src|data-src|data-litespeed-src)\s*=\s*["\']([^"\']+)', dec)
        print(f"  idx={re.search(r'data-index=\"(\d+)\"', attrs).group(1) if 'data-index' in attrs else '-'} label={norm(label)[:45]!r} pad={'yes' if val.endswith('=') else 'no'} len={len(val)} srcs={srcs}")
        print("    decoded head:", re.sub(r"\s+", " ", dec)[:180])
    print("literal iframes:", [re.sub(r"\s+", " ", x)[:300] for x in re.findall(r'(?is)<iframe\b[^>]*>', h)][:8])
    print("download blocks:", re.findall(r'(?is)<div[^>]*class="[^"]*(?:mctnx|soraurlx|iconx|episodedl)[^"]*"[^>]*>.{0,900}', h)[:2])
    print("download hrefs:", re.findall(r'(?is)<a[^>]*href="(https?://[^"]+)"[^>]*>(?:<[^>]+>\s*)*(?:Click here|Download|Watch)[^<]{0,60}', h)[:8])
    print("data-* attrs:", re.findall(r'(?is)\b(data-[a-z-]+)\s*=\s*"([^"]{0,120})"', h)[:12])
    print("base64 option payloads:", len(re.findall(r'(?is)<option[^>]*value="[A-Za-z0-9+/=]{40,}"', h)))
    print("json ld scripts:", [re.sub(r"\s+", " ", x)[:300] for x in re.findall(r'(?is)<script type="application/ld\+json"[^>]*>(.*?)</script>', h)[:2]])
    print("wp api link:", re.findall(r'(?is)<link[^>]*rel="https://api\.w\.org/"[^>]*>', h)[:1])


if __name__ == "__main__":
    fn, arg = sys.argv[1], sys.argv[2]
    (series if fn == "series" else episode)(arg)
