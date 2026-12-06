#!/usr/bin/env node
/*
 * Zero-dependency Chrome DevTools Protocol capture.
 *
 * Launches nothing itself: point it at an already-running Chrome
 * (--remote-debugging-port) and it records every network request/response
 * while a page loads. Used to see the animecube.live playback handshake,
 * which is assembled client-side and invisible in static chunks.
 *
 *   node cdp_capture.js <page-url> <out.json> [waitMs] [clickSelector]
 */
const fs = require('node:fs');

const [, , pageUrl, outPath, waitArg, clickSelector] = process.argv;
const waitMs = Number(waitArg || 20000);

async function httpJson(path) {
  const res = await fetch(`http://127.0.0.1:9222${path}`);
  return res.json();
}

function connect(url) {
  return new Promise((resolve, reject) => {
    const ws = new WebSocket(url);
    ws.onopen = () => resolve(ws);
    ws.onerror = (e) => reject(new Error('ws error ' + e.message));
  });
}

(async () => {
  const version = await httpJson('/json/version');
  const browser = await connect(version.webSocketDebuggerUrl);

  let nextId = 1;
  const pending = new Map();
  const events = [];
  const subs = [];

  const send = (method, params = {}, sessionId) => {
    const id = nextId++;
    const msg = { id, method, params };
    if (sessionId) msg.sessionId = sessionId;
    browser.send(JSON.stringify(msg));
    return new Promise((resolve) => pending.set(id, resolve));
  };

  browser.onmessage = (e) => {
    const msg = JSON.parse(e.data);
    if (msg.id && pending.has(msg.id)) {
      pending.get(msg.id)(msg.result);
      pending.delete(msg.id);
      return;
    }
    // distribute events to subscribers by session
    for (const s of subs) s(msg);
  };

  const { targetId } = await send('Target.createTarget', { url: 'about:blank' });
  const { sessionId } = await send('Target.attachToTarget', { targetId, flatten: true });

  const requests = new Map();
  subs.push((msg) => {
    if (msg.sessionId !== sessionId) return;
    const { method, params } = msg;
    if (method === 'Network.requestWillBeSent') {
      requests.set(params.requestId, {
        url: params.request.url,
        method: params.request.method,
        headers: params.request.headers,
        postData: params.request.postData,
        type: params.type,
        ts: params.timestamp,
        status: null,
        mime: null,
        size: 0,
        responseHeaders: null,
      });
    } else if (method === 'Network.responseReceived') {
      const r = requests.get(params.requestId);
      if (r) {
        r.status = params.response.status;
        r.mime = params.response.mimeType;
        r.responseHeaders = params.response.headers;
      }
    } else if (method === 'Network.loadingFinished') {
      const r = requests.get(params.requestId);
      if (r) r.size = params.encodedDataLength;
    } else if (method === 'Network.loadingFailed') {
      events.push({ failed: true, requestId: params.requestId, error: params.errorText });
    } else if (method === 'Runtime.consoleAPICalled') {
      const text = params.args.map((a) => a.value ?? a.description ?? a.type).join(' ');
      events.push({ console: params.type, text });
    } else if (method === 'Network.webSocketFrameSent' || method === 'Network.webSocketFrameReceived') {
      events.push({ [method.endsWith('Sent') ? 'ws_sent' : 'ws_recv']: params.response.payloadData });
    }
  });

  await send('Network.enable', { maxTotalBufferSize: 20000000 }, sessionId);
  await send('Runtime.enable', {}, sessionId);
  await send('Page.enable', {}, sessionId);
  await send(
    'Emulation.setUserAgentOverride',
    {
      userAgent:
        'Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36',
      acceptLanguage: 'en-US,en;q=0.9',
      platform: 'Linux x86_64',
    },
    sessionId,
  );

  await send('Page.navigate', { url: pageUrl }, sessionId);
  await new Promise((r) => setTimeout(r, waitMs));

  if (clickSelector) {
    await send(
      'Runtime.evaluate',
      { expression: `(() => { const el = document.querySelector(${JSON.stringify(clickSelector)}); if (el) { el.click(); return 'clicked'; } return 'missing'; })()`, returnByValue: true },
      sessionId,
    );
    await new Promise((r) => setTimeout(r, 12000));
  }

  // Grab video element state + any player globals.
  const probe = await send(
    'Runtime.evaluate',
    {
      expression: `(() => {
        const v = [...document.querySelectorAll('video')].map(v => ({ src: v.currentSrc || v.src, t: v.currentTime, d: v.duration, rs: v.readyState }));
        return JSON.stringify({ videos: v, title: document.title, url: location.href });
      })()`,
      returnByValue: true,
    },
    sessionId,
  );

  const out = {
    pageUrl,
    capturedAt: new Date().toISOString(),
    probe: probe?.result?.value ?? null,
    requests: [...requests.values()],
    events,
  };
  fs.writeFileSync(outPath, JSON.stringify(out, null, 2));
  console.log(`wrote ${outPath}: ${out.requests.length} requests, ${out.events.length} events`);
  console.log('probe:', out.probe);
  await send('Target.closeTarget', { targetId });
  browser.close();
  process.exit(0);
})().catch((e) => {
  console.error(e);
  process.exit(1);
});
