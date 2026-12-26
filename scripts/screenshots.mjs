// Takes the README's screenshots from the real app, using only the made-up mailbox.
//
//   npx tauri build --debug --no-bundle
//   node scripts/screenshots.mjs
//
// Windows only: it drives the app through WebView2's debugging port. Raw pictures land in
// docs/images/raw; scripts/frame.py turns them into the ones the README shows.
import { spawn } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const root = join(import.meta.dirname, '..');
const out = join(root, 'docs', 'images', 'raw');
const data = mkdtempSync(join(tmpdir(), 'maily-shots-'));
mkdirSync(out, { recursive: true });

const app = spawn(join(root, 'src-tauri', 'target', 'debug', 'maily.exe'), {
  stdio: 'ignore',
  env: { ...process.env, MAILY_DATA: data, MAILY_DEMO: '1', WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=0' },
});
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

let page;
for (let i = 0; i < 120 && !page; i++) {
  await sleep(250);
  try {
    const port = readFileSync(join(data, 'ui', 'EBWebView', 'DevToolsActivePort'), 'utf8').split('\n')[0];
    page = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find((p) => p.type === 'page' && /tauri/.test(p.url));
  } catch { /* not up yet */ }
}
if (!page) throw new Error('Maily did not start');
const socket = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((r, j) => { socket.onopen = r; socket.onerror = j; });
let next = 0;
const waiting = new Map();
socket.onmessage = (m) => { const d = JSON.parse(m.data); waiting.get(d.id)?.(d); waiting.delete(d.id); };
const send = (method, params = {}) => new Promise((r) => { waiting.set(++next, r); socket.send(JSON.stringify({ id: next, method, params })); });
const js = async (expression) => {
  const { result } = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true, userGesture: true });
  if (result.exceptionDetails) throw new Error(result.exceptionDetails.exception?.description ?? expression);
  return result.result.value;
};
const size = (width, height) => send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 2, mobile: false });
const click = async (text, scope = '') => {
  const found = await js(`(()=>{const t=${JSON.stringify(text)};const b=[...document.querySelectorAll('${scope} button')].find(b=>b.textContent.trim()===t||b.getAttribute('aria-label')===t||b.title===t);b?.click();return !!b})()`);
  if (!found) throw new Error(`No button "${text}"`);
  await sleep(450);
};
const mail = async (text) => { await js(`[...document.querySelectorAll('.row .read')].find(b=>b.textContent.includes(${JSON.stringify(text)})).click()`); await sleep(1300); };
const type = (where, value) => js(`(()=>{const e=document.querySelector(${JSON.stringify(where)});e.focus();e.value=${JSON.stringify(value)};e.dispatchEvent(new Event('input',{bubbles:true}))})()`);
const shot = async (name) => {
  await js(`document.querySelectorAll('.toast .x').forEach(b=>b.click())`);
  await send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 640, y: 3 });
  await sleep(350);
  const { result } = await send('Page.captureScreenshot', { format: 'png' });
  writeFileSync(join(out, `${name}.png`), Buffer.from(result.data, 'base64'));
  console.log(name);
};
const look = async (theme, tint) => { await click('Settings'); await click(theme); await click('Painted hills'); await click(tint); };

try {
  for (let i = 0; i < 80 && !(await js(`!!document.querySelector('nav')`)); i++) await sleep(200);
  await size(1280, 800);
  await sleep(1000);

  for (const theme of ['Light', 'Dark']) {
    await look(theme, 'Dusk');
    await click('Today');
    await sleep(700);
    await shot(`today-${theme.toLowerCase()}`);
  }

  await click('Inbox');
  await mail('Mona');
  await shot('read');
  await js(`document.querySelector('.why .link').click()`);
  await shot('sort');
  await js(`document.querySelector('.why .link').click()`);
  await click('Snooze');
  await shot('snooze');
  await click('Snooze');
  await mail('Noor');
  await js(`document.querySelector('.album').scrollIntoView({block:'center'})`);
  await shot('pictures');
  await mail('ليلى');
  await shot('arabic');

  await click('Clear out');
  await mail('Lumen');
  await shot('clear-out');

  await type('#search', 'house');
  await sleep(900);
  await mail('Noor');
  await shot('search');
  await click('Clear search');

  await click('New email');
  await type('#c-subject', 'Floor plan for tomorrow');
  await type('.sheet textarea', 'Hi Sami,\n\nHere is the updated floor plan for the review. The east stairs moved, and the entrance is wider now.\n\nSee you at 11.');
  await type('#c-to', '"Sami Haddad" <sami.haddad@northquay.example>');
  await js(`document.querySelector('.sheet textarea').focus()`);
  await sleep(500);
  await shot('write');
  await js(`(()=>{const e=document.querySelector('#c-to');e.value='';e.dispatchEvent(new Event('input',{bubbles:true}))})()`);
  await click('Delete draft');

  await click('Meetings');
  await click('Schedule');
  await type('form .field', 'Quayside kick-off');
  await type('form .wide input[placeholder^="Email"]', 'mona@northquay.example, sami.haddad@northquay.example');
  await shot('meetings');

  await click('Settings');
  await click('Add Gmail');
  await type('.box .field', 'you@gmail.com');
  await shot('accounts');
  await click('Done');
  await js(`document.querySelector('.tints').scrollIntoView({block:'center'})`);
  await shot('glass');

  for (const [theme, tint] of [['Dark', 'Green'], ['Light', 'Blue'], ['Dark', 'Violet'], ['Light', 'Red']]) {
    await look(theme, tint);
    await click('Today');
    await sleep(500);
    await shot(`tint-${tint.toLowerCase()}`);
  }

  await look('Dark', 'Dusk');
  await size(620, 800);
  await click('Inbox');
  await shot('narrow-list');
  await mail('Mona');
  await shot('narrow-mail');
} finally {
  socket.close();
  app.kill();
}
