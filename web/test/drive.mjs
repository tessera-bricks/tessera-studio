// Drives headless Chrome through the DevTools protocol, with no dependency (Node 22+ has WebSocket).
//
//   node web/test/drive.mjs <url> <script.json> <out-prefix>
//
// The script is a JSON list of steps:
//   {"wait": ms}  {"click": [x, y]}  {"drag": [x0, y0, x1, y1]}  {"rightdrag": [x0, y0, x1, y1]}
//   {"key": "z", "ctrl": true}  {"down": "Control", "mods": 2}  {"up": "Control"}  {"type": "text"}  {"wheel": [x, y, deltaY]}
//   {"size": [width, height], "scale": 2}  {"shot": "name"}  {"title": true}  {"eval": "js expression"}
// Coordinates are CSS pixels of a 1400x850 window. Screenshots go to <out-prefix>-<name>.png.
import { spawn } from 'node:child_process';
import { readFileSync, writeFileSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const [url, scriptFile, prefix] = process.argv.slice(2);
const steps = JSON.parse(readFileSync(scriptFile, 'utf8'));
const CHROME = '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const port = 9300 + Math.floor(Math.random() * 500);
const profile = mkdtempSync(join(tmpdir(), 'tessera-chrome-'));
const chrome = spawn(CHROME, ['--headless=new', `--remote-debugging-port=${port}`, `--user-data-dir=${profile}`,
  '--window-size=1400,850', '--no-first-run', '--no-default-browser-check', 'about:blank'], { stdio: 'ignore' });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const finish = (code) => { chrome.kill(); process.exit(code); };
setTimeout(() => { console.error('timeout'); finish(2); }, Number(process.env.DRIVE_TIMEOUT ?? 45000));

let target;
for (let i = 0; i < 50 && !target; i++) {
  try { target = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find((t) => t.type === 'page'); } catch { await sleep(200); }
}
if (!target) { console.error('Chrome did not start'); finish(1); }

const ws = new WebSocket(target.webSocketDebuggerUrl);
await new Promise((r) => (ws.onopen = r));
let id = 0; const pending = new Map(); const logs = [];
ws.onmessage = (m) => {
  const d = JSON.parse(m.data);
  if (d.id && pending.has(d.id)) { pending.get(d.id)(d); pending.delete(d.id); }
  else if (d.method === 'Runtime.consoleAPICalled') { const l = `${d.params.type}: ${d.params.args.map((a) => a.value ?? a.description ?? '').join(' ')}`; logs.push(l); console.log('console>', l); }
  else if (d.method === 'Runtime.exceptionThrown') { const l = `exception: ${d.params.exceptionDetails.exception?.description ?? d.params.exceptionDetails.text}`; logs.push(l); console.log('console>', l); }
};
const send = (method, params = {}, limit = 15000) => new Promise((r) => {
  const i = ++id; pending.set(i, r); ws.send(JSON.stringify({ id: i, method, params }));
  // A page stuck in a loop never answers: say which command it was instead of waiting forever.
  setTimeout(() => { if (pending.delete(i)) { console.log(`no answer to ${method} after ${limit} ms: the page is not responding`); finish(3); } }, limit);
});
await send('Runtime.enable'); await send('Page.enable');
await send('Emulation.setDeviceMetricsOverride', { width: 1400, height: 850, deviceScaleFactor: 1, mobile: false });
await send('Page.navigate', { url });

const mouse = (type, x, y, extra = {}) => send('Input.dispatchMouseEvent', { type, x, y, button: 'left', buttons: 1, clickCount: 1, ...extra });
for (const s of steps) {
  if (s.wait) await sleep(s.wait);
  else if (s.click) { const [x, y] = s.click; await mouse('mouseMoved', x, y, { buttons: 0 }); await sleep(60); await mouse('mousePressed', x, y); await sleep(60); await mouse('mouseReleased', x, y, { buttons: 0 }); await sleep(250); }
  else if (s.drag || s.rightdrag) {
    const [x0, y0, x1, y1] = s.drag ?? s.rightdrag; const b = s.drag ? { button: 'left', buttons: 1 } : { button: 'right', buttons: 2 };
    await mouse('mouseMoved', x0, y0, { buttons: 0 }); await sleep(60); await mouse('mousePressed', x0, y0, b);
    for (let i = 1; i <= 12; i++) { await sleep(25); await mouse('mouseMoved', x0 + ((x1 - x0) * i) / 12, y0 + ((y1 - y0) * i) / 12, b); }
    await sleep(60); await mouse('mouseReleased', x1, y1, { ...b, buttons: 0 }); await sleep(300);
  }
  else if (s.key) {
    const mods = (s.ctrl ? 2 : 0) | (s.shift ? 8 : 0) | (s.meta ? 4 : 0);
    const text = s.ctrl || s.meta ? undefined : s.key;
    await send('Input.dispatchKeyEvent', { type: 'keyDown', key: s.key, code: s.code ?? `Key${s.key.toUpperCase()}`, modifiers: mods, text });
    await send('Input.dispatchKeyEvent', { type: 'keyUp', key: s.key, code: s.code ?? `Key${s.key.toUpperCase()}`, modifiers: mods }); await sleep(300);
  }
  else if (s.down) { await send('Input.dispatchKeyEvent', { type: 'rawKeyDown', key: s.down, code: s.down + 'Left', modifiers: s.mods ?? 0 }); await sleep(100); }
  else if (s.up) { await send('Input.dispatchKeyEvent', { type: 'keyUp', key: s.up, code: s.up + 'Left', modifiers: 0 }); await sleep(100); }
  else if (s.type) { await send('Input.insertText', { text: s.type }); await sleep(300); }
  else if (s.wheel) { const [x, y, dy] = s.wheel; await send('Input.dispatchMouseEvent', { type: 'mouseWheel', x, y, deltaX: 0, deltaY: dy }); await sleep(300); }
  else if (s.size) { const [width, height] = s.size; await send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: s.scale ?? 1, mobile: false }); }
  else if (s.shot) { const r = await send('Page.captureScreenshot', { format: 'png' }); writeFileSync(`${prefix}-${s.shot}.png`, Buffer.from(r.result.data, 'base64')); }
  else if (s.title) { const r = await send('Runtime.evaluate', { expression: 'document.title' }); console.log('title:', r.result.result.value); }
  else if (s.eval) { const r = await send('Runtime.evaluate', { expression: s.eval, awaitPromise: true }); console.log('eval:', JSON.stringify(r.result.result.value ?? r.result.result.description)); }
}
finish(0);
