#!/usr/bin/env node
/* Zero-dependency CDP helper: load a page, then run a JS expression and print it.
 *   node cdp_eval.js <url> <js-expression> [waitMs]
 */
const [, , pageUrl, expr, waitArg] = process.argv;
const waitMs = Number(waitArg || 15000);

const httpJson = async (p) => (await fetch(`http://127.0.0.1:9222${p}`)).json();
const connect = (url) =>
  new Promise((res, rej) => {
    const ws = new WebSocket(url);
    ws.onopen = () => res(ws);
    ws.onerror = (e) => rej(new Error(String(e.message)));
  });

(async () => {
  const version = await httpJson('/json/version');
  const browser = await connect(version.webSocketDebuggerUrl);
  let nextId = 1;
  const pending = new Map();
  const send = (method, params = {}, sessionId) => {
    const id = nextId++;
    const msg = { id, method, params };
    if (sessionId) msg.sessionId = sessionId;
    browser.send(JSON.stringify(msg));
    return new Promise((r) => pending.set(id, r));
  };
  browser.onmessage = (e) => {
    const m = JSON.parse(e.data);
    if (m.id && pending.has(m.id)) {
      pending.get(m.id)(m.result);
      pending.delete(m.id);
    }
  };
  const { targetId } = await send('Target.createTarget', { url: 'about:blank' });
  const { sessionId } = await send('Target.attachToTarget', { targetId, flatten: true });
  await send('Page.enable', {}, sessionId);
  await send('Runtime.enable', {}, sessionId);
  await send('Page.navigate', { url: pageUrl }, sessionId);
  await new Promise((r) => setTimeout(r, waitMs));
  const res = await send('Runtime.evaluate', { expression: expr, returnByValue: true, awaitPromise: true }, sessionId);
  console.log(JSON.stringify(res?.result?.value ?? res?.result ?? res, null, 2));
  await send('Target.closeTarget', { targetId });
  browser.close();
  process.exit(0);
})().catch((e) => {
  console.error(e);
  process.exit(1);
});
