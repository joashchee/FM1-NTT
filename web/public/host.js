// The app itself in a Worker or in Node: loads the app's module (web/build.sh: the C host and the core in one), gives it the few things it asks of a
// computer (web/host/platform.c), and wraps its calls. No DOM and no network of its own: worker.js brings those, the tests bring theirs.
import { load } from './fm1ntt.js';

export const WIDTH = 640, HEIGHT = 480;
/** The app's own folder: the page keeps every finished file in it. */
export const APP_DIR = '/browser/FM1-NTT';
/** Where the firmware that ships with the app is (stubs until opened). */
export const SHARE_DIR = '/share/fm1ntt/firmware';
/** What a person may add, and the largest file taken. */
export const ADDABLE = ['.fwsc', '.bin', '.fm1i', '.syx'];
export const MAX_ADD_BYTES = 16 << 20;
const FRAMES = 512;

/** SDL's number for a key the page reports (KeyboardEvent.key), or 0 for one the app has no use for. */
export function keySym(key) {
  if (key.length === 1) { const c = key.toLowerCase().charCodeAt(0); return c < 127 ? c : 0; }
  const f = /^F([1-9]|1[0-2])$/.exec(key);
  if (f) return (1 << 30) + 57 + Number(f[1]);
  const named = { Backspace: 8, Tab: 9, Enter: 13, Escape: 27, Delete: 127, Pause: 72, Home: 74, PageUp: 75, End: 77, PageDown: 78, ArrowRight: 79, ArrowLeft: 80, ArrowDown: 81, ArrowUp: 82 };
  const n = named[key];
  return n === undefined ? 0 : n === 8 || n === 9 || n === 13 || n === 27 || n === 127 ? n : (1 << 30) + n;
}
/** The W3C standard gamepad's button numbers to the R36S's raw ones, which is what the app reads (its B is the bottom button). */
export const PAD_MAP = [0, 1, 3, 2, 4, 5, 6, 7, 12, 13, 14, 15, 8, 9, 10, 11, 16];

/** A file name the app's list can hold: no folders, no odd characters, at most 40 characters with its extension. "" when its kind is not one the app opens. */
export function safeName(name) {
  const base = name.split(/[\\/]/).pop().replace(/[^A-Za-z0-9 ._()+-]/g, '_').trim();
  const ext = ADDABLE.find((e) => base.toLowerCase().endsWith(e));
  if (!ext) return '';
  const stem = base.slice(0, -ext.length).replace(/^\.+/, '').slice(0, 40 - ext.length).trim();
  return (stem || 'firmware') + ext;
}

/**
 * Starts the app. `source` is the module (bytes or a compiled module). Hooks, all optional: `present(rgba, view)` a new 640 x 480 picture (a copy), `saved(path)` and
 * `gone(path)` for files in APP_DIR, `need(path)` returns the bytes of a stub (or null), `log(text, isError)`, `sleep(ms)`, `now()`, `time()` and `tz(seconds)`.
 * `cancel()` is true once when Escape was pressed during a turn that takes long (Rec demo). `env` is a plain object of settings, `files` is [{ path, bytes, mtime }] and `stubs` [{ path, size }], put in place before the app starts.
 */
export async function startHost(source, { hooks = {}, env = {}, files = [], stubs = [], space = null } = {}) {
  let host = null;
  const engine = await load(source, (x) => ({
    web_now: hooks.now ?? (() => performance.now()),
    web_time: hooks.time ?? (() => Date.now() / 1000),
    web_tz: hooks.tz ?? ((t) => -new Date(t * 1000).getTimezoneOffset()),
    web_sleep: hooks.sleep ?? spin,
    web_cancel: () => (hooks.cancel?.() ? 1 : 0),
    web_present: (p, w, h) => hooks.present?.(new Uint8ClampedArray(x().memory.buffer, p, w * h * 4).slice(), x().web_view()),
    web_log: (p, n, err) => hooks.log?.(new TextDecoder().decode(new Uint8Array(x().memory.buffer, p, n)), err === 1),
    web_saved: (p) => hooks.saved?.(text(x(), p)),
    web_gone: (p) => hooks.gone?.(text(x(), p)),
    web_need: (p) => {
      const path = text(x(), p), bytes = hooks.need?.(path);
      return bytes && host.put(path, bytes) ? 1 : 0;
    },
  }));
  host = new Host(engine);
  host.x.web_fs_keep(host.str(APP_DIR));
  if (space) host.x.web_fs_space(space.total, space.free);
  for (const [k, v] of Object.entries({ HOME: '/browser', ...env })) host.x.web_env(host.str(k, 0), host.str(String(v), 1));
  for (const f of files) host.put(f.path, f.bytes, f.mtime);
  for (const s of stubs) host.x.web_fs_stub(host.str(s.path), s.size);
  if (host.x.web_start() !== 0) throw new Error('the app could not open its window');
  return host;
}

/** The fallback when a Worker may not block: waits by looking at the clock (only the Device report and the benchmark wait inside a turn). */
function spin(ms) { const end = performance.now() + ms; while (performance.now() < end); }

function text(x, p) {
  const m = new Uint8Array(x.memory.buffer);
  let e = p;
  while (m[e] && e - p < 4096) e++;
  return new TextDecoder().decode(m.subarray(p, e));
}

export class Host {
  constructor(engine) {
    this.engine = engine;
    this.x = engine.x;
    this.slots = [0, 1].map(() => this.x.fm1ntt_wasm_alloc(1024));
    this.pcm = this.x.fm1ntt_wasm_alloc(FRAMES * 4);
    this.ended = false;
  }
  /** A NUL-ended copy of `s` in one of two scratch buffers. */
  str(s, slot = 0) {
    const b = new TextEncoder().encode(s).subarray(0, 1023), m = new Uint8Array(this.x.memory.buffer, this.slots[slot], 1024);
    m.set(b);
    m[b.length] = 0;
    return this.slots[slot];
  }
  put(path, bytes, mtime = 0) {
    const b = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
    const p = this.x.fm1ntt_wasm_alloc(Math.max(1, b.length));
    if (!p) return false;
    try {
      new Uint8Array(this.x.memory.buffer, p, b.length).set(b);
      return this.x.web_fs_put(this.str(path), p, b.length, mtime) === 1;
    } finally {
      this.x.fm1ntt_wasm_free(p, Math.max(1, b.length));
    }
  }
  /** A file's bytes, or null when there is none (or it is a stub not opened yet). */
  read(path) {
    const size = this.x.web_fs_size(this.str(path));
    if (size < 0) return null;
    const out = new Uint8Array(size), CHUNK = 1 << 18, p = this.x.fm1ntt_wasm_alloc(CHUNK);
    try {
      for (let at = 0; at < size;) {
        const n = this.x.web_fs_read(this.str(path), at, p, CHUNK);
        if (!n) return null;
        out.set(new Uint8Array(this.x.memory.buffer, p, n), at);
        at += n;
      }
      return out;
    } finally {
      this.x.fm1ntt_wasm_free(p, CHUNK);
    }
  }
  /** Every finished file under `dir`: `[{ path, size }]`. */
  list(dir = APP_DIR) {
    const out = [];
    for (let i = 0; ; i++) {
      const path = text(this.x, this.x.web_fs_list(this.str(dir), i));
      if (!path) return out;
      if (!path.endsWith('.part')) out.push({ path, size: this.x.web_fs_size(this.str(path)) });
    }
  }
  /** Takes a file a person added: into the firmware folder, listed and opened. Returns its path; throws with what is wrong. */
  add(name, bytes, open = true) {
    const safe = safeName(name);
    if (!safe) throw new Error(`${name} is not a file this app opens. It takes ${ADDABLE.join(', ')}.`);
    if (bytes.byteLength === 0) throw new Error(`${name} is empty.`);
    if (bytes.byteLength > MAX_ADD_BYTES) throw new Error(`${name} is too big to be firmware (over ${MAX_ADD_BYTES >> 20} MB).`);
    const path = `${APP_DIR}/firmware/${safe}`;
    if (!this.put(path, bytes)) throw new Error(`There is no room for ${name}.`);
    this.x.web_added(this.str(open ? path : ''));
    return path;
  }
  /** One turn of the app's loop. False once the person has quit. */
  turn() {
    if (!this.ended && this.x.web_turn() === 1) this.ended = true;
    return !this.ended;
  }
  /** 512 frames of 44.1 kHz stereo (Int16Array copy), or null while the app has its sound off. */
  audio() {
    return this.x.web_audio(this.pcm, FRAMES) ? new Int16Array(this.x.memory.buffer, this.pcm, FRAMES * 2).slice() : null;
  }
  key(sym, down, repeat = false) { if (sym) this.x.web_key(sym, down ? 1 : 0, repeat ? 1 : 0); }
  button(b, down) { this.x.web_button(b, down ? 1 : 0); }
  axis(i, v) { this.x.web_axis(i, Math.round(v * 32767)); }
  pad(name) { this.x.web_joy(this.str(name)); }
  matrix(id, down) { this.x.web_matrix(id, down ? 1 : 0); }
  encoder(i, clicks) { this.x.web_encoder(i, clicks); }
  midi(b) { if (b.length >= 1 && b.length <= 3) this.x.web_midi(b[0], b[1] ?? 0, b[2] ?? 0, b.length); }
  midiDevices(n, first) { this.x.web_midi_devices(n, this.str(first)); }
  allOff() { this.x.web_stop_all(); }
  save() { this.x.web_save(); }
  get status() {
    const [panel, firmware, run, message] = text(this.x, this.x.web_status()).split('\t');
    return { panel, firmware, run, message };
  }
}
