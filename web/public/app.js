// The page: shows the app's picture at a whole number of device pixels, plays its sound, passes keys, pads, touch, MIDI and files to the worker, and shows
// what went wrong. The app itself (every panel, menu and rule) is the same C program the handheld runs: worker.js.
import { keySym, PAD_MAP, ADDABLE, MAX_ADD_BYTES, WIDTH, HEIGHT } from './host.js';
import { crops, scaleFor } from './layout.js';

const $ = (id) => document.getElementById(id);
const stage = $('stage'), live = $('live');
const picture = makeCanvas(WIDTH, HEIGHT), pctx = picture.getContext('2d', { alpha: false });
const worker = new Worker('worker.js', { type: 'module' });
const post = (m, transfer) => worker.postMessage(m, transfer ?? []);
const touch = matchMedia('(pointer: coarse)');
let view = 2, fresh = false, shown = '', audio = null, running = false, shared = null;

function makeCanvas(w, h) { const c = document.createElement('canvas'); c.width = w; c.height = h; return c; }

/* ---- errors: over everything, until acknowledged ---- */
const errors = [];
let acknowledged = null;
function showError(title, text, then = null, button = 'OK') {
  errors.push({ title, text, then, button });
  if (errors.length === 1) nextError();
}
function nextError() {
  const e = errors[0], box = $('error');
  if (!e) { box.close(); (acknowledged ?? stage).focus?.(); acknowledged = null; return; }
  if (!box.open) { acknowledged = document.activeElement; box.showModal(); }
  $('error-title').textContent = e.title;
  $('error-text').textContent = e.text;
  $('error-ok').textContent = e.button;
  $('error-ok').focus();
}
function acknowledge() { const e = errors.shift(); nextError(); e?.then?.(); }
$('error').addEventListener('click', acknowledge);
$('error').addEventListener('cancel', (e) => { e.preventDefault(); acknowledge(); });
$('error').addEventListener('keydown', (e) => { if (e.key !== 'Tab' && !['Enter', ' ', 'Escape'].includes(e.key) && !e.ctrlKey && !e.metaKey) { e.preventDefault(); acknowledge(); } });

/* ---- the picture ---- */
const canvases = [$('screen-a'), $('screen-b')];
function layout() {
  const dpr = window.devicePixelRatio || 1, box = stage.getBoundingClientRect();
  const w = Math.floor(box.width * dpr), h = Math.floor(box.height * dpr);
  const plan = crops(view, w, h, touch.matches);
  const key = JSON.stringify([plan, dpr]);
  if (key !== shown) {
    shown = key;
    stage.style.flexDirection = plan.column ? 'column' : 'row';
    canvases.forEach((c, i) => {
      const p = plan.parts[i];
      c.hidden = !p;
      if (!p) return;
      const s = scaleFor(p);
      c.width = s.w; c.height = s.h;
      c.style.width = `${s.w / dpr}px`; c.style.height = `${s.h / dpr}px`;
    });
  }
  plan.parts.forEach((p, i) => {
    const c = canvases[i], g = c.getContext('2d', { alpha: false });
    g.imageSmoothingEnabled = false;
    g.drawImage(picture, p.x, p.y, p.w, p.h, 0, 0, c.width, c.height);
  });
}
function frame() { if (fresh) { fresh = false; layout(); } requestAnimationFrame(frame); }
requestAnimationFrame(frame);
new ResizeObserver(() => { fresh = true; }).observe(stage);

/* ---- sound: a browser starts it only after a press ---- */
async function startSound() {
  if (audio) { if (audio.state !== 'running') audio.resume().catch(() => {}); return; }
  if (!running) return;
  try {
    try { audio = new AudioContext({ sampleRate: 44100, latencyHint: 'interactive' }); } catch { audio = new AudioContext({ latencyHint: 'interactive' }); }
    const context = audio;
    const resumed = context.resume();
    await context.audioWorklet.addModule('worklet.js');
    const node = new AudioWorkletNode(context, 'fm1ntt-queue', { numberOfInputs: 0, outputChannelCount: [2] });
    node.connect(context.destination);
    await resumed;
    const ch = new MessageChannel();
    node.port.postMessage(ch.port1, [ch.port1]);
    post({ t: 'sound', port: ch.port2 }, [ch.port2]);
    $('sound-hint').hidden = true;
    context.onstatechange = () => { $('sound-hint').hidden = context.state === 'running'; };
  } catch (e) {
    audio = null;
    showError('The sound could not start', `${e?.message ?? e}. The app runs on without it: press a key to try again.`);
  }
}
for (const t of ['pointerup', 'keydown', 'touchend']) window.addEventListener(t, startSound, { passive: true });

/* ---- the keyboard: only while the picture has the focus, and never the browser's own shortcuts; Shift+Tab leaves the picture ---- */
const held = new Map();                               // KeyboardEvent.code -> the number sent, so a release is the same key's
stage.addEventListener('keydown', (e) => {
  if (e.ctrlKey || e.metaKey || e.altKey || (e.key === 'Tab' && e.shiftKey)) return;
  const sym = held.get(e.code) ?? keySym(e.key);
  if (!sym) return;
  e.preventDefault();
  held.set(e.code, sym);
  if (shared && e.key === 'Escape') Atomics.store(shared, 1, 1);   // Rec demo keeps the worker busy: this is how it hears the press
  post({ t: 'key', sym, down: true, repeat: e.repeat });
});
stage.addEventListener('keyup', (e) => {
  const sym = held.get(e.code);
  if (sym === undefined) return;
  e.preventDefault();
  held.delete(e.code);
  post({ t: 'key', sym, down: false });
});
function releaseAll() {
  if (held.size) { for (const sym of held.values()) post({ t: 'key', sym, down: false }); held.clear(); post({ t: 'all-off' }); }
  for (const stop of [...pressed.values()]) stop();
  pressed.clear();
}
stage.addEventListener('blur', releaseAll);
window.addEventListener('blur', releaseAll);
stage.addEventListener('pointerdown', () => stage.focus());

/* ---- the touch controls: the pad, or the FM-1's own keys ---- */
const pressed = new Map();                            // pointer -> how to let go
function hold(el, down, up) {
  el.addEventListener('pointerdown', (e) => {
    e.preventDefault();
    try { el.releasePointerCapture(e.pointerId); } catch { /* not captured */ }
    el.classList.add('down');
    down();
    pressed.set(e.pointerId, () => { el.classList.remove('down'); up?.(); });
  });
  el.addEventListener('contextmenu', (e) => e.preventDefault());
  el.addEventListener('keydown', (e) => { if ((e.key === 'Enter' || e.key === ' ') && !e.repeat) { e.preventDefault(); down(); } });
  el.addEventListener('keyup', (e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); up?.(); } });
}
for (const t of ['pointerup', 'pointercancel']) window.addEventListener(t, (e) => { pressed.get(e.pointerId)?.(); pressed.delete(e.pointerId); });
const tapKey = (sym) => { post({ t: 'key', sym, down: true }); post({ t: 'key', sym, down: false }); };
for (const el of document.querySelectorAll('[data-pad]')) { const b = Number(el.dataset.pad); hold(el, () => post({ t: 'button', b, down: true }), () => post({ t: 'button', b, down: false })); }
for (const el of document.querySelectorAll('[data-key]')) { const sym = keySym(el.dataset.key); hold(el, () => tapKey(sym)); }

const BUTTONS = ['OCT-', 'OCT+', 'FX', 'SCL', 'ENV', 'LFO', 'EDIT', 'GLO', 'HOME', 'SAVE', 'ARP', 'SEQ', 'PLAY', 'REC'], KNOBS = ['SELECT', 'ALGO', 'KNOB 1', 'KNOB 2', 'KNOB 3', 'KNOB 4', 'PRESET'];
function make(parent, cls, label, name = label) { const b = document.createElement('button'); b.type = 'button'; b.className = cls; b.textContent = label; b.setAttribute('aria-label', name); parent.append(b); return b; }
BUTTONS.forEach((n, id) => { const el = make($('fm-buttons'), 'fm', n); hold(el, () => post({ t: 'matrix', id, down: true }), () => post({ t: 'matrix', id, down: false })); });
KNOBS.forEach((n, i) => {
  const g = document.createElement('div');
  g.className = 'knob';
  const less = make(g, 'fm', '−', `${n} down`), name = document.createElement('span'), more = make(g, 'fm', '+', `${n} up`);
  name.textContent = n;
  g.insertBefore(name, more);
  $('fm-knobs').append(g);
  for (const [el, clicks] of [[less, -1], [more, 1]]) {
    let timer = 0;                                    // held: it turns on, as the stick does
    hold(el, () => { post({ t: 'encoder', i, clicks }); timer = setTimeout(function again() { post({ t: 'encoder', i, clicks }); timer = setTimeout(again, 85); }, 400); }, () => clearTimeout(timer));
  }
});
const NOTES = ['C', 'C#', 'D', 'D#', 'E', 'F', 'F#', 'G', 'G#', 'A', 'A#', 'B'];
let white = 0;
for (let k = 0; k < 27; k++) {
  const midi = 53 + k, name = NOTES[midi % 12], black = name.length === 2, el = make($('fm-keys'), black ? 'black' : 'white', black ? '' : name, `${name}${Math.floor(midi / 12) - 1}`);
  el.style.setProperty('--at', black ? white : white++);
  hold(el, () => post({ t: 'matrix', id: 14 + k, down: true }), () => post({ t: 'matrix', id: 14 + k, down: false }));
}
function controls(which) {
  document.body.dataset.controls = which;
  for (const b of document.querySelectorAll('[data-show]')) b.setAttribute('aria-pressed', String(b.dataset.show === which));
}
for (const b of document.querySelectorAll('[data-show]')) b.addEventListener('click', () => controls(document.body.dataset.controls === b.dataset.show ? 'none' : b.dataset.show));
controls(touch.matches ? 'pad' : 'none');

/* ---- game pads ---- */
let padIndex = -1, padButtons = 0;
const padAxes = [0, 0, 0, 0];
function readPad() {
  const pads = navigator.getGamepads?.() ?? [], p = pads[padIndex] ?? [...pads].find((q) => q?.connected && q.mapping === 'standard') ?? null;
  if ((p?.index ?? -1) !== padIndex) { padIndex = p?.index ?? -1; post({ t: 'pad', name: p ? p.id.slice(0, 60) : '' }); }
  let now = 0;
  p?.buttons.forEach((b, i) => { if (b.pressed && PAD_MAP[i] !== undefined) now |= 1 << PAD_MAP[i]; });
  for (let b = 0; b < 17; b++) if ((now ^ padButtons) >> b & 1) post({ t: 'button', b, down: !!(now >> b & 1) });
  padButtons = now;
  for (let i = 0; i < 4; i++) { const v = Math.round((p?.axes[i] ?? 0) * 50) / 50; if (v !== padAxes[i]) { padAxes[i] = v; post({ t: 'axis', i, v }); } }
  if (p) requestAnimationFrame(readPad);
}
window.addEventListener('gamepadconnected', readPad);
window.addEventListener('gamepaddisconnected', () => { if (padIndex >= 0) readPad(); });

/* ---- MIDI ---- */
const midiButton = $('midi');
if (!navigator.requestMIDIAccess) { midiButton.disabled = true; midiButton.title = 'This browser has no MIDI'; }
midiButton.addEventListener('click', async () => {
  try {
    const access = await navigator.requestMIDIAccess({ sysex: false });
    const bind = () => {
      const inputs = [...access.inputs.values()].filter((i) => i.state === 'connected');
      for (const i of inputs) i.onmidimessage = (e) => { if (e.data[0] !== 0xfe && e.data[0] !== 0xf0) post({ t: 'midi', b: [...e.data.subarray(0, 3)] }); };
      post({ t: 'midi-devices', n: inputs.length, first: inputs[0]?.name ?? '' });
      midiButton.textContent = inputs.length ? `MIDI: ${inputs.length} in` : 'MIDI: none found';
    };
    access.onstatechange = bind;
    bind();
  } catch { showError('MIDI was not allowed', 'The browser refused access to MIDI devices. Allow it in the site settings, then press Connect MIDI again.'); }
  stage.focus();
});

/* ---- files in and out ---- */
async function addFiles(list) {
  const files = [...list];
  for (const [i, f] of files.entries()) {
    if (!ADDABLE.some((e) => f.name.toLowerCase().endsWith(e))) { showError('The file was not added', `${f.name} is not a file this app opens. It takes ${ADDABLE.join(', ')}.`); continue; }
    if (f.size > MAX_ADD_BYTES) { showError('The file was not added', `${f.name} is too big to be firmware (over ${MAX_ADD_BYTES >> 20} MB).`); continue; }
    try { const bytes = await f.arrayBuffer(); post({ t: 'add', name: f.name, bytes, open: i === files.length - 1 }, [bytes]); navigator.storage?.persist?.().catch(() => {}); }
    catch { showError('The file was not added', `${f.name} could not be read.`); }
  }
  stage.focus();
}
$('add').addEventListener('click', () => $('pick').click());
$('pick').addEventListener('change', (e) => { addFiles(e.target.files); e.target.value = ''; });
window.addEventListener('dragover', (e) => { e.preventDefault(); document.body.classList.add('drop'); });
window.addEventListener('dragleave', (e) => { if (!e.relatedTarget) document.body.classList.remove('drop'); });
window.addEventListener('drop', (e) => { e.preventDefault(); document.body.classList.remove('drop'); addFiles(e.dataTransfer.files); });
$('files').addEventListener('click', () => { post({ t: 'save' }); post({ t: 'list' }); });
$('files-close').addEventListener('click', () => $('files-box').close());
$('files-box').addEventListener('close', () => stage.focus());
const size = (n) => (n < 1024 ? `${n} bytes` : n < 1 << 20 ? `${(n / 1024).toFixed(0)} KB` : `${(n / (1 << 20)).toFixed(1)} MB`);
function showFiles(files) {
  const ul = $('files-list');
  ul.replaceChildren();
  for (const f of files.sort((a, b) => a.path.localeCompare(b.path))) {
    const li = document.createElement('li'), b = document.createElement('button'), short = f.path.split('/').slice(3).join('/');
    b.type = 'button';
    b.textContent = `Save ${short}`;
    b.addEventListener('click', () => post({ t: 'read', path: f.path }));
    li.append(b, ` ${size(f.size)}`);
    ul.append(li);
  }
  $('files-none').hidden = files.length > 0;
  if (!$('files-box').open) $('files-box').showModal();
}
function saveToComputer(path, bytes) {
  const a = document.createElement('a'), url = URL.createObjectURL(new Blob([bytes]));
  a.href = url;
  a.download = path.split('/').pop();
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 60000);
}
$('full').addEventListener('click', () => { if (document.fullscreenElement) document.exitFullscreen(); else document.documentElement.requestFullscreen?.().catch(() => {}); stage.focus(); });
if (!document.documentElement.requestFullscreen) $('full').hidden = true;
document.addEventListener('visibilitychange', () => { if (document.hidden) { releaseAll(); post({ t: 'save' }); } });

/* ---- the worker's news ---- */
worker.onmessage = ({ data: d }) => {
  switch (d.t) {
    case 'picture': pctx.putImageData(new ImageData(new Uint8ClampedArray(d.rgba), WIDTH, HEIGHT), 0, 0); view = d.view; fresh = true; if (!running) { $('splash').hidden = true; } break;
    case 'progress': $('bar').value = d.part; $('splash-what').textContent = 'Fetching the program'; break;
    case 'ready': running = true; shared = d.shared ?? null; $('version').textContent = `v${d.version}`; if (document.activeElement === document.body) stage.focus(); if (d.note) showError('Files are not kept', d.note); break;
    case 'status': live.textContent = `${d.panel}. ${d.firmware ? `${d.firmware}, ${d.run}. ` : ''}${d.message}`; break;
    case 'error': showError(d.title, d.text); break;
    case 'files': showFiles(d.files); break;
    case 'file': saveToComputer(d.path, d.bytes); break;
    case 'failed': $('splash').hidden = true; showError('FM1-NTT could not start', d.text, () => location.reload(), 'Reload'); break;
    case 'crashed': showError('FM1-NTT stopped', `Something went wrong inside the app (${d.text}). Your saved files are kept.`, () => location.reload(), 'Start again'); break;
    case 'ended': running = false; audio?.close(); $('ended').hidden = false; $('again').focus(); break;
  }
};
worker.onerror = (e) => { $('splash').hidden = true; showError('FM1-NTT could not start', e.message || 'This browser may be too old: it needs WebAssembly and module workers.', () => location.reload(), 'Reload'); };
$('again').addEventListener('click', () => location.reload());

const ua = navigator.userAgent, browser = /Firefox\/\d+/.exec(ua)?.[0] ?? /Edg\/\d+/.exec(ua)?.[0] ?? /Chrome\/\d+/.exec(ua)?.[0] ?? (/Version\/([\d.]+).*Safari/.exec(ua) ? `Safari/${/Version\/([\d.]+)/.exec(ua)[1]}` : 'a browser');
post({ t: 'start', browser, reducedMotion: matchMedia('(prefers-reduced-motion: reduce)').matches });
