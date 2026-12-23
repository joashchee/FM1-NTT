// The app's own thread: loads the module, keeps its files in the browser's storage, turns its loop and feeds the sound. The page (app.js) only shows
// pictures, plays sound and passes input on. Messages in: { t: 'key' | 'button' | ... }; out: { t: 'picture' | 'status' | 'error' | ... }.
import { startHost, APP_DIR, SHARE_DIR } from './host.js';

const FRAMES = 512, RATE = 44100;
let host = null, info = null, audioPort = null, shared = null;
let queued = 0, target = 1536, lastWall = 0, lastTurn = 0, lastInput = 0, lastStatus = '', timer = 0, dead = false;
const early = [];                                    // messages that came before the app was up
const send = (m, transfer) => postMessage(m, transfer ?? []);

/* ---- the browser's storage: one record a file, written once when the app has finished it ---- */
let db = null, storageNote = '';
const pending = new Map();                           // path -> 'put' | 'delete'
let writing = false;
function openDb() {
  return new Promise((ok, no) => {
    const r = indexedDB.open('fm1ntt', 1);
    r.onupgradeneeded = () => r.result.createObjectStore('files');
    r.onsuccess = () => ok(r.result);
    r.onerror = r.onblocked = () => no(r.error ?? new Error('blocked'));
  });
}
function readAll() {
  return new Promise((ok, no) => {
    const files = [], c = db.transaction('files').objectStore('files').openCursor();
    c.onsuccess = () => { const v = c.result; if (!v) return ok(files); files.push({ path: v.key, bytes: v.value.bytes, mtime: v.value.mtime }); v.continue(); };
    c.onerror = () => no(c.error);
  });
}
function keep(path, what) { pending.set(path, what); setTimeout(flush, 0); }
async function flush() {
  if (writing || !db || !host) return;
  writing = true;
  while (pending.size) {
    const batch = [...pending];
    pending.clear();
    try {
      await new Promise((ok, no) => {
        const t = db.transaction('files', 'readwrite'), s = t.objectStore('files');
        for (const [path, what] of batch) {
          const bytes = what === 'put' ? host.read(path) : null;
          if (bytes) s.put({ bytes, mtime: Date.now() / 1000 }, path); else s.delete(path);
        }
        t.oncomplete = ok;
        t.onerror = t.onabort = () => no(t.error);
      });
    } catch (e) {
      send({ t: 'error', title: 'A file could not be saved', text: `The browser refused it (${e?.name ?? 'unknown'}): its storage may be full. The file is still here until this page is closed: use Files to save it to your computer.` });
    }
  }
  writing = false;
  send({ t: 'kept' });
}

/* ---- the firmware that ships with the app: listed at once, fetched when idle or when opened ---- */
const shipped = new Map();                           // path in the app -> { url, sha256, size }
function parseManifest(tsv) {
  for (const line of tsv.trim().split('\n').slice(1)) {
    const [path, sha256, bytes] = line.split('\t');
    if (/^[\w./-]+$/.test(path) && !path.includes('..')) shipped.set(`${SHARE_DIR}/${path}`, { url: `firmware/${path}`, sha256, size: Number(bytes) });
  }
}
const right = (want, bytes) => bytes.length === want.size && host.engine.sha256(bytes) === want.sha256;
function need(path) {                                // the app opened one that is not here yet: a Worker may fetch and wait
  const want = shipped.get(path);
  if (!want) return null;
  try {
    const r = new XMLHttpRequest();
    r.open('GET', want.url, false);
    r.responseType = 'arraybuffer';
    r.send();
    const bytes = r.status === 200 ? new Uint8Array(r.response) : null;
    if (bytes && right(want, bytes)) { want.here = true; return bytes; }
  } catch { /* told below */ }
  send({ t: 'error', title: 'The firmware could not be fetched', text: 'Check the connection and open it again, or add a firmware file of your own.' });
  return null;
}
async function prefetch() {
  if (navigator.connection?.saveData) return;
  for (const [path, want] of shipped) {
    if (want.here || dead) continue;
    try {
      const r = await fetch(want.url);
      const bytes = r.ok ? new Uint8Array(await r.arrayBuffer()) : null;
      if (bytes && !want.here && right(want, bytes)) { host.put(path, bytes); want.here = true; }
    } catch { return; }                              // offline: it is asked for again when opened
  }
}

/* ---- start ---- */
async function start(d) {
  const appInfo = fetch('app-info.json'), manifest = fetch('firmware/MANIFEST.tsv');
  info = await (await ok(appInfo)).json();
  if (info.format !== 1 || !/^fm1ntt-app-[0-9a-f]{12}\.wasm$/.test(info.wasm)) throw new Error('app-info.json is not one this page reads.');
  const wasm = fetch(info.wasm);
  const files = [];
  try { db = await openDb(); files.push(...await readAll()); } catch { db = null; storageNote = 'This browser is not letting the page keep files. Save recordings and other files to your computer before you close it.'; }
  try {
    const r = await manifest;
    if (r.ok) { const bytes = new Uint8Array(await r.arrayBuffer()); parseManifest(new TextDecoder().decode(bytes)); files.push({ path: `${SHARE_DIR}/MANIFEST.tsv`, bytes }); }
  } catch { /* no shipped firmware: the person's own still work */ }
  const bytes = await readWithProgress(await ok(wasm), info.bytes);
  const digest = [...new Uint8Array(await crypto.subtle.digest('SHA-256', bytes))].map((b) => b.toString(16).padStart(2, '0')).join('');
  if (digest !== info.sha256) throw new Error('The program arrived damaged. Reload the page to fetch it again.');
  let space = null;
  try { const e = await navigator.storage.estimate(); space = { total: e.quota, free: Math.max(0, e.quota - e.usage) }; } catch { /* the default figure stands */ }
  const lock = self.crossOriginIsolated ? new Int32Array(new SharedArrayBuffer(8)) : null;
  host = await startHost(bytes, {
    hooks: {
      present: (rgba, view) => send({ t: 'picture', rgba: rgba.buffer, view }, [rgba.buffer]),
      saved: (p) => keep(p, 'put'), gone: (p) => keep(p, 'delete'), need,
      log: (s, err) => (err ? console.warn(s) : console.log(s)),
      ...(lock ? { sleep: (ms) => { Atomics.wait(lock, 0, 0, ms); }, cancel: () => Atomics.exchange(lock, 1, 0) === 1 } : {}),
    },
    env: { WEB_CORES: navigator.hardwareConcurrency ?? 1, WEB_BROWSER: d.browser, ...(d.reducedMotion ? { FM1NTT_REDUCED_MOTION: '1' } : {}) },
    files: files.filter((f) => f.path.startsWith(`${APP_DIR}/`) || f.path.startsWith(`${SHARE_DIR}/`)),
    stubs: [...shipped].map(([path, s]) => ({ path, size: s.size })),
    space,
  });
  send({ t: 'ready', version: host.engine.version, note: storageNote, shared: lock });
  shared = lock;
  for (const m of early.splice(0)) handle(m);
  lastWall = performance.now();
  tick();
  setTimeout(prefetch, 500);
}
async function ok(p) { const r = await p; if (!r.ok) throw new Error(`${new URL(r.url).pathname} could not be fetched (HTTP ${r.status}).`); return r; }
async function readWithProgress(r, total) {
  if (!r.body) return new Uint8Array(await r.arrayBuffer());
  const parts = [], reader = r.body.getReader();
  let n = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    parts.push(value); n += value.length;
    send({ t: 'progress', part: Math.min(1, n / total) });
  }
  const out = new Uint8Array(n);
  let at = 0;
  for (const p of parts) { out.set(p, at); at += p.length; }
  return out;
}

/* ---- the loop: sound first (it paces the machine), then a turn of the app about 60 times a second, 16 when nothing happens ---- */
function pump() {
  if (!audioPort) {                                  // no sound yet (a browser waits for a press): the clock takes the samples instead
    const now = performance.now();
    queued = Math.max(0, queued - ((now - lastWall) * RATE) / 1000);
    lastWall = now;
  }
  let made = 0;
  while (queued < target && made < 6) {
    const pcm = host.audio();
    if (!pcm) return made > 0;
    made++; queued += FRAMES;
    audioPort?.postMessage(pcm.buffer, [pcm.buffer]);
  }
  return true;
}
function tick() {
  clearTimeout(timer);
  if (dead) return;
  try {
    const live = pump(), now = performance.now();
    if (now - lastTurn >= (live || now - lastInput < 1000 ? 15 : 60)) {
      lastTurn = now;
      if (shared) Atomics.store(shared, 1, 0);          // an Escape from before this turn came as a key
      if (!host.turn()) { dead = true; send({ t: 'ended' }); audioPort?.postMessage('stop'); flush(); return; }
      const s = host.status, k = `${s.panel}\t${s.firmware}\t${s.run}\t${s.message}`;
      if (k !== lastStatus) { lastStatus = k; send({ t: 'status', ...s }); }
      if (live) pump();
    }
    timer = setTimeout(tick, live ? 4 : now - lastInput < 1000 ? 8 : 60);
  } catch (e) { crashed(e); }
}
function crashed(e) {
  dead = true;
  console.error(e);
  audioPort?.postMessage('stop');
  send({ t: 'crashed', text: e?.message ?? String(e) });
}

function handle(d) {
  if (dead) return;
  lastInput = performance.now();
  switch (d.t) {
    case 'key': host.key(d.sym, d.down, d.repeat); break;
    case 'button': host.button(d.b, d.down); break;
    case 'axis': host.axis(d.i, d.v); break;
    case 'pad': host.pad(d.name); break;
    case 'matrix': host.matrix(d.id, d.down); break;
    case 'encoder': host.encoder(d.i, d.clicks); break;
    case 'midi': host.midi(d.b); break;
    case 'midi-devices': host.midiDevices(d.n, d.first); break;
    case 'all-off': host.allOff(); break;
    case 'save': host.save(); break;
    case 'add':
      try { const path = host.add(d.name, new Uint8Array(d.bytes), d.open); keep(path, 'put'); } catch (e) { send({ t: 'error', title: 'The file was not added', text: e.message }); }
      break;
    case 'list': send({ t: 'files', files: host.list() }); break;
    case 'read': { const b = host.read(d.path); if (b) send({ t: 'file', path: d.path, bytes: b.buffer }, [b.buffer]); break; }
  }
  // now, not at the next tick: a press is answered on the next frame
  lastTurn = 0;
  tick();
}
onmessage = ({ data: d }) => {
  if (d.t === 'start') { start(d).catch((e) => { dead = true; send({ t: 'failed', text: e?.message ?? String(e) }); }); return; }
  if (d.t === 'sound') {
    audioPort = d.port;
    queued = 0;
    audioPort.onmessage = ({ data: m }) => {         // what the sound thread has used, and whether it ran dry
      queued = Math.max(0, queued - m.used);
      if (m.dry && target < 6144) target += 512;     // this computer needs a longer queue
      if (host) tick();
    };
    return;
  }
  if (d.t === 'sound-off') { audioPort = null; queued = 0; lastWall = performance.now(); return; }
  if (!host) { if (d.t !== 'axis' && early.length < 64) early.push(d); return; }
  try { handle(d); } catch (e) { crashed(e); }
};
