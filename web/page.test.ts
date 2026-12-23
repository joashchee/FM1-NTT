// The worker and the page's script as they ship, run under Node with small stand-ins for the browser: messages go in, pictures, sound and saved files come out,
// and a second start finds the files. It checks the wiring, not a browser: layout, sound output and touch need a real one (ROADMAP section 6).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';
import type { AddressInfo } from 'node:net';
import { makeServer } from './server.ts';

const PUB = new URL('./public/', import.meta.url);
const skip = existsSync(new URL('app-info.json', PUB)) ? false : 'web/build.sh has not been run';
const g = globalThis as any, sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
async function until(what: string, f: () => any, ms = 8000) { for (const end = Date.now() + ms; Date.now() < end; await sleep(10)) { const v = f(); if (v) return v; } assert.fail(`waited for ${what}`); }

/** The part of IndexedDB the worker uses: one store, whole records. */
function fakeIndexedDb(records: Map<string, any>) {
  const later = (r: any, name: string, result?: any) => { queueMicrotask(() => { r.result = result; r[name]?.(); }); return r; };
  const db = {
    createObjectStore() {},
    transaction() {
      const t: any = {
        objectStore: () => ({
          put: (v: any, k: string) => { records.set(k, structuredClone(v)); }, delete: (k: string) => { records.delete(k); },
          openCursor() { const all = [...records], r: any = {}; let i = 0; const step = () => later(r, 'onsuccess', i < all.length ? { key: all[i][0], value: all[i][1], continue() { i++; step(); } } : null); return step(); },
        }),
      };
      setTimeout(() => t.oncomplete?.(), 0);
      return t;
    },
  };
  return { open: () => later({}, 'onsuccess', db) };
}

async function startWorker(base: string, records: Map<string, any>, n: number) {
  const out: any[] = [];
  const realFetch = g.realFetch ??= g.fetch;
  Object.assign(g, {
    self: { crossOriginIsolated: true }, onmessage: null, postMessage: (m: any) => out.push(m), indexedDB: fakeIndexedDb(records),
    fetch: (u: string) => realFetch(new URL(u, base)),
    // a Worker's synchronous request: asked of the server from another process, since this one is busy waiting
    XMLHttpRequest: class { url = ''; status = 0; response: any = null; responseType = ''; open(_: string, u: string) { this.url = u; } send() { const path = new URL(`../bundled-${this.url}`, import.meta.url); this.status = existsSync(path) ? 200 : 404; this.response = new Uint8Array(readFileSync(path)).buffer; } },
  });
  await import(`./public/worker.js?run=${n}`);
  const post = (m: any) => g.onmessage({ data: m });
  post({ t: 'start', browser: 'Test/1', reducedMotion: false });
  await until('the worker', () => out.some((m) => m.t === 'ready' || m.t === 'failed'));
  assert.ok(out.some((m) => m.t === 'ready'), JSON.stringify(out.find((m) => m.t === 'failed')));
  return { out, post, status: () => out.filter((m) => m.t === 'status').at(-1), stop: () => { post({ t: 'key', sym: 96, down: true }); for (const k of [82, 82]) post({ t: 'key', sym: (1 << 30) + k, down: true }); post({ t: 'key', sym: 13, down: true }); } };
}

test('the worker starts, plays, keeps the files in the browser and finds them again', { skip }, async () => {
  const server = makeServer();
  await new Promise<void>((r) => server.listen(0, '127.0.0.1', r));
  const base = `http://127.0.0.1:${(server.address() as AddressInfo).port}/`, records = new Map<string, any>();
  try {
    let w = await startWorker(base, records, 1);
    assert.ok(w.out.some((m) => m.t === 'picture' && m.rgba.byteLength === 640 * 480 * 4));
    const progress = w.out.filter((m) => m.t === 'progress');
    assert.equal(progress.at(-1).part, 1);
    const bytes = new Uint8Array(readFileSync(new URL('../bundled-firmware/haunted-fm1/worntape-0.1.fwsc', import.meta.url)));
    w.post({ t: 'add', name: 'mine.fwsc', bytes: bytes.slice().buffer, open: true });
    await until('the firmware', () => w.status()?.run === 'running');
    // the sound thread's end: takes 128 frames at a time and says so
    const port: any = { list: [] as any[], onmessage: null, postMessage(b: any) { this.list.push(b); } };
    w.post({ t: 'sound', port });
    let used = 0, peak = 0, dry = 0;
    for (const end = Date.now() + 2000; Date.now() < end; await sleep(5)) {
      while (used < ((Date.now() - end + 2000) / 1000) * 44100) { const b = port.list.shift(); if (!b) { dry++; break; } for (const v of new Int16Array(b)) peak = Math.max(peak, Math.abs(v)); used += 512; port.onmessage({ data: { used: 512, dry: false } }); }
    }
    assert.ok(used > 44100 * 1.8, `real time was kept: ${used} frames in 2 s`);
    assert.ok(peak > 50, 'it sounds');
    await until('the file to be kept', () => records.has('/browser/FM1-NTT/firmware/mine.fwsc'));
    assert.equal(records.get('/browser/FM1-NTT/firmware/mine.fwsc').bytes.length, bytes.length);
    w.post({ t: 'add', name: 'no.txt', bytes: new ArrayBuffer(3), open: true });
    assert.ok(w.out.some((m) => m.t === 'error' && /not a file/.test(m.text)));
    w.stop();
    await until('the end', () => w.out.some((m) => m.t === 'ended'));
    w = await startWorker(base, records, 2);
    w.post({ t: 'list' });
    assert.ok(w.out.find((m) => m.t === 'files').files.some((f: any) => f.path.endsWith('/mine.fwsc') && f.size === bytes.length));
    w.post({ t: 'read', path: '/browser/FM1-NTT/firmware/mine.fwsc' });
    assert.equal(Buffer.from(w.out.find((m) => m.t === 'file').bytes).equals(bytes), true);
    w.stop();
    await until('the end', () => w.out.some((m) => m.t === 'ended'));
  } finally { server.close(); server.closeAllConnections(); }
});

/** Enough of a page for app.js: elements that remember what was set on them, and events that can be sent. */
function fakePage(html: string) {
  const ids = new Map<string, any>(), calls: any[] = [];
  const element = (tag: string, id = ''): any => {
    const on = new Map<string, any[]>(), kids: any[] = [];
    const e: any = {
      tag, id, style: { setProperty() {} }, dataset: {}, hidden: false, textContent: '', kids, open: false, attrs: {},
      classList: { add(c: string) { e.cls = c; }, remove() { e.cls = ''; } }, setAttribute(k: string, v: string) { e.attrs[k] = v; },
      addEventListener(t: string, f: any) { on.set(t, [...(on.get(t) ?? []), f]); }, fire(t: string, ev: any = {}) { for (const f of on.get(t) ?? []) f({ preventDefault() { ev.stopped = true; }, ...ev }); return ev; },
      append(...k: any[]) { kids.push(...k); }, insertBefore(k: any) { kids.push(k); }, replaceChildren() { kids.length = 0; }, focus() { doc.activeElement = e; }, click() { e.fire('click'); },
      showModal() { e.open = true; }, close() { e.open = false; }, releasePointerCapture() {}, getBoundingClientRect: () => ({ width: 1280, height: 960 }),
      getContext: () => ({ putImageData() { calls.push('put'); }, drawImage() { calls.push('draw'); } }),
    };
    return e;
  };
  for (const m of html.matchAll(/<(\w+)[^>]*\bid="([^"]+)"/g)) ids.set(m[2], element(m[1], m[2]));
  const data = (name: string) => [...html.matchAll(new RegExp(`data-${name}="([^"]+)"`, 'g'))].map((m) => { const e = element('button'); e.dataset[name] = m[1]; return e; });
  const lists: Record<string, any[]> = { '[data-pad]': data('pad'), '[data-key]': data('key'), '[data-show]': data('show') };
  const doc = { ...element('document'), getElementById: (id: string) => { assert.ok(ids.has(id), `index.html has no #${id}`); return ids.get(id); }, createElement: (t: string) => element(t), querySelectorAll: (s: string) => lists[s], body: element('body'), documentElement: element('html'), activeElement: null as any };
  return { doc, ids, lists, calls, win: element('window') };
}

test('the page\'s script finds every element, passes keys, touch and files on, and errors stay until acknowledged', async () => {
  const p = fakePage(readFileSync(new URL('index.html', PUB), 'utf8')), sent: any[] = [];
  let worker: any;
  Object.assign(g, {
    document: p.doc, window: { ...p.win, devicePixelRatio: 2 }, location: { reload() {} }, matchMedia: () => ({ matches: false }), requestAnimationFrame: () => 0, ResizeObserver: class { observe() {} },
    ImageData: class {}, Worker: class { onmessage: any; constructor() { worker = this; } postMessage(m: any) { sent.push(m); } },
  });
  await import('./public/app.js' as string);
  assert.equal(sent[0].t, 'start');
  const stage = p.ids.get('stage');
  const e1 = stage.fire('keydown', { key: 'A', code: 'KeyA' }), e2 = stage.fire('keydown', { key: 'r', code: 'KeyR', metaKey: true }), e3 = stage.fire('keydown', { key: 'Tab', code: 'Tab', shiftKey: true });
  stage.fire('keyup', { key: 'a', code: 'KeyA' });
  assert.deepEqual([e1.stopped, e2.stopped, e3.stopped], [true, undefined, undefined]);
  assert.deepEqual(sent.slice(1).map((m) => [m.t, m.sym, m.down]), [['key', 97, true], ['key', 97, false]]);
  stage.fire('keydown', { key: 'w', code: 'KeyW' });
  p.win.fire('blur');
  assert.deepEqual(sent.slice(-2).map((m) => [m.t, m.down]), [['key', false], ['all-off', undefined]]);
  // the FM-1's keys: 27, each its own matrix number, and let go wherever the finger lifts
  const keys = p.ids.get('fm-keys').kids;
  assert.equal(keys.length, 27);
  assert.equal(keys[0].attrs['aria-label'], 'F3');
  assert.equal(keys[26].attrs['aria-label'], 'G5');
  keys[7].fire('pointerdown', { pointerId: 5 });
  p.win.fire('pointerup', { pointerId: 5 });
  assert.deepEqual(sent.slice(-2).map((m) => [m.t, m.id, m.down]), [['matrix', 21, true], ['matrix', 21, false]]);
  assert.deepEqual(p.lists['[data-pad]'].map((e) => Number(e.dataset.pad)).sort((a, b) => a - b), [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 16]);
  // two errors: one box, one after the other, each until it is acknowledged
  const box = p.ids.get('error');
  worker.onmessage({ data: { t: 'error', title: 'One', text: 'a' } });
  worker.onmessage({ data: { t: 'error', title: 'Two', text: 'b' } });
  worker.onmessage({ data: { t: 'status', panel: 'FILES', firmware: '', run: 'none', message: 'Hello' } });
  assert.deepEqual([box.open, p.ids.get('error-title').textContent], [true, 'One']);
  box.fire('click');
  assert.deepEqual([box.open, p.ids.get('error-title').textContent], [true, 'Two']);
  box.fire('keydown', { key: 'x' });
  assert.equal(box.open, false);
  assert.equal(p.ids.get('live').textContent, 'FILES. Hello');
  worker.onmessage({ data: { t: 'files', files: [{ path: '/browser/FM1-NTT/recordings/a.wav', size: 2048 }] } });
  assert.equal(p.ids.get('files-box').open, true);
  assert.equal(p.ids.get('files-list').kids[0].kids[0].textContent, 'Save recordings/a.wav');
});

test('the scripts parse, and nothing the page shows names the project\'s own documents', () => {
  for (const f of ['app', 'host', 'layout', 'worker', 'worklet', 'fm1ntt']) execFileSync(process.execPath, ['--check', new URL(`${f}.js`, PUB).pathname]);
  const text = readFileSync(new URL('index.html', PUB), 'utf8') + [...readFileSync(new URL('app.js', PUB), 'utf8').matchAll(/showError\((.*)\)/g)].map((m) => m[1]).join('\n');
  assert.doesNotMatch(text, /ROADMAP|CHANGELOG|docs\/|README/);
});
