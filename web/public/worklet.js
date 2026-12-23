// The sound thread: plays the buffers the worker sends (Int16 stereo at 44.1 kHz) and tells it how much was used. When the queue is dry it plays silence and says so.
class Queue extends AudioWorkletProcessor {
  constructor() {
    super();
    this.list = [];
    this.at = 0;                                     // position in list[0], in frames (a fraction when the device's rate is not 44.1 kHz)
    this.step = 44100 / sampleRate;
    this.used = 0;
    this.dry = false;
    this.playing = false;
    this.run = true;
    this.port.onmessage = ({ data }) => {
      this.src = data;
      this.src.onmessage = ({ data: b }) => { if (b === 'stop') this.run = false; else this.list.push(new Int16Array(b)); };
    };
  }
  process(_, [out]) {
    const l = out[0], r = out[1] ?? out[0];
    for (let i = 0; i < l.length; i++) {
      let b = this.list[0];
      if (!b) { if (this.playing) { this.dry = true; this.playing = false; } break; }
      this.playing = true;
      const k = Math.floor(this.at), f = this.at - k, n = b.length / 2, next = k + 1 < n ? b : (this.list[1] ?? b), j = k + 1 < n ? k + 1 : next === b ? k : 0;
      l[i] = (b[2 * k] + (next[2 * j] - b[2 * k]) * f) / 32768;
      r[i] = (b[2 * k + 1] + (next[2 * j + 1] - b[2 * k + 1]) * f) / 32768;
      this.at += this.step;
      if (this.at >= n) { this.at -= n; this.list.shift(); this.used += n; }
    }
    if (this.src && (this.used || this.dry)) { this.src.postMessage({ used: this.used, dry: this.dry }); this.used = 0; this.dry = false; }
    return this.run;
  }
}
registerProcessor('fm1ntt-queue', Queue);
