// The app in the browser, tested under Node: the module that web/build.sh makes (the C host and the core in one) through web/public/host.js, and the worker, the
// sound thread, the layout and the page's own script with small stand-ins for the browser around them. No browser runs here: that is said in ROADMAP section 6.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import type { AddressInfo } from 'node:net';
import { makeServer } from './server.ts';
// @ts-ignore: plain JavaScript modules
import { startHost, keySym, safeName, APP_DIR, SHARE_DIR, PAD_MAP } from './public/host.js';
// @ts-ignore
import { load } from './public/fm1ntt.js';
// @ts-ignore
import { crops, scale, scaleFor } from './public/layout.js';

const PUB = new URL('./public/', import.meta.url), ROOT = new URL('../', import.meta.url);
const read = (rel: string, base = PUB) => readFileSync(new URL(rel, base));
const built = existsSync(new URL('app-info.json', PUB));
const skip = built ? false : 'web/build.sh has not been run';
const info = built ? JSON.parse(read('app-info.json').toString()) : null;
const wasm = built ? new WebAssembly.Module(read(info.wasm)) : null;
const manifest = read('bundled-firmware/MANIFEST.tsv', ROOT);
const rows = manifest.toString().trim().split('\n').slice(1).map((l) => l.split('\t'));
const shippedBytes = (path: string) => read('bundled-firmware/' + path.slice(SHARE_DIR.length + 1), ROOT);

type Shot = { rgba: Uint8ClampedArray; view: number };
/** The app with a clock the test turns: the same run gives the same pictures. */
async function open(opts: any = {}) {
  const t = { ms: 1000, shots: [] as Shot[], saved: [] as string[], gone: [] as string[], asked: [] as string[], h: null as any };
  t.h = await startHost(wasm, {
    hooks: {
      now: () => t.ms, time: () => 1766448000 + t.ms / 1000, tz: () => 0, sleep: (n: number) => { t.ms += n; },
      present: (rgba: Uint8ClampedArray, view: number) => { t.shots.push({ rgba, view }); },
      saved: (p: string) => t.saved.push(p), gone: (p: string) => t.gone.push(p),
      need: (p: string) => { t.asked.push(p); return opts.offline ? null : shippedBytes(p); },
    },
    env: { WEB_CORES: 4, WEB_BROWSER: 'Test/1', ...opts.env },
    files: [{ path: `${SHARE_DIR}/MANIFEST.tsv`, bytes: manifest }, ...(opts.files ?? [])],
    stubs: rows.map((r) => ({ path: `${SHARE_DIR}/${r[0]}`, size: Number(r[2]) })),
  });
  const turn = (n = 1) => { for (let i = 0; i < n; i++) { t.ms += 16; t.h.turn(); } };
  const tap = (...keys: string[]) => { for (const k of keys) { t.h.key(keySym(k), true); turn(); t.h.key(keySym(k), false); turn(); } };
  const play = (seconds: number) => { let peak = 0; for (let n = 0; n < seconds * 44100; n += 512) { const pcm = t.h.audio(); assert.ok(pcm, 'the sound is on'); for (const v of pcm) peak = Math.max(peak, Math.abs(v)); t.ms += 11.6; if (n % 1024 === 0) t.h.turn(); } return peak; };
  const panel = (name: string) => { for (let i = 0; i < 9 && t.h.status.panel !== name; i++) tap('t'); assert.equal(t.h.status.panel, name); };
  return { ...t, t, turn, tap, play, panel, last: () => t.shots[t.shots.length - 1] };
}

test('numbers to text and back agree with this computer\'s own C library', (c) => {
  const dir = mkdtempSync(join(tmpdir(), 'fm1ntt-text-'));
  try {
    const cc = spawnSync('cc', ['-O2', '-Wall', '-Wextra', '-Werror', '-o', join(dir, 't'), new URL('host/text_test.c', import.meta.url).pathname, '-lm'], { encoding: 'utf8' });
    if (cc.error) return c.skip('no C compiler here');
    assert.equal(cc.status, 0, cc.stderr);
    assert.match(execFileSync(join(dir, 't'), { encoding: 'utf8' }), /, 0 differ/);
  } finally { rmSync(dir, { recursive: true, force: true }); }
});

test('it starts with a splash, then the list of the firmware that ships, none of it fetched', { skip }, async () => {
  const a = await open();
  assert.ok(a.shots.length >= 1);
  assert.equal(a.shots[0].view, 2);
  a.turn();
  assert.deepEqual([a.h.status.panel, a.h.status.run], ['FILES', 'none']);
  assert.deepEqual(a.t.asked, []);
  assert.equal(a.last().view, 0);
});

test('A twice boots the picked firmware, it sounds, and its screen is the core\'s own to the pixel', { skip }, async () => {
  const a = await open();
  a.turn();
  a.tap('Enter');
  a.tap('Enter');
  a.turn(3);
  assert.equal(a.h.status.run, 'running', a.h.status.message);
  assert.equal(a.t.asked.length, 1);
  const file = a.t.asked[0];
  let frames = 0;
  for (; frames < 44100 * 4; frames += 512) { assert.ok(a.h.audio()); a.t.ms += 11.6; }
  a.t.ms += 500; a.h.turn();
  const e = await load(read(JSON.parse(read('build-info.json').toString()).wasm)), m = e.newMachine();
  m.loadPackage(shippedBytes(file));
  m.setJit(true);
  for (let n = 0; n < frames; n += 512) m.render(512, 8_000_000);
  const want = m.screen(), got = a.last().rgba;
  let differ = 0, lit = 0;
  for (let y = 0; y < 240; y++) for (let x = 0; x < 240; x++) {
    const w = want[y * 240 + x], i = (y * 640 + x) * 4;
    if (w & 0xffffff) lit++;
    if (got[i] !== (w >> 16 & 255) || got[i + 1] !== (w >> 8 & 255) || got[i + 2] !== (w & 255)) differ++;
  }
  assert.ok(lit > 5000, 'the screen is lit');
  assert.equal(differ, 0);
  m.free();
});

test('panels draw the same pixels as the program on this computer', { skip }, async (c) => {
  const exe = new URL('build/fm1ntt', ROOT).pathname;
  if (!existsSync(exe)) return c.skip('host/build.sh has not been run');
  const dir = mkdtempSync(join(tmpdir(), 'fm1ntt-panels-'));
  try {
    const a = await open();
    for (const zoomed of [false, true]) {
      if (zoomed) a.tap('F1');
      for (const [n, name] of [[2, 'CPU'], [3, 'MEMORY'], [4, 'CONSOLE']] as const) {       // the three that show nothing of the computer they run on
        a.panel(name);
        a.turn(20);
        const bmp = join(dir, `${n}.bmp`);
        execFileSync(exe, ['--screenshot', bmp, '--panel', String(n), ...(zoomed ? ['--zoomed'] : [])], { env: { ...process.env, FM1NTT_DIR: dir, SDL_VIDEODRIVER: 'dummy', SDL_AUDIODRIVER: 'dummy' } });
        const b = readFileSync(bmp), at = b.readUInt32LE(10), bits = b.readUInt16LE(28) / 8, got = a.last().rgba;
        let differ = 0;
        for (let y = 0; y < 480; y++) for (let x = 0; x < 640; x++) for (let k = 0; k < 3; k++) if (b[at + ((479 - y) * 640 + x) * bits + k] !== got[(y * 640 + x) * 4 + 2 - k]) differ++;
        assert.equal(differ, 0, `${name}${zoomed ? ' zoomed' : ''}`);
      }
    }
  } finally { rmSync(dir, { recursive: true, force: true }); }
});

test('the FM-1\'s keys, the touch panel, MIDI and the pad reach the firmware', { skip }, async () => {
  const boot = async () => { const a = await open(); a.h.add('w.fwsc', shippedBytes(`${SHARE_DIR}/haunted-fm1/worntape-0.1.fwsc`)); a.turn(3); a.play(3); return a; };
  const quiet = (await boot()).play(1);
  const ways: Record<string, (a: any) => void> = {
    matrix: (a) => a.h.matrix(14 + 7, true),
    midi: (a) => a.h.midi([0x90, 60, 110]),
    pad: (a) => { a.panel('MACHINE'); a.h.button(8, true); },
    key: (a) => { a.panel('MACHINE'); a.h.key(keySym('w'), true); },
  };
  for (const [name, press] of Object.entries(ways)) {
    const a = await boot();
    press(a);
    a.turn(2);
    const loud = a.play(1);
    assert.ok(loud > quiet * 1.5, `${name}: ${loud} against ${quiet} at rest`);
  }
});

test('what the app saves is told once it is whole, and is there after a restart', { skip }, async () => {
  const a = await open();
  a.h.add('my firmware.fwsc', shippedBytes(`${SHARE_DIR}/haunted-fm1/untrue-0.1.fwsc`));
  a.turn(3);
  a.play(1);
  a.panel('SOUND');
  a.tap('Enter');                                                    // record
  a.play(1);
  a.tap('Enter');
  a.tap('Backspace');                                                // X: a screenshot
  a.turn(2);
  const wav = a.t.saved.find((p) => p.endsWith('.wav')), bmp = a.t.saved.find((p) => p.endsWith('.bmp'));
  assert.ok(wav && bmp, a.t.saved.join());
  assert.ok(![...a.t.saved, ...a.t.gone].some((p) => p.endsWith('.part')));
  const w = Buffer.from(a.h.read(wav)), b = Buffer.from(a.h.read(bmp));
  assert.equal(w.toString('latin1', 0, 4) + w.toString('latin1', 8, 12), 'RIFFWAVE');
  assert.equal(w.readUInt32LE(40), w.length - 44);
  assert.ok(w.length > 44100 * 4 * 0.9 && w.length < 44100 * 4 * 1.3, String(w.length));
  assert.deepEqual([b.toString('latin1', 0, 2), b.readUInt32LE(2), b.readInt32LE(18), b.readInt32LE(22)], ['BM', b.length, 240, 240]);
  // the theme: menu, Colour theme, the next one
  a.tap('`', 'ArrowDown', 'Enter', 'ArrowDown', 'Enter');
  a.turn(2);
  assert.ok(a.t.saved.includes(`${APP_DIR}/theme.txt`), a.t.saved.join());
  const files = a.h.list().map((f: any) => ({ path: f.path, bytes: a.h.read(f.path) }));
  assert.ok(files.length >= 4);
  const again = await open({ files });
  again.turn(2);
  assert.equal(Buffer.from(again.h.read(wav)).equals(w), true);
  assert.notDeepEqual([...again.last().rgba.subarray(639 * 4, 640 * 4)], [...(await open()).shots[0].rgba.subarray(639 * 4, 640 * 4)], 'the chosen theme is back');
});

test('a file that is not one the app opens is refused with a reason, a damaged one with the core\'s', { skip }, async () => {
  assert.equal(safeName('../../etc/passwd'), '');
  assert.equal(safeName('C:\\x\\..\\My Synth é.FWSC'), 'My Synth _.fwsc');
  assert.equal(safeName('.fwsc'), 'firmware.fwsc');
  assert.ok(safeName('a'.repeat(200) + '.fm1i').length <= 40);
  const a = await open();
  a.turn();
  assert.throws(() => a.h.add('notes.txt', new Uint8Array(4)), /not a file this app opens/);
  assert.throws(() => a.h.add('empty.fwsc', new Uint8Array(0)), /empty/);
  assert.throws(() => a.h.add('big.fwsc', new Uint8Array((16 << 20) + 1)), /too big/);
  for (const bytes of [new Uint8Array(9), shippedBytes(`${SHARE_DIR}/haunted-fm1/untrue-0.1.fwsc`).subarray(0, 5000)]) {
    a.h.add('bad.fwsc', bytes);
    a.turn(3);
    assert.equal(a.h.status.run, 'none');
    assert.ok(a.h.status.message.length > 5 && !/undefined|NaN/.test(a.h.status.message), a.h.status.message);
  }
});

test('with no connection a firmware that ships says it could not be read, and the app goes on', { skip }, async () => {
  const a = await open({ offline: true });
  a.turn();
  a.tap('Enter', 'Enter');
  a.turn(3);
  assert.equal(a.h.status.run, 'none');
  assert.ok(a.h.turn());
});

test('Rec demo\'s checklist opens, moves and closes without stopping the page, and Quit is only in the main menu', { skip }, async () => {
  const a = await open();
  a.turn();
  a.tap('`', 'ArrowDown', 'ArrowDown', 'ArrowDown', 'ArrowDown', 'Enter');
  assert.equal(a.last().view, 2);
  const before = a.shots.length;
  a.tap('ArrowDown', 'Enter');
  assert.ok(a.shots.length > before);
  a.tap('Escape');
  a.turn(2);
  assert.match(a.h.status.message, /cancelled/);
  a.tap('Escape', 'Escape', 'b');
  assert.equal(a.h.turn(), true);
  a.tap('`', 'ArrowUp', 'ArrowUp', 'Enter');                          // Tools is last, Quit before it
  assert.equal(a.h.turn(), false);
  assert.equal(a.h.turn(), false);
  assert.equal(a.h.audio(), null);
});

test('keys and pads have the numbers the app reads', () => {
  assert.deepEqual(['a', 'A', ' ', '`', '\\', 'Enter', 'Tab', 'é', 'Shift'].map(keySym), [97, 97, 32, 96, 92, 13, 9, 0, 0]);
  assert.equal(keySym('F1'), 0x4000003a);
  assert.equal(keySym('ArrowUp'), 0x40000052);
  assert.deepEqual([...PAD_MAP].sort((x, y) => x - y), [...Array(17).keys()]);
});

test('the picture is scaled by whole device pixels, and a phone gets its two halves, nothing cut off', () => {
  assert.equal(scale(640, 480, 1400, 1000, false), 2);
  assert.equal(scale(640, 480, 1900, 1430, false), 2);
  assert.equal(scale(640, 480, 1900, 1430, true), 2.875);
  for (const [w, h] of [[1170, 1500], [1080, 1400], [1290, 1900], [750, 900]]) for (const view of [0, 1, 2, 3]) {
    const p = crops(view, w, h, true), sizes = p.parts.map(scaleFor);
    assert.ok(Math.max(...sizes.map((s: any) => s.w)) <= w, `${w}x${h} view ${view}`);
    assert.ok(sizes.reduce((n: number, s: any) => n + s.h, 0) <= h, `${w}x${h} view ${view}`);
    if (view === 0 && h >= 1440) { assert.equal(p.parts.length, 2); assert.ok(p.parts[1].scale >= 2); }
  }
  assert.equal(crops(0, 1400, 1000, false).parts.length, 1);
});

test('the sound thread plays what it is sent in order, says what it used, and reports a gap once', async () => {
  let Queue: any;
  const g = globalThis as any;
  for (const rate of [44100, 48000]) {
    g.sampleRate = rate;
    g.AudioWorkletProcessor = class { port: any = {}; };
    g.registerProcessor = (_: string, c: any) => { Queue = c; };
    await import(`./public/worklet.js?rate=${rate}`);
    const q = new Queue(), told: any[] = [], src: any = { postMessage: (m: any) => told.push(m) };
    q.port.onmessage({ data: src });
    for (let b = 0; b < 4; b++) src.onmessage({ data: Int16Array.from({ length: 1024 }, (_, i) => (b * 512 + (i >> 1)) * (i & 1 ? -8 : 8)).buffer });
    const out: number[] = [];
    for (let k = 0; k < 24; k++) { const l = new Float32Array(128), r = new Float32Array(128); assert.equal(q.process([], [[l, r]]), true); out.push(...l); for (let i = 0; i < 128; i++) assert.ok(Math.abs(l[i] + r[i]) < 1e-6); }
    const n = Math.floor(2047 * rate / 44100);
    for (let i = 0; i < n; i++) assert.ok(Math.abs(out[i] * 32768 / 8 - i * 44100 / rate) < 0.01, `${rate}: sample ${i}`);
    assert.equal(told.reduce((s, m) => s + m.used, 0), 2048);
    assert.equal(told.filter((m) => m.dry).length, 1);
    src.onmessage({ data: 'stop' });
    assert.equal(q.process([], [[new Float32Array(128)]]), false);
  }
});

test('the server gives the shipped firmware with its licences, and nothing outside the folder', { skip }, async () => {
  const s = makeServer();
  await new Promise<void>((r) => s.listen(0, '127.0.0.1', r));
  const base = `http://127.0.0.1:${(s.address() as AddressInfo).port}`;
  try {
    for (const p of ['app.js', 'app.css', 'host.js', 'layout.js', 'worker.js', 'worklet.js', 'app-info.json', info.wasm, 'firmware/MANIFEST.tsv', 'firmware/haunted-fm1/LICENSE', 'firmware/haunted-fm1/NOTICE', 'firmware/haunted-fm1/SOURCES.md', `firmware/${rows[0][0]}`])
      assert.equal((await fetch(`${base}/${p}`)).status, 200, p);
    for (const p of ['firmware/', 'firmware/haunted-fm1', 'firmware/..%2f..%2fcore/Cargo.toml', 'firmware/.git', 'firmware/haunted-fm1/%2e%2e/%2e%2e/%2e%2e/README.md', 'host/web.c']) assert.equal((await fetch(`${base}/${p}`)).status, 404, p);
  } finally { s.close(); }
});

test('Escape stops Rec demo while it has the whole turn, and its temporary folder is gone', { skip }, async () => {
  let asked = 0;
  const shots: number[] = [];
  const h = await startHost(wasm, { hooks: { present: (_: any, v: number) => shots.push(v), need: shippedBytes, cancel: () => ++asked === 3 }, stubs: rows.map((r) => ({ path: `${SHARE_DIR}/${r[0]}`, size: Number(r[2]) })) });
  const press = (...keys: string[]) => { for (const k of keys) { h.key(keySym(k), true); h.key(keySym(k), false); h.turn(); } };
  press('`', 'ArrowDown', 'ArrowDown', 'ArrowDown', 'ArrowDown', 'Enter');
  const before = shots.length;
  press('s');
  assert.equal(asked >= 3, true);
  assert.ok(shots.length - before >= 3, 'its progress was shown');
  assert.match(h.status.message, /stopped/i);
  assert.ok(!h.list().some((f: any) => f.path.includes('/.work/')), h.list().map((f: any) => f.path).join());
  assert.equal(h.turn(), true);
});
