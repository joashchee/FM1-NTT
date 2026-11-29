// SPDX-License-Identifier: Apache-2.0
// Copyright 2012, 2013 Google Inc. (msfa, the original C++)
// Port to Rust by FM1-NTT, 2026-11-17: see core/vendor/msfa/VENDORED.md for what it is derived from and what was changed.
//
// Licensed under the Apache License, Version 2.0 (the "License"); you may not use this file except in compliance with
// the License. You may obtain a copy of the License at http://www.apache.org/licenses/LICENSE-2.0. Unless required by
// applicable law or agreed to in writing, software distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.

//! A DX7-class 6-operator FM voice engine: msfa's (Google's music-synthesizer-for-android) integer path, ported to Rust.
//!
//! It plays DX7 packed voices (128 bytes: what the FM-1's stock firmware keeps, `extract::valid_voice`). It is **not
//! the FM-1's engine**: it is the DX7's as msfa models it, and how far the FM-1 differs is not yet measured
//! (ROADMAP section 5a). It is deterministic (integers and tables only, nothing random but the LFO's sample and hold,
//! which is a fixed sequence), and it never panics on a bad voice: fields are clamped where they index a table.
//!
//! `core/tests/fm6_golden.rs` checks it **bit for bit** against the vendored C++ (`core/tests/msfa/oracle.cc`).
//! Ported: the tables (sine, exp2, frequency), the DX7 envelope and pitch envelope, the LFO, the operator kernels and
//! the 32 algorithms, and a note (`Voice`). Left out: the NEON kernel (a float variant of the same maths), the tanh
//! and log2 tables (no part of the voice uses them) and the experimental sine generators (`#if 0` in the original).

use std::f64::consts::PI;

pub const LG_N: u32 = 6;
/// Samples per block: msfa computes in blocks of 64.
pub const N: usize = 1 << LG_N;
/// Voices at once in `Synth`: the FM-1's stock firmware's 12 (V16 has 20).
pub const VOICES: usize = 12;

/// Arithmetic shift right by any amount: what the C++ does where it is defined, and a fixed answer where it is not.
fn sar(v: i32, s: i32) -> i32 {
    if s >= 32 {
        v >> 31
    } else if s >= 0 {
        v >> s
    } else {
        v.wrapping_shl((-s).min(31) as u32)
    }
}

fn mul_shr(a: i32, b: i32, shift: u32) -> i32 {
    ((a as i64 * b as i64) >> shift) as i32
}

/// The look-up tables msfa builds at start-up (`Sin::init`, `Exp2::init`, `Freqlut::init`, `Lfo::init`, `PitchEnv::init`).
/// They depend on the sample rate and on the host's `libm` (`sin`, `cos`, `pow`, `exp2`): the golden test says whether
/// this host's tables match the reference's.
pub struct Tables {
    sin: [i32; 2048],
    exp2: [i32; 2048],
    freq: [i32; 1025],
    lfo_unit: u32,
    pitch_unit: i32,
    sample_rate: f64,
}

impl Tables {
    pub fn new(sample_rate: f64) -> Result<Tables, &'static str> {
        if !(8000.0..=192_000.0).contains(&sample_rate) {
            return Err("sample rate outside 8000 to 192000");
        }
        let mut t = Tables { sin: [0; 2048], exp2: [0; 2048], freq: [0; 1025], lfo_unit: 0, pitch_unit: 0, sample_rate };
        // sine: a rotation recurrence in Q30, as msfa does
        let dphase = 2.0 * PI / 1024.0;
        let c = (dphase.cos() * (1u64 << 30) as f64 + 0.5).floor() as i32;
        let s = (dphase.sin() * (1u64 << 30) as f64 + 0.5).floor() as i32;
        let (mut u, mut v) = (1i32 << 30, 0i32);
        const R: i64 = 1 << 29;
        for i in 0..512 {
            t.sin[(i << 1) + 1] = (v + 32) >> 6;
            t.sin[((i + 512) << 1) + 1] = -((v + 32) >> 6);
            let tt = ((u as i64 * s as i64 + v as i64 * c as i64 + R) >> 30) as i32;
            u = ((u as i64 * c as i64 - v as i64 * s as i64 + R) >> 30) as i32;
            v = tt;
        }
        for i in 0..1023 {
            t.sin[i << 1] = t.sin[(i << 1) + 3] - t.sin[(i << 1) + 1];
        }
        t.sin[2046] = -t.sin[2047];
        // exp2
        let inc = (1.0f64 / 1024.0).exp2();
        let mut y = (1u64 << 30) as f64;
        for i in 0..1024 {
            t.exp2[(i << 1) + 1] = (y + 0.5).floor() as i32;
            y *= inc;
        }
        for i in 0..1023 {
            t.exp2[i << 1] = t.exp2[(i << 1) + 3] - t.exp2[(i << 1) + 1];
        }
        t.exp2[2046] = 0x8000_0000u32.wrapping_sub(t.exp2[2047] as u32) as i32;
        // frequency: Q24 octaves to a phase step
        let mut y = (1u64 << (24 + 20)) as f64 / sample_rate;
        let inc = 2f64.powf(1.0 / 1024.0);
        for slot in t.freq.iter_mut().take(1025) {
            *slot = (y + 0.5).floor() as i32;
            y *= inc;
        }
        t.lfo_unit = ((64.0 * 25_190_424.0) / sample_rate + 0.5) as i32 as u32;
        t.pitch_unit = ((64.0 * (1u64 << 24) as f64) / (21.3 * sample_rate) + 0.5) as i32;
        Ok(t)
    }

    pub fn sin_table(&self) -> &[i32] {
        &self.sin
    }
    pub fn exp2_table(&self) -> &[i32] {
        &self.exp2
    }
    pub fn freq_table(&self) -> &[i32] {
        &self.freq
    }

    /// Sine of a Q24 phase (one cycle is 1 << 24), Q24 out.
    fn sin(&self, phase: i32) -> i32 {
        let lowbits = phase & ((1 << 14) - 1);
        let ix = ((phase >> 13) & (1023 << 1)) as usize;
        let (dy, y0) = (self.sin[ix], self.sin[ix + 1]);
        y0.wrapping_add(mul_shr(dy, lowbits, 14))
    }

    /// 2 to the Q24 power x, Q24 out.
    fn exp2(&self, x: i32) -> i32 {
        let lowbits = x & ((1 << 14) - 1);
        let ix = ((x >> 13) & (1023 << 1)) as usize;
        let (dy, y0) = (self.exp2[ix], self.exp2[ix + 1]);
        let y = y0.wrapping_add(mul_shr(dy, lowbits, 14));
        sar(y, 6 - (x >> 24))
    }

    /// A frequency in Q24 octaves to a phase step per sample.
    fn freq(&self, logfreq: i32) -> i32 {
        let ix = ((logfreq & 0xff_ffff) >> 14) as usize;
        let (y0, y1) = (self.freq[ix], self.freq[ix + 1]);
        let lowbits = logfreq & ((1 << 14) - 1);
        let y = y0.wrapping_add(mul_shr(y1.wrapping_sub(y0), lowbits, 14));
        sar(y, 20 - (logfreq >> 24))
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Envelopes

const LEVELLUT: [i32; 20] = [0, 5, 9, 13, 17, 20, 23, 25, 27, 29, 31, 33, 35, 37, 39, 41, 42, 43, 45, 46];

/// An operator level 0 to 99 as the DX7's output-level scale.
fn scale_out_level(l: i32) -> i32 {
    let l = l.clamp(0, 99);
    if l >= 20 {
        28 + l
    } else {
        LEVELLUT[l as usize]
    }
}

#[derive(Clone, Default)]
struct Env {
    rates: [i32; 4],
    levels: [i32; 4],
    outlevel: i32,
    rate_scaling: i32,
    level: i32,
    targetlevel: i32,
    rising: bool,
    ix: usize,
    inc: i32,
    down: bool,
}

impl Env {
    fn init(&mut self, rates: [i32; 4], levels: [i32; 4], outlevel: i32, rate_scaling: i32) {
        self.rates = rates;
        self.levels = levels;
        self.outlevel = outlevel;
        self.rate_scaling = rate_scaling;
        self.level = 0;
        self.down = true;
        self.advance(0);
    }

    fn getsample(&mut self) -> i32 {
        if self.ix < 3 || (self.ix < 4 && !self.down) {
            if self.rising {
                const JUMP: i32 = 1716;
                if self.level < (JUMP << 16) {
                    self.level = JUMP << 16;
                }
                self.level = self.level.wrapping_add((((17 << 24) - self.level) >> 24).wrapping_mul(self.inc));
                if self.level >= self.targetlevel {
                    self.level = self.targetlevel;
                    self.advance(self.ix + 1);
                }
            } else {
                self.level = self.level.wrapping_sub(self.inc);
                if self.level <= self.targetlevel {
                    self.level = self.targetlevel;
                    self.advance(self.ix + 1);
                }
            }
        }
        self.level
    }

    fn keydown(&mut self, d: bool) {
        if self.down != d {
            self.down = d;
            self.advance(if d { 0 } else { 3 });
        }
    }

    fn advance(&mut self, newix: usize) {
        self.ix = newix;
        if newix < 4 {
            let actual = scale_out_level(self.levels[newix]) >> 1;
            let actual = ((actual << 6) + self.outlevel - 4256).max(16);
            self.targetlevel = actual << 16;
            self.rising = self.targetlevel > self.level;
            let qrate = (((self.rates[newix] * 41) >> 6) + self.rate_scaling).min(63);
            self.inc = (4 + (qrate & 3)) << (2 + LG_N as i32 + (qrate >> 2));
        }
    }
}

const RATETAB: [u8; 100] = [
    1, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13, 14, 14, 15, 16, 16, 17, 18, 18, 19,
    20, 21, 22, 23, 24, 25, 26, 27, 28, 30, 31, 33, 34, 36, 37, 38, 39, 41, 42, 44, 46, 47, 49, 51, 53, 54, 56, 58, 60,
    62, 64, 66, 68, 70, 72, 74, 76, 79, 82, 85, 88, 91, 94, 98, 102, 106, 110, 115, 120, 125, 130, 135, 141, 147, 153,
    159, 165, 171, 178, 185, 193, 202, 211, 232, 243, 254, 255,
];
const PITCHTAB: [i8; 100] = [
    -128, -116, -104, -95, -85, -76, -68, -61, -56, -52, -49, -46, -43, -41, -39, -37, -35, -33, -32, -31, -30, -29,
    -28, -27, -26, -25, -24, -23, -22, -21, -20, -19, -18, -17, -16, -15, -14, -13, -12, -11, -10, -9, -8, -7, -6, -5,
    -4, -3, -2, -1, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26,
    27, 28, 29, 30, 31, 32, 33, 34, 35, 38, 40, 43, 46, 49, 53, 58, 65, 73, 82, 92, 103, 115, 127,
];

#[derive(Clone, Default)]
struct PitchEnv {
    rates: [i32; 4],
    levels: [i32; 4],
    level: i32,
    targetlevel: i32,
    rising: bool,
    ix: usize,
    inc: i32,
    down: bool,
    unit: i32,
}

impl PitchEnv {
    fn set(&mut self, t: &Tables, rates: [i32; 4], levels: [i32; 4]) {
        self.unit = t.pitch_unit;
        self.rates = rates;
        self.levels = levels;
        self.level = (PITCHTAB[levels[3].clamp(0, 99) as usize] as i32) << 19;
        self.down = true;
        self.advance(0);
    }

    fn getsample(&mut self) -> i32 {
        if self.ix < 3 || (self.ix < 4 && !self.down) {
            if self.rising {
                self.level = self.level.wrapping_add(self.inc);
                if self.level >= self.targetlevel {
                    self.level = self.targetlevel;
                    self.advance(self.ix + 1);
                }
            } else {
                self.level = self.level.wrapping_sub(self.inc);
                if self.level <= self.targetlevel {
                    self.level = self.targetlevel;
                    self.advance(self.ix + 1);
                }
            }
        }
        self.level
    }

    fn keydown(&mut self, d: bool) {
        if self.down != d {
            self.down = d;
            self.advance(if d { 0 } else { 3 });
        }
    }

    fn advance(&mut self, newix: usize) {
        self.ix = newix;
        if newix < 4 {
            self.targetlevel = (PITCHTAB[self.levels[newix].clamp(0, 99) as usize] as i32) << 19;
            self.rising = self.targetlevel > self.level;
            self.inc = (RATETAB[self.rates[newix].clamp(0, 99) as usize] as i32).wrapping_mul(self.unit);
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The LFO

/// The DX7's low frequency oscillator and its delay.
#[derive(Clone, Default)]
pub struct Lfo {
    phase: u32,
    delta: u32,
    waveform: u8,
    randstate: u8,
    sync: bool,
    delaystate: u32,
    delayinc: u32,
    delayinc2: u32,
}

impl Lfo {
    pub fn new() -> Lfo {
        Lfo::default()
    }

    /// `params`: speed, delay, pitch mod depth (unused here), amp mod depth (unused), sync, waveform: the unpacked patch's bytes 137 to 142.
    pub fn reset(&mut self, t: &Tables, params: [u8; 6]) {
        let rate = params[0].min(99) as i32;
        let mut sr = if rate == 0 { 1 } else { (165 * rate) >> 6 };
        sr *= if sr < 160 { 11 } else { 11 + ((sr - 160) >> 4) };
        self.delta = t.lfo_unit.wrapping_mul(sr as u32);
        let a = 99 - params[1].min(99) as i32;
        if a == 99 {
            self.delayinc = !0;
            self.delayinc2 = !0;
        } else {
            let mut a = (16 + (a & 15)) << (1 + (a >> 4));
            self.delayinc = t.lfo_unit.wrapping_mul(a as u32);
            a &= 0xff80;
            a = a.max(0x80);
            self.delayinc2 = t.lfo_unit.wrapping_mul(a as u32);
        }
        self.waveform = params[5];
        self.sync = params[4] != 0;
    }

    /// 0 to 1 in Q24, once per block.
    pub fn getsample(&mut self, t: &Tables) -> i32 {
        self.phase = self.phase.wrapping_add(self.delta);
        let p = self.phase;
        match self.waveform {
            0 => {
                let mut x = (p >> 7) as i32;
                x ^= (p >> 31).wrapping_neg() as i32;
                x & ((1 << 24) - 1)
            }
            1 => ((!p ^ (1 << 31)) >> 8) as i32,
            2 => ((p ^ (1 << 31)) >> 8) as i32,
            3 => (((!p) >> 7) & (1 << 24)) as i32,
            4 => (1 << 23) + (t.sin((p >> 8) as i32) >> 1),
            5 => {
                if p < self.delta {
                    self.randstate = ((self.randstate as u32 * 179 + 17) & 0xff) as u8;
                }
                let x = (self.randstate ^ 0x80) as i32;
                (x + 1) << 16
            }
            _ => 1 << 23,
        }
    }

    /// The delay ramp, 0 to 1 in Q24, once per block.
    pub fn getdelay(&mut self) -> i32 {
        let delta = if self.delaystate < (1 << 31) { self.delayinc } else { self.delayinc2 };
        let d = self.delaystate.wrapping_add(delta);
        if d < self.delayinc {
            return 1 << 24;
        }
        self.delaystate = d;
        if d < (1 << 31) {
            0
        } else {
            ((d >> 7) & ((1 << 24) - 1)) as i32
        }
    }

    pub fn keydown(&mut self) {
        if self.sync {
            self.phase = (1 << 31) - 1;
        }
        self.delaystate = 0;
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Operator kernels and algorithms

#[derive(Clone, Copy, Default)]
struct OpParams {
    gain: [i32; 2],
    freq: i32,
    phase: i32,
}

fn dgain_of(gain1: i32, gain2: i32) -> i32 {
    gain2.wrapping_sub(gain1).wrapping_add((N >> 1) as i32) >> LG_N
}

fn write(out: &mut i32, v: i32, add: bool) {
    *out = if add { out.wrapping_add(v) } else { v };
}

#[allow(clippy::too_many_arguments)]
fn op_compute(t: &Tables, out: &mut [i32; N], input: &[i32; N], phase0: i32, freq: i32, gain1: i32, gain2: i32, add: bool) {
    let dgain = dgain_of(gain1, gain2);
    let (mut gain, mut phase) = (gain1, phase0);
    for i in 0..N {
        gain = gain.wrapping_add(dgain);
        let y = t.sin(phase.wrapping_add(input[i]));
        write(&mut out[i], mul_shr(y, gain, 24), add);
        phase = phase.wrapping_add(freq);
    }
}

fn op_pure(t: &Tables, out: &mut [i32; N], phase0: i32, freq: i32, gain1: i32, gain2: i32, add: bool) {
    let dgain = dgain_of(gain1, gain2);
    let (mut gain, mut phase) = (gain1, phase0);
    for o in out.iter_mut() {
        gain = gain.wrapping_add(dgain);
        let y = t.sin(phase);
        write(o, mul_shr(y, gain, 24), add);
        phase = phase.wrapping_add(freq);
    }
}

#[allow(clippy::too_many_arguments)]
fn op_fb(t: &Tables, out: &mut [i32; N], phase0: i32, freq: i32, gain1: i32, gain2: i32, fb_buf: &mut [i32; 2], fb_shift: i32, add: bool) {
    let dgain = dgain_of(gain1, gain2);
    let (mut gain, mut phase) = (gain1, phase0);
    let (mut y0, mut y) = (fb_buf[0], fb_buf[1]);
    for o in out.iter_mut() {
        gain = gain.wrapping_add(dgain);
        let scaled_fb = y0.wrapping_add(y) >> (fb_shift + 1);
        y0 = y;
        y = mul_shr(t.sin(phase.wrapping_add(scaled_fb)), gain, 24);
        write(o, y, add);
        phase = phase.wrapping_add(freq);
    }
    fb_buf[0] = y0;
    fb_buf[1] = y;
}

const OUT_BUS_ADD: u8 = 1 << 2;

/// Per operator: bits 0-1 out bus, bit 2 add, bits 4-5 in bus, bit 6 feedback in, bit 7 feedback out (msfa's table).
const ALGORITHMS: [[u8; 6]; 32] = [
    [0xc1, 0x11, 0x11, 0x14, 0x01, 0x14],
    [0x01, 0x11, 0x11, 0x14, 0xc1, 0x14],
    [0xc1, 0x11, 0x14, 0x01, 0x11, 0x14],
    [0x41, 0x11, 0x94, 0x01, 0x11, 0x14],
    [0xc1, 0x14, 0x01, 0x14, 0x01, 0x14],
    [0x41, 0x94, 0x01, 0x14, 0x01, 0x14],
    [0xc1, 0x11, 0x05, 0x14, 0x01, 0x14],
    [0x01, 0x11, 0xc5, 0x14, 0x01, 0x14],
    [0x01, 0x11, 0x05, 0x14, 0xc1, 0x14],
    [0x01, 0x05, 0x14, 0xc1, 0x11, 0x14],
    [0xc1, 0x05, 0x14, 0x01, 0x11, 0x14],
    [0x01, 0x05, 0x05, 0x14, 0xc1, 0x14],
    [0xc1, 0x05, 0x05, 0x14, 0x01, 0x14],
    [0xc1, 0x05, 0x11, 0x14, 0x01, 0x14],
    [0x01, 0x05, 0x11, 0x14, 0xc1, 0x14],
    [0xc1, 0x11, 0x02, 0x25, 0x05, 0x14],
    [0x01, 0x11, 0x02, 0x25, 0xc5, 0x14],
    [0x01, 0x11, 0x11, 0xc5, 0x05, 0x14],
    [0xc1, 0x14, 0x14, 0x01, 0x11, 0x14],
    [0x01, 0x05, 0x14, 0xc1, 0x14, 0x14],
    [0x01, 0x14, 0x14, 0xc1, 0x14, 0x14],
    [0xc1, 0x14, 0x14, 0x14, 0x01, 0x14],
    [0xc1, 0x14, 0x14, 0x01, 0x14, 0x04],
    [0xc1, 0x14, 0x14, 0x14, 0x04, 0x04],
    [0xc1, 0x14, 0x14, 0x04, 0x04, 0x04],
    [0xc1, 0x05, 0x14, 0x01, 0x14, 0x04],
    [0x01, 0x05, 0x14, 0xc1, 0x14, 0x04],
    [0x04, 0xc1, 0x11, 0x14, 0x01, 0x14],
    [0xc1, 0x14, 0x01, 0x14, 0x04, 0x04],
    [0x04, 0xc1, 0x11, 0x14, 0x04, 0x04],
    [0xc1, 0x14, 0x04, 0x04, 0x04, 0x04],
    [0xc4, 0x04, 0x04, 0x04, 0x04, 0x04],
];

/// Carriers (operators that reach the output) of an algorithm, 0 to 31.
pub fn carriers(algorithm: usize) -> usize {
    ALGORITHMS[algorithm & 31].iter().filter(|&&f| f & 7 == OUT_BUS_ADD).count()
}

/// Adds the six operators' output to `output`.
fn fm_compute(t: &Tables, output: &mut [i32; N], params: &mut [OpParams; 6], algorithm: usize, fb_buf: &mut [i32; 2], fb_shift: i32) {
    const LEVEL_THRESH: i32 = 1120;
    let alg = &ALGORITHMS[algorithm & 31];
    let mut bus = [*output, [0; N], [0; N], [0; N]];
    let mut has = [true, false, false, false];
    for op in 0..6 {
        let flags = alg[op];
        let mut add = flags & OUT_BUS_ADD != 0;
        let inbus = ((flags >> 4) & 3) as usize;
        let outbus = (flags & 3) as usize;
        let p = params[op];
        if p.gain[0] >= LEVEL_THRESH || p.gain[1] >= LEVEL_THRESH {
            if !has[outbus] {
                add = false;
            }
            if inbus == 0 || !has[inbus] {
                if flags & 0xc0 == 0xc0 && fb_shift < 16 {
                    op_fb(t, &mut bus[outbus], p.phase, p.freq, p.gain[0], p.gain[1], fb_buf, fb_shift, add);
                } else {
                    op_pure(t, &mut bus[outbus], p.phase, p.freq, p.gain[0], p.gain[1], add);
                }
            } else {
                let input = bus[inbus];
                op_compute(t, &mut bus[outbus], &input, p.phase, p.freq, p.gain[0], p.gain[1], add);
            }
            has[outbus] = true;
        } else if !add {
            has[outbus] = false;
        }
        params[op].phase = p.phase.wrapping_add(p.freq.wrapping_shl(LG_N));
    }
    *output = bus[0];
}

// ---------------------------------------------------------------------------------------------------------------
// Patch and note

/// Unpacks a DX7 packed voice (128 bytes) to msfa's 156-byte layout, with every field that indexes a table clamped
/// (rates, levels, depths and levels to 99, the algorithm to 31): a bad voice plays wrongly, never crashes.
pub fn unpack_patch(bulk: &[u8; 128]) -> [u8; 156] {
    let mut p = [0u8; 156];
    for op in 0..6 {
        let (b, o) = (op * 17, op * 21);
        p[o..o + 11].copy_from_slice(&bulk[b..b + 11]);
        let curves = bulk[b + 11];
        p[o + 11] = curves & 3;
        p[o + 12] = (curves >> 2) & 3;
        let detune_rs = bulk[b + 12];
        p[o + 13] = detune_rs & 7;
        p[o + 20] = (detune_rs >> 3) & 15;
        let kvs_ams = bulk[b + 13];
        p[o + 14] = kvs_ams & 3;
        p[o + 15] = kvs_ams >> 2;
        p[o + 16] = bulk[b + 14];
        let fcoarse_mode = bulk[b + 15];
        p[o + 17] = fcoarse_mode & 1;
        p[o + 18] = fcoarse_mode >> 1;
        p[o + 19] = bulk[b + 16];
        for i in [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 16, 19] {
            p[o + i] = p[o + i].min(99);
        }
    }
    p[126..135].copy_from_slice(&bulk[102..111]);
    for b in &mut p[126..134] {
        *b = (*b).min(99);
    }
    p[134] = p[134].min(31);
    let oks_fb = bulk[111];
    p[135] = oks_fb & 7;
    p[136] = (oks_fb >> 3) & 1;
    p[137..141].copy_from_slice(&bulk[112..116]);
    for b in &mut p[137..141] {
        *b = (*b).min(99);
    }
    let lpms_lfw_lks = bulk[116];
    p[141] = lpms_lfw_lks & 1;
    p[142] = (lpms_lfw_lks >> 1) & 7;
    p[143] = (lpms_lfw_lks >> 4) & 7;
    p[144..155].copy_from_slice(&bulk[117..128]);
    p[155] = 0x3f;
    p
}

/// The inverse of `unpack_patch`: a 156-byte unpacked patch (a 155-byte sysex single voice and a byte of 0x3f, as msfa has it) back to the 128-byte packed voice.
/// Fields are taken as they are (masked to their bits), so `pack_patch(&unpack_patch(v))` is `v` for any packed voice whose fields are in range.
pub fn pack_patch(p: &[u8; 156]) -> [u8; 128] {
    let mut b = [0u8; 128];
    for op in 0..6 {
        let (o, k) = (op * 21, op * 17);
        b[k..k + 11].copy_from_slice(&p[o..o + 11]);
        b[k + 11] = (p[o + 11] & 3) | ((p[o + 12] & 3) << 2);
        b[k + 12] = (p[o + 13] & 7) | ((p[o + 20] & 15) << 3);
        b[k + 13] = (p[o + 14] & 3) | ((p[o + 15] & 7) << 2);
        b[k + 14] = p[o + 16];
        b[k + 15] = (p[o + 17] & 1) | ((p[o + 18] & 31) << 1);
        b[k + 16] = p[o + 19];
    }
    b[102..111].copy_from_slice(&p[126..135]);
    b[111] = (p[135] & 7) | ((p[136] & 1) << 3);
    b[112..116].copy_from_slice(&p[137..141]);
    b[116] = (p[141] & 1) | ((p[142] & 7) << 1) | ((p[143] & 7) << 4);
    b[117..128].copy_from_slice(&p[144..155]);
    b
}

/// The name of byte `i` (0 to 154) of an unpacked voice, as the DX7's own panel and manuals name it: an operator's (`OP6 EG R1` ... `OP1 DETUNE`), then the pitch EG, algorithm,
/// feedback, oscillator sync, the LFO, transpose and the ten characters of the name (`NAME 1`...).
pub fn param_name(i: usize) -> String {
    const OP: [&str; 21] = [
        "EG R1", "EG R2", "EG R3", "EG R4", "EG L1", "EG L2", "EG L3", "EG L4", "BREAK POINT", "LEFT DEPTH", "RIGHT DEPTH", "LEFT CURVE", "RIGHT CURVE", "RATE SCALE",
        "AMP MOD SENS", "KEY VEL SENS", "OUTPUT LEVEL", "OSC MODE", "FREQ COARSE", "FREQ FINE", "DETUNE",
    ];
    const GLOBAL: [&str; 19] = [
        "PITCH EG R1", "PITCH EG R2", "PITCH EG R3", "PITCH EG R4", "PITCH EG L1", "PITCH EG L2", "PITCH EG L3", "PITCH EG L4", "ALGORITHM", "FEEDBACK", "OSC KEY SYNC",
        "LFO SPEED", "LFO DELAY", "LFO PM DEPTH", "LFO AM DEPTH", "LFO KEY SYNC", "LFO WAVE", "LFO PM SENS", "TRANSPOSE",
    ];
    match i {
        0..=125 => format!("OP{} {}", 6 - i / 21, OP[i % 21]),
        126..=144 => GLOBAL[i - 126].to_string(),
        145..=154 => format!("NAME {}", i - 144),
        _ => String::new(),
    }
}

/// The voice's name: its ten characters, with anything outside printable ASCII shown as a space, and the trailing spaces cut.
pub fn voice_name(patch: &[u8; 156]) -> String {
    let s: String = patch[145..155].iter().map(|&c| if (32..127).contains(&c) { c as char } else { ' ' }).collect();
    s.trim_end().to_string()
}

/// A DX7 single-voice sysex dump (`F0 43 0n 00 01 1B`, the 155 bytes, the checksum, `F7`: 163 bytes) of an unpacked voice, on MIDI channel `channel` (0 to 15). The data bytes
/// are masked to 7 bits as the format requires. DX747 and the DX7 take it (`fm6cmp --vced`).
pub fn vced_sysex(patch: &[u8; 156], channel: u8) -> Vec<u8> {
    let mut v = vec![0xF0, 0x43, channel & 15, 0x00, 0x01, 0x1B];
    v.extend(patch[..155].iter().map(|b| b & 0x7F));
    let sum: u32 = v[6..].iter().map(|&b| b as u32).sum();
    v.push((0u32.wrapping_sub(sum) & 0x7F) as u8);
    v.push(0xF7);
    v
}

/// The inverse of `vced_sysex`: the unpacked voice in a 163-byte single-voice dump, or `None` when the framing or the checksum is wrong. The same clamping as `unpack_patch`
/// is applied (every field that indexes a table to its range) by passing the voice through packing.
pub fn parse_vced_sysex(bytes: &[u8]) -> Option<[u8; 156]> {
    if bytes.len() != 163 || bytes[0] != 0xF0 || bytes[1] != 0x43 || bytes[2] & 0xF0 != 0 || bytes[3] != 0 || bytes[4] != 1 || bytes[5] != 0x1B || bytes[162] != 0xF7 {
        return None;
    }
    if bytes[6..161].iter().any(|&b| b > 0x7F) {
        return None;
    }
    let sum: u32 = bytes[6..162].iter().map(|&b| b as u32).sum();
    if sum & 0x7F != 0 {
        return None;
    }
    let mut p = [0u8; 156];
    p[..155].copy_from_slice(&bytes[6..161]);
    p[155] = 0x3f;
    Some(unpack_patch(&pack_patch(&p)))
}

/// The most a `.syx` file may be read as: 1 MiB (a 32-voice bulk dump is 4,104 bytes), and the most voices taken from one (8 banks).
pub const SYX_MAX_BYTES: usize = 1 << 20;
pub const SYX_MAX_VOICES: usize = 256;

/// The packed voices (128 bytes each, as a bank holds them) in a `.syx` file's System Exclusive messages: every DX7 32-voice bulk dump
/// (`F0 43 0n 09 20 00`, 4,096 bytes of voices, a checksum, `F7`) gives its 32, and every single-voice dump (`F0 43 0n 00 01 1B`, 155 bytes) gives one, in file order.
/// A message whose framing, data bytes or checksum is wrong is skipped (others may still be good); a file over `SYX_MAX_BYTES` gives nothing, and no more than
/// `SYX_MAX_VOICES` are taken. Every voice goes through `unpack_patch` / `pack_patch`, so each field that indexes a table is clamped as a bank voice is.
pub fn parse_syx(bytes: &[u8]) -> Vec<[u8; 128]> {
    let mut out = Vec::new();
    if bytes.len() > SYX_MAX_BYTES {
        return out;
    }
    let mut i = 0;
    while i < bytes.len() && out.len() < SYX_MAX_VOICES {
        if bytes[i] != 0xF0 {
            i += 1;
            continue;
        }
        let end = match bytes[i + 1..].iter().position(|&b| b == 0xF7) {
            Some(k) => i + 1 + k,
            None => break,
        };
        let msg = &bytes[i..=end];
        i = end + 1;
        if msg.len() == 4104 && msg[1] == 0x43 && msg[2] & 0xF0 == 0 && msg[3] == 0x09 && msg[4] == 0x20 && msg[5] == 0x00 {
            let data = &msg[6..6 + 4096];
            let sum: u32 = msg[6..6 + 4097].iter().map(|&b| u32::from(b)).sum();
            if data.iter().all(|&b| b <= 0x7F) && sum & 0x7F == 0 {
                let room = SYX_MAX_VOICES - out.len();
                for v in data.as_chunks::<128>().0.iter().take(room) {
                    out.push(pack_patch(&unpack_patch(v)));
                }
            }
        } else if let Some(p) = parse_vced_sysex(msg) {
            out.push(pack_patch(&p));
        }
    }
    out
}

/// One operator of a voice as the DX7's panel names the fields (byte `n` of its 21 in the unpacked patch is noted on each).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct PatchOperator {
    /// 0..21: EG rates 1 to 4 and levels 1 to 4 (each 0 to 99)
    pub rates: [u8; 4],
    pub levels: [u8; 4],
    /// 8: break point (0 to 99, note 0 = A-1), 9, 10: left and right depth (0 to 99), 11, 12: left and right curve (0 to 3: -LIN, -EXP, +EXP, +LIN)
    pub break_point: u8,
    pub left_depth: u8,
    pub right_depth: u8,
    pub left_curve: u8,
    pub right_curve: u8,
    /// 13: rate scaling 0 to 7, 14: amp mod sensitivity 0 to 3, 15: key velocity sensitivity 0 to 7, 16: output level 0 to 99
    pub rate_scale: u8,
    pub amp_mod_sens: u8,
    pub key_vel_sens: u8,
    pub output_level: u8,
    /// 17: true for a fixed frequency, 18: coarse 0 to 31, 19: fine 0 to 99, 20: detune 0 to 14 (7 is none)
    pub fixed: bool,
    pub freq_coarse: u8,
    pub freq_fine: u8,
    pub detune: u8,
}

/// A DX7 voice with typed fields instead of byte indices (`param_name` names the bytes; this names the fields). `ops[0]` is **OP1**, the carrier nearest the output in most algorithms,
/// whose bytes come last in the patch (`param_name`'s `OP6` is byte 0).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct PatchVoice {
    pub ops: [PatchOperator; 6],
    /// 126..134: pitch EG rates 1 to 4 and levels 1 to 4
    pub pitch_rates: [u8; 4],
    pub pitch_levels: [u8; 4],
    /// 134: algorithm 0 to 31 (the panel's 1 to 32), 135: feedback 0 to 7, 136: oscillator key sync
    pub algorithm: u8,
    pub feedback: u8,
    pub osc_sync: bool,
    /// 137..: LFO speed, delay, PM depth, AM depth (each 0 to 99), key sync, wave 0 to 5 (triangle, saw down, saw up, square, sine, sample and hold), PM sensitivity 0 to 7
    pub lfo_speed: u8,
    pub lfo_delay: u8,
    pub lfo_pm_depth: u8,
    pub lfo_am_depth: u8,
    pub lfo_sync: bool,
    pub lfo_wave: u8,
    pub lfo_pm_sens: u8,
    /// 144: transpose 0 to 48 (24 is middle C)
    pub transpose: u8,
    /// 145..155: the ten characters of the name
    pub name: [u8; 10],
}

impl PatchVoice {
    /// The voice in an unpacked patch. Nothing is clamped here (`unpack_patch` already did for a packed voice); `to_patch` returns exactly these bytes.
    pub fn from_patch(p: &[u8; 156]) -> PatchVoice {
        let mut v = PatchVoice::default();
        for (n, op) in v.ops.iter_mut().enumerate() {
            let o = (5 - n) * 21;
            *op = PatchOperator {
                rates: [p[o], p[o + 1], p[o + 2], p[o + 3]],
                levels: [p[o + 4], p[o + 5], p[o + 6], p[o + 7]],
                break_point: p[o + 8],
                left_depth: p[o + 9],
                right_depth: p[o + 10],
                left_curve: p[o + 11],
                right_curve: p[o + 12],
                rate_scale: p[o + 13],
                amp_mod_sens: p[o + 14],
                key_vel_sens: p[o + 15],
                output_level: p[o + 16],
                fixed: p[o + 17] != 0,
                freq_coarse: p[o + 18],
                freq_fine: p[o + 19],
                detune: p[o + 20],
            };
        }
        v.pitch_rates.copy_from_slice(&p[126..130]);
        v.pitch_levels.copy_from_slice(&p[130..134]);
        v.algorithm = p[134];
        v.feedback = p[135];
        v.osc_sync = p[136] != 0;
        v.lfo_speed = p[137];
        v.lfo_delay = p[138];
        v.lfo_pm_depth = p[139];
        v.lfo_am_depth = p[140];
        v.lfo_sync = p[141] != 0;
        v.lfo_wave = p[142];
        v.lfo_pm_sens = p[143];
        v.transpose = p[144];
        v.name.copy_from_slice(&p[145..155]);
        v
    }

    /// The unpacked patch: byte 155 is msfa's 0x3f, as `parse_vced_sysex` sets it.
    pub fn to_patch(&self) -> [u8; 156] {
        let mut p = [0u8; 156];
        for (n, op) in self.ops.iter().enumerate() {
            let o = (5 - n) * 21;
            p[o..o + 4].copy_from_slice(&op.rates);
            p[o + 4..o + 8].copy_from_slice(&op.levels);
            p[o + 8..o + 21].copy_from_slice(&[
                op.break_point, op.left_depth, op.right_depth, op.left_curve, op.right_curve, op.rate_scale, op.amp_mod_sens, op.key_vel_sens, op.output_level,
                op.fixed as u8, op.freq_coarse, op.freq_fine, op.detune,
            ]);
        }
        p[126..130].copy_from_slice(&self.pitch_rates);
        p[130..134].copy_from_slice(&self.pitch_levels);
        p[134] = self.algorithm;
        p[135] = self.feedback;
        p[136] = self.osc_sync as u8;
        p[137..145].copy_from_slice(&[self.lfo_speed, self.lfo_delay, self.lfo_pm_depth, self.lfo_am_depth, self.lfo_sync as u8, self.lfo_wave, self.lfo_pm_sens, self.transpose]);
        p[145..155].copy_from_slice(&self.name);
        p[155] = 0x3f;
        p
    }

    /// The name as text (`voice_name`'s rule: printable ASCII only, trailing spaces cut).
    pub fn name_text(&self) -> String {
        let mut p = [0u8; 156];
        p[145..155].copy_from_slice(&self.name);
        voice_name(&p)
    }
}

/// The LFO's six bytes in an unpacked patch.
pub fn lfo_params(patch: &[u8; 156]) -> [u8; 6] {
    [patch[137], patch[138], patch[139], patch[140], patch[141], patch[142]]
}

fn midinote_to_logfreq(midinote: i32) -> i32 {
    const BASE: i32 = 50_857_777; // (1 << 24) * (log(440) / log(2) - 69/12)
    const STEP: i32 = (1 << 24) / 12;
    BASE + STEP * midinote
}

const COARSEMUL: [i32; 32] = [
    -16777216, 0, 16777216, 26591258, 33554432, 38955489, 43368474, 47099600, 50331648, 53182516, 55732705, 58039632,
    60145690, 62083076, 63876816, 65546747, 67108864, 68576247, 69959732, 71268397, 72509921, 73690858, 74816848,
    75892776, 76922906, 77910978, 78860292, 79773775, 80654032, 81503396, 82323963, 83117622,
];

/// How the voice is tuned and scaled. `Msfa` is msfa's: a ratio from the coarse and fine values, and detune a fixed 0.9 cent a step. `Felucca` is what the
/// FM6 engine of Felucca 1.8.2 was measured to do in the emulator (docs/FM6.md): a model fitted to those measurements and not read from its source, in ratio
/// mode only. Two things: (1) **the detune step depends on the note** (always), and (2) **the DTUN macro** (`dtun`, 0 to 127, the PATCH page's DTUN; 0 is none) spreads
/// the carriers: each carrier is tuned off by `0.0945 * min(dtun, 64)` cents times 0, +1, -1, +2, -2, +3 by its place among the carriers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tuning {
    #[default]
    Msfa,
    Felucca { dtun: u8 },
    /// The stock FM-1 engine as DX747 runs it (M-VAVE's own, in its binary SDK; measured in the emulator, docs/FM6.md): Felucca's detune law (the note-dependent step,
    /// which is therefore the stock engine's, not Felucca's), no DTUN spread, and the velocity scaled from 255 where msfa uses 239 (the level at every velocity is lower by
    /// 0.75 dB for each step of velocity sensitivity), and the level scaling to the left of the break point counted in groups of three semitones rounded up.
    Stock,
}

/// The pattern the DTUN spread gives the carriers, by the carrier's place among the algorithm's carriers taken in operator order (measured to within 0.012 cent;
/// on algorithm 32 the carriers are operators 1 to 6, on algorithm 5 operators 1, 3 and 5). A modulator has none (its sidebands sit at exact multiples of its frequency).
const FELUCCA_CARRIER_UNITS: [i32; 6] = [0, 1, -1, 2, -2, 3];
/// One DTUN step is this many cents of the spread's unit (0.0942 to 0.0946 measured at 12, 24 and 48 steps), and the spread stops growing at 64 steps (6.05 cents).
const FELUCCA_DTUN_CENTS: f64 = 0.0945;
const FELUCCA_DTUN_MAX: u8 = 64;
/// ln of Felucca's detune step in cents, as a quadratic in x = (note - 72) / 12, fitted to the steps measured at notes 36 to 108 every 6 (maximum error
/// 0.008 cent a step, which is 0.11 cent at the extreme detune): 1.98 cents a step at note 36, 0.905 at 72, 0.37 at 108. Notes outside 36..108 use the nearest measured note's step.
fn felucca_detune_step_cents(midinote: i32) -> f64 {
    let x = (midinote.clamp(36, 108) - 72) as f64 / 12.0;
    (-0.09936 - 0.28199 * x - 0.00654 * x * x).exp()
}

fn cents_to_logfreq(cents: f64) -> i32 {
    (cents * (1u32 << 24) as f64 / 1200.0).round() as i32
}

/// `carrier` is the operator's place among the algorithm's carriers (0 for the first), or `None` for a modulator.
fn osc_freq(midinote: i32, mode: i32, coarse: i32, fine: i32, detune: i32, carrier: Option<usize>, tuning: Tuning) -> i32 {
    if mode == 0 {
        let mut logfreq = midinote_to_logfreq(midinote);
        logfreq += COARSEMUL[(coarse & 31) as usize];
        if fine != 0 {
            // (1 << 24) / log(2)
            logfreq += (24204406.323123 * (1.0 + 0.01 * fine as f64).ln() + 0.5).floor() as i32;
        }
        match tuning {
            // measured at 7.213 Hz per count at 9600 Hz (msfa's note)
            Tuning::Msfa => logfreq + 12606 * (detune - 7),
            Tuning::Felucca { .. } | Tuning::Stock => {
                let dtun = if let Tuning::Felucca { dtun } = tuning { dtun } else { 0 };
                let steps = (detune.clamp(0, 14) - 7) as f64;
                let unit = FELUCCA_DTUN_CENTS * dtun.min(FELUCCA_DTUN_MAX) as f64;
                logfreq + cents_to_logfreq(steps * felucca_detune_step_cents(midinote) + carrier.map_or(0, |c| FELUCCA_CARRIER_UNITS[c.min(5)]) as f64 * unit)
            }
        }
    } else {
        // ((1 << 24) * log(10) / log(2) * .01) << 3
        let mut logfreq = (4458616 * ((coarse & 3) * 100 + fine)) >> 3;
        if detune > 7 {
            logfreq += 13457 * (detune - 7);
        }
        logfreq
    }
}

const VELOCITY_DATA: [u8; 64] = [
    0, 70, 86, 97, 106, 114, 121, 126, 132, 138, 142, 148, 152, 156, 160, 163, 166, 170, 173, 174, 178, 181, 184, 186,
    189, 190, 194, 196, 198, 200, 202, 205, 206, 209, 211, 214, 216, 218, 220, 222, 224, 225, 227, 229, 230, 232, 233,
    235, 237, 238, 240, 241, 242, 243, 244, 246, 246, 248, 249, 250, 251, 252, 253, 254,
];

/// The stock engine's velocity curve, one entry for every velocity (msfa's `VELOCITY_DATA` has one for each pair), **read back from DX747's levels** at velocity sensitivities 7, 3 and 1
/// (the value that gives all three levels, `fm6cmp --gain`, docs/FM6.md): above velocity 40 it is a step or two under msfa's (3 at 100), below 20 up to 9 over. Where the three levels
/// left two values (1 in 4) the lower is taken; velocities 0 to 2 are not measured (msfa's). With this table fm6 is within one microstep of the stock engine at every velocity.
const STOCK_VELOCITY_DATA: [u8; 128] = [
    0, 0, 70, 86, 86, 86, 102, 102, 113, 113, 113, 122, 122, 130, 130, 130,
    137, 137, 142, 142, 142, 148, 148, 148, 154, 154, 158, 158, 158, 164, 164, 168,
    168, 168, 172, 172, 176, 176, 176, 179, 179, 182, 182, 182, 186, 186, 186, 189,
    189, 190, 190, 190, 194, 194, 197, 197, 197, 200, 200, 202, 202, 202, 205, 205,
    206, 206, 206, 210, 210, 210, 212, 212, 214, 214, 214, 216, 216, 218, 218, 218,
    221, 221, 222, 222, 222, 225, 225, 225, 227, 227, 230, 230, 230, 232, 232, 234,
    234, 234, 236, 236, 238, 238, 238, 240, 240, 241, 241, 241, 243, 243, 243, 245,
    245, 246, 246, 246, 248, 248, 249, 249, 249, 251, 251, 253, 253, 253, 254, 254,
];

/// The velocity's change of an operator's level, in microsteps.
fn scale_velocity(velocity: i32, sensitivity: i32, stock: bool) -> i32 {
    let vel = velocity.clamp(0, 127);
    let vel_value = if stock { STOCK_VELOCITY_DATA[vel as usize] as i32 - 255 } else { VELOCITY_DATA[(vel >> 1) as usize] as i32 - 239 };
    ((sensitivity * vel_value + 7) >> 3) << 4
}

fn scale_rate(midinote: i32, sensitivity: i32) -> i32 {
    let x = (midinote / 3 - 7).clamp(0, 31);
    (sensitivity * x) >> 3
}

const EXP_SCALE_DATA: [u8; 33] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 14, 16, 19, 23, 27, 33, 39, 47, 56, 66, 80, 94, 110, 126, 142, 158, 174, 190, 206,
    222, 238, 250,
];

fn scale_curve(group: i32, depth: i32, curve: i32) -> i32 {
    let scale = if curve == 0 || curve == 3 {
        (group * depth * 329) >> 12
    } else {
        let raw_exp = EXP_SCALE_DATA[group.clamp(0, 32) as usize] as i32;
        (raw_exp * depth * 329) >> 15
    };
    if curve < 2 {
        -scale
    } else {
        scale
    }
}

fn scale_level(midinote: i32, break_pt: i32, left_depth: i32, right_depth: i32, left_curve: i32, right_curve: i32, ceil_left: bool) -> i32 {
    let offset = midinote - break_pt - 17;
    if offset >= 0 {
        scale_curve(offset / 3, right_depth, right_curve)
    } else {
        // the stock engine counts the groups of three semitones left of the break point rounded up (msfa rounds down)
        scale_curve(((-offset) + if ceil_left { 2 } else { 0 }) / 3, left_depth, left_curve)
    }
}

/// The stock engine's amplitude modulation (docs/FM6.md): the attenuation in dB of an operator at the LFO's top, as measured on DX747 with a square LFO, against
/// `depth * sensitivity`, where the sensitivity (AMS 0 to 3) is 0, 0.2588, 0.4275, 1 and the depth is the LFO's amp mod depth 0 to 99: the entry at d = 0, 1, 2 ... 88
/// (past it the tone is under the measurement's noise floor: about 60 dB and falling to silence, taken as the last entry growing 6 dB a step).
const AM_DB: [f32; 89] = [0.00, 0.04, 0.10, 0.14, 0.21, 0.25, 0.32, 0.40, 0.45, 0.54, 0.59, 0.68, 0.74, 0.84, 0.94, 1.01, 1.12, 1.21, 1.33, 1.41, 1.55, 1.69, 1.78, 1.94, 2.05, 2.21, 2.39, 2.51, 2.70, 2.84, 3.05, 3.20, 3.43, 3.67, 3.84, 4.10, 4.29, 4.57, 4.77, 5.09, 5.42, 5.66, 6.01, 6.27, 6.66, 7.08, 7.37, 7.83, 8.14, 8.64, 8.98, 9.52, 10.10, 10.50, 11.12, 11.55, 12.23, 12.71, 13.45, 14.23, 14.77, 15.63, 16.22, 17.16, 18.14, 18.82, 19.90, 20.64, 21.81, 22.63, 23.91, 25.26, 26.19, 27.66, 28.68, 30.29, 31.40, 33.15, 34.99, 36.28, 38.30, 39.70, 41.89, 43.47, 45.86, 48.36, 50.20, 52.91, 54.85];
const AM_SENS: [f64; 4] = [0.0, 0.2588, 0.4275, 1.0];

/// The attenuation of one operator in dB for the LFO at `lfo` (0 to 1) given its depth and AMS.
fn am_attenuation_db(depth: i32, ams: usize, lfo: f64) -> f64 {
    let d = (depth as f64 * AM_SENS[ams & 3] * lfo).clamp(0.0, 1e3);
    let i = d.floor() as usize;
    let f = d - i as f64;
    let at = |k: usize| if k < AM_DB.len() { AM_DB[k] as f64 } else { AM_DB[AM_DB.len() - 1] as f64 + 6.0 * (k + 1 - AM_DB.len()) as f64 };
    at(i) * (1.0 - f) + at(i + 1) * f
}

const PITCHMODSENS: [u8; 8] = [0, 10, 20, 33, 55, 92, 153, 255];

/// One sounding note: six envelopes, the pitch envelope and the operator state.
#[derive(Clone)]
pub struct Voice {
    env: [Env; 6],
    params: [OpParams; 6],
    pitchenv: PitchEnv,
    basepitch: [i32; 6],
    fb_buf: [i32; 2],
    fb_shift: i32,
    algorithm: usize,
    pitchmoddepth: i32,
    pitchmodsens: i32,
    /// amp mod depth and each operator's AMS: all 0 unless the tuning is `Stock` (msfa has none)
    ampmoddepth: i32,
    ams: [usize; 6],
    /// glide (FM1-NTT's, not msfa's): a pitch offset in log-frequency units from the note before, multiplied by `glide_k` each block until it is gone; 0 without glide,
    /// and then nothing below changes (msfa's output, bit for bit)
    glide: f64,
    glide_k: f64,
}

/// The MIDI pitch wheel's centre.
pub const PITCH_CENTRE: i32 = 0x2000;

impl Voice {
    /// A note of an unpacked patch (`unpack_patch`), for a MIDI note 0 to 127 and velocity 0 to 127.
    pub fn new(t: &Tables, patch: &[u8; 156], midinote: i32, velocity: i32) -> Voice {
        Voice::with_tuning(t, patch, midinote, velocity, Tuning::Msfa)
    }

    /// `new`, tuned as `tuning` says.
    pub fn with_tuning(t: &Tables, patch: &[u8; 156], midinote: i32, velocity: i32, tuning: Tuning) -> Voice {
        let g = |i: usize| patch[i] as i32;
        // the voice's TRANSPOSE (byte 144, 24 is none): the stock engine applies it, measured 2026-11-29 (`core/examples/stockparam.rs`: its preset 32, transposed +12,
        // sounds an octave above the same voice in msfa, and its preset 6, -12, decays as a key an octave lower does), as a DX7 does; msfa leaves it to the caller, so the
        // other tunings keep msfa's behaviour bit for bit
        let midinote = if tuning == Tuning::Stock { midinote + g(144).min(48) - 24 } else { midinote };
        let midinote = midinote.clamp(0, 127);
        let mut v = Voice {
            env: Default::default(),
            params: [OpParams::default(); 6],
            pitchenv: PitchEnv::default(),
            basepitch: [0; 6],
            fb_buf: [0; 2],
            fb_shift: 0,
            algorithm: 0,
            pitchmoddepth: 0,
            pitchmodsens: 0,
            ampmoddepth: 0,
            ams: [0; 6],
            glide: 0.0,
            glide_k: 0.0,
        };
        // each carrier's place among the carriers, taken in operator order (the record holds operator 6 first): Felucca's tuning uses it
        let alg = (g(134) & 31) as usize;
        let mut carrier_place = [None; 6];
        let mut seen = 0;
        for opnum in 1..=6usize {
            if ALGORITHMS[alg][6 - opnum] & 7 == OUT_BUS_ADD {
                carrier_place[6 - opnum] = Some(seen);
                seen += 1;
            }
        }
        for (op, place) in carrier_place.iter().enumerate() {
            let off = op * 21;
            let rates = [g(off), g(off + 1), g(off + 2), g(off + 3)];
            let levels = [g(off + 4), g(off + 5), g(off + 6), g(off + 7)];
            let mut outlevel = scale_out_level(g(off + 16));
            outlevel += scale_level(midinote, g(off + 8), g(off + 9), g(off + 10), g(off + 11), g(off + 12), tuning == Tuning::Stock);
            outlevel = outlevel.min(127) << 5;
            outlevel += scale_velocity(velocity, g(off + 15), tuning == Tuning::Stock);
            outlevel = outlevel.max(0);
            let rate_scaling = scale_rate(midinote, g(off + 13));
            v.env[op].init(rates, levels, outlevel, rate_scaling);
            if tuning == Tuning::Stock {
                v.ams[op] = (g(off + 14) & 3) as usize;
            }
            v.basepitch[op] = osc_freq(midinote, g(off + 17), g(off + 18), g(off + 19), g(off + 20), *place, tuning);
        }
        let rates = [g(126), g(127), g(128), g(129)];
        let levels = [g(130), g(131), g(132), g(133)];
        v.pitchenv.set(t, rates, levels);
        v.algorithm = (g(134) & 31) as usize;
        let feedback = g(135);
        v.fb_shift = if feedback != 0 { 8 - feedback } else { 16 };
        v.pitchmoddepth = (g(139) * 165) >> 6;
        v.pitchmodsens = PITCHMODSENS[(g(143) & 7) as usize] as i32;
        if tuning == Tuning::Stock {
            v.ampmoddepth = g(140).min(99);
        }
        v
    }

    /// Adds one block of this note to `buf`. `lfo_val` and `lfo_delay` come from the shared `Lfo` once per block;
    /// `pitch_bend` is the MIDI wheel, 0 to 16383 (`PITCH_CENTRE` is none): a 3 semitone range, as msfa fixes it.
    pub fn compute(&mut self, t: &Tables, buf: &mut [i32; N], lfo_val: i32, lfo_delay: i32, pitch_bend: i32) {
        let mut pitchmod = self.pitchenv.getsample();
        let pmd = self.pitchmoddepth.wrapping_mul(lfo_delay) as u32;
        let senslfo = self.pitchmodsens.wrapping_mul(lfo_val - (1 << 23));
        pitchmod = pitchmod.wrapping_add(((pmd as i64 * senslfo as i64) >> 39) as i32);
        pitchmod = pitchmod.wrapping_add((pitch_bend - PITCH_CENTRE) << 9);
        if self.glide != 0.0 {
            pitchmod = pitchmod.wrapping_add(self.glide as i32);
            self.glide *= self.glide_k;
            if self.glide.abs() < 1.0 {
                self.glide = 0.0;
            }
        }
        for op in 0..6 {
            self.params[op].gain[0] = self.params[op].gain[1];
            let mut level = self.env[op].getsample();
            if self.ams[op] != 0 && self.ampmoddepth != 0 {
                // the stock engine attenuates at the LFO's low end: amplitude modulation is the inverted wave, scaled by the delay ramp
                let lfo = (1.0 - lfo_val as f64 / (1 << 24) as f64) * (lfo_delay as f64 / (1 << 24) as f64);
                level -= (am_attenuation_db(self.ampmoddepth, self.ams[op], lfo) / 6.0206 * (1 << 24) as f64) as i32;
            }
            self.params[op].gain[1] = t.exp2(level.wrapping_sub(14 * (1 << 24)));
            self.params[op].freq = t.freq(self.basepitch[op].wrapping_add(pitchmod));
        }
        fm_compute(t, buf, &mut self.params, self.algorithm, &mut self.fb_buf, self.fb_shift);
    }

    pub fn key_up(&mut self) {
        for e in &mut self.env {
            e.keydown(false);
        }
        self.pitchenv.keydown(false);
    }
}

/// Felucca's master volume as measured in the emulator (docs/FM6.md): the FM-1's pot, 0 to 1023 (the emulator's default is 900), gives an amplitude gain of
/// `floor(pot * pot / 256) / 4468` relative to msfa's own output scale (the integer square steps match the measured steps to 0.0002 dB at pot 600 to 617, and give no
/// change from 100 to 101, 105 to 106 and 112 to 113): 0.915 at full volume (-0.77 dB, of which -0.02 dB is the square and the rest a fixed output scale), 0.708 at the
/// emulator's 900 (-3.0 dB). Within 0.09 dB from pot 100 up; below that it is quieter than this by up to 1.6 dB (pot 20), and silent below pot 16 (the square shifted
/// down is 0). A fit to measurements of three firmwares, not read from any of them.
pub fn felucca_master_gain(pot: u16) -> f64 {
    let p = pot.min(1023) as u32;
    ((p * p) >> 8) as f64 / 4468.0
}

/// Felucca's mixer keeps the total power constant beyond six sounding voices (measured: no change up to six notes, then 10 log10(6 / n) dB more attenuation for n
/// voices: -0.67 dB at 7, -1.25 at 8, -2.22 at 10, -3.01 at 12), so the amplitude is the square root of 6 / n for n > 6. What counts as a sounding voice (a
/// released one?) was measured only with every note held.
pub fn felucca_voice_gain(sounding: usize) -> f64 {
    if sounding > 6 {
        (6.0 / sounding as f64).sqrt()
    } else {
        1.0
    }
}

/// The level of the output. `Msfa` is msfa's (the voices summed, 16 bits by `to_i16`). `Felucca { pot }` is the output stage of Felucca's firmware as measured:
/// the master volume at this pot position (`felucca_master_gain`) and the polyphony normalisation (`felucca_voice_gain`). Not modelled: the nonlinearity at high
/// levels (a limiter or saturation: twelve notes at full level came out 3.7 dB quieter than the linear model at lower level), the effects, the speaker EQ.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Output {
    #[default]
    Msfa,
    Felucca { pot: u16 },
    /// The stock FM-1 firmware's output stage as DX747 runs it (measured in the emulator, docs/FM6.md): the master volume **linear** in the pot (`stock_master_gain`),
    /// the total power held constant beyond **four** voices (`stock_voice_gain`), and a one-pole low-cut at about 20 Hz (`STOCK_LOWCUT_HZ`).
    Stock { pot: u16 },
}

/// The stock firmware's master volume as measured: amplitude 0.000764 * pot relative to msfa's own output scale, so 0.78 (-2.14 dB) at full volume and 0.69 (-3.2 dB) at the
/// emulator's 900. Within 0.1 dB from pot 150 to 1023; quieter than this below (3 dB at pot 20).
pub fn stock_master_gain(pot: u16) -> f64 {
    0.000764 * pot.min(1023) as f64
}

/// The stock mixer keeps the total power constant beyond four sounding voices: amplitude the square root of 4 / n for n > 4 (measured to 16 voices: -0.97 dB at 5, -1.76 at 6,
/// -3.01 at 8, -6.02 at 16).
pub fn stock_voice_gain(sounding: usize) -> f64 {
    if sounding > 4 {
        (4.0 / sounding as f64).sqrt()
    } else {
        1.0
    }
}

/// The stock output's low-cut corner (a one-pole high-pass: 3 dB down at 20 Hz would be 1.4 dB at 32.7 Hz, measured 1.4 dB; 0.75 dB at 46 Hz, 0.39 dB at 65 Hz).
pub const STOCK_LOWCUT_HZ: f64 = 20.0;

/// A block's sample (msfa's mix scale) as 16 bits.
pub fn to_i16(x: i32) -> i16 {
    let val = x >> 4;
    if val < -(1 << 24) {
        i16::MIN
    } else if val >= (1 << 24) {
        i16::MAX
    } else {
        (val >> 9) as i16
    }
}

// ---------------------------------------------------------------------------------------------------------------
// A small polyphonic player

struct Slot {
    voice: Voice,
    midi_note: u8,
    keydown: bool,
    live: bool,
    quiet: u32,
}

/// Up to `VOICES` notes of one patch, mixed to 16 bits mono, block by block (msfa's `SynthUnit` without its filter,
/// sustain pedal and MIDI parser). A note is free once it has been released and has stayed quiet for a while.
pub struct Synth {
    t: Tables,
    lfo: Lfo,
    patch: [u8; 156],
    slots: Vec<Slot>,
    current: usize,
    pitch_bend: i32,
    tuning: Tuning,
    output: Output,
    lowcut: (f64, f64),
    spare: Vec<i16>,
    /// glide time in ms (0 off) and the last note struck, which a new note slides from
    glide_ms: i32,
    last_note: Option<u8>,
}

impl Synth {
    pub fn new(sample_rate: f64, voice: &[u8; 128]) -> Result<Synth, &'static str> {
        let t = Tables::new(sample_rate)?;
        let patch = unpack_patch(voice);
        let mut lfo = Lfo::new();
        lfo.reset(&t, lfo_params(&patch));
        let blank = Voice::new(&t, &patch, 60, 100);
        let slots = (0..VOICES).map(|_| Slot { voice: blank.clone(), midi_note: 0, keydown: false, live: false, quiet: 0 }).collect();
        Ok(Synth { t, lfo, patch, slots, current: 0, pitch_bend: PITCH_CENTRE, tuning: Tuning::Msfa, output: Output::Msfa, lowcut: (0.0, 0.0), spare: Vec::new(), glide_ms: 0, last_note: None })
    }

    pub fn set_voice(&mut self, voice: &[u8; 128]) {
        self.patch = unpack_patch(voice);
        self.lfo.reset(&self.t, lfo_params(&self.patch));
    }

    /// How the notes played from now on are tuned (`Tuning`).
    pub fn set_tuning(&mut self, tuning: Tuning) {
        self.tuning = tuning;
    }

    /// How the output is scaled (`Output`): msfa's own level by default.
    pub fn set_output(&mut self, output: Output) {
        self.output = output;
    }

    pub fn set_pitch_bend(&mut self, bend: i32) {
        self.pitch_bend = bend.clamp(0, 0x3fff);
    }

    /// Glide (portamento; FM1-NTT's, msfa has none): a note slides from the last note struck to its own pitch, in the log domain, 99% of the way in `ms`
    /// (0 off, at most 5000), as `analog` and `fm4` do. Each voice slides on its own; a chord's notes all start from the one note before.
    pub fn set_glide(&mut self, ms: i32) {
        self.glide_ms = ms.clamp(0, 5000);
    }

    pub fn note_on(&mut self, note: u8, velocity: u8) {
        if velocity == 0 {
            return self.note_off(note);
        }
        let from = self.last_note.replace(note);
        for k in 0..VOICES {
            let i = (self.current + k) % VOICES;
            if !self.slots[i].keydown {
                self.current = (i + 1) % VOICES;
                self.lfo.keydown();
                let mut voice = Voice::with_tuning(&self.t, &self.patch, note as i32, velocity as i32, self.tuning);
                if let (true, Some(f)) = (self.glide_ms > 0, from) {
                    voice.glide = f64::from(midinote_to_logfreq(i32::from(f.min(127))) - midinote_to_logfreq(i32::from(note.min(127))));
                    voice.glide_k = (-4.6 * N as f64 / (f64::from(self.glide_ms) * 0.001 * self.t.sample_rate)).exp();
                }
                self.slots[i] = Slot { voice, midi_note: note, keydown: true, live: true, quiet: 0 };
                return;
            }
        }
    }

    pub fn note_off(&mut self, note: u8) {
        for s in &mut self.slots {
            if s.live && s.keydown && s.midi_note == note {
                s.voice.key_up();
                s.keydown = false;
            }
        }
    }

    pub fn all_off(&mut self) {
        for s in &mut self.slots {
            if s.keydown {
                s.voice.key_up();
                s.keydown = false;
            }
        }
    }

    /// One block of `N` samples.
    pub fn render_block(&mut self) -> [i16; N] {
        let mut mix = [0i32; N];
        let lfo_val = self.lfo.getsample(&self.t);
        let lfo_delay = self.lfo.getdelay();
        for s in self.slots.iter_mut().filter(|s| s.live) {
            let mut b = [0i32; N];
            s.voice.compute(&self.t, &mut b, lfo_val, lfo_delay, self.pitch_bend);
            for (m, x) in mix.iter_mut().zip(b) {
                *m = m.wrapping_add(x);
            }
            if !s.keydown {
                // released: free after about 0.4 s below the 16-bit noise floor
                s.quiet = if b.iter().all(|&x| to_i16(x).unsigned_abs() < 2) { s.quiet + 1 } else { 0 };
                if s.quiet > 280 {
                    s.live = false;
                }
            }
        }
        let live = self.slots.iter().filter(|s| s.live).count();
        let (gain, lowcut) = match self.output {
            Output::Msfa => (None, false),
            Output::Felucca { pot } => (Some(felucca_master_gain(pot) * felucca_voice_gain(live)), false),
            Output::Stock { pot } => (Some(stock_master_gain(pot) * stock_voice_gain(live)), true),
        };
        let a = (-2.0 * PI * STOCK_LOWCUT_HZ / self.t.sample_rate).exp();
        let mut out = [0i16; N];
        for (o, m) in out.iter_mut().zip(mix) {
            let mut x = match gain {
                Some(g) => m as f64 * g,
                None => m as f64,
            };
            if lowcut {
                // y[n] = x[n] - x[n-1] + a * y[n-1]
                let (px, py) = self.lowcut;
                let y = x - px + a * py;
                self.lowcut = (x, y);
                x = y;
            }
            *o = to_i16(x as i32);
        }
        out
    }

    /// Fills `out` (any length) with mono samples.
    pub fn render(&mut self, out: &mut [i16]) {
        let mut at = 0;
        let take = self.spare.len().min(out.len());
        out[..take].copy_from_slice(&self.spare[..take]);
        self.spare.drain(..take);
        at += take;
        while at < out.len() {
            let blk = self.render_block();
            let n = (out.len() - at).min(N);
            out[at..at + n].copy_from_slice(&blk[..n]);
            self.spare.extend_from_slice(&blk[n..]);
            at += n;
        }
    }

    pub fn live_voices(&self) -> usize {
        self.slots.iter().filter(|s| s.live).count()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_voice_has_typed_fields_that_round_trip_and_sit_where_the_names_say() {
        // every byte of the 155 that is a flag stays a flag, the rest are kept as they are
        let mut p = [0u8; 156];
        for (i, b) in p.iter_mut().enumerate() {
            *b = (i % 97) as u8;
        }
        for flag in [136usize, 141].into_iter().chain((0..6).map(|o| o * 21 + 17)) {
            p[flag] = (p[flag] != 0) as u8;
        }
        p[155] = 0x3f;
        let v = PatchVoice::from_patch(&p);
        assert_eq!(v.to_patch(), p);
        // OP1 is byte 105 on: its output level is byte 105 + 16, and the algorithm is where param_name says
        assert_eq!(v.ops[0].output_level, p[105 + 16]);
        assert_eq!(param_name(105 + 16), "OP1 OUTPUT LEVEL");
        assert_eq!(v.ops[5].rates[0], p[0]);
        assert_eq!(param_name(134), "ALGORITHM");
        assert_eq!(v.algorithm, p[134]);
        assert_eq!(param_name(144), "TRANSPOSE");
        assert_eq!(v.transpose, p[144]);
        // a packed voice goes through unpack, the typed voice and back to the same bytes
        let mut bulk = [0u8; 128];
        for (i, b) in bulk.iter_mut().enumerate() {
            *b = (i * 7 % 50) as u8;
        }
        bulk[..11].fill(40);
        let un = unpack_patch(&bulk);
        assert_eq!(pack_patch(&PatchVoice::from_patch(&un).to_patch()), pack_patch(&un));
        let mut named = [0u8; 156];
        named[145..155].copy_from_slice(b"E.PIANO 1 ");
        assert_eq!(PatchVoice::from_patch(&named).name_text(), "E.PIANO 1");
    }

    use super::*;

    #[test]
    fn a_syx_file_gives_its_bulk_and_single_voices_and_refuses_damage() {
        let voices = crate::factory::voices();
        // a 32-voice bulk dump of the factory voices, repeated to 32
        let mut data = Vec::new();
        for k in 0..32 {
            data.extend_from_slice(&voices[k % voices.len()]);
        }
        let sum: u32 = data.iter().map(|&b| u32::from(b)).sum();
        let mut bulk = vec![0xF0, 0x43, 0x00, 0x09, 0x20, 0x00];
        bulk.extend_from_slice(&data);
        bulk.push(((128 - (sum & 0x7F)) & 0x7F) as u8);
        bulk.push(0xF7);
        let single = vced_sysex(&unpack_patch(&voices[3]), 0);
        let mut file = b"junk".to_vec();
        file.extend_from_slice(&bulk);
        file.extend_from_slice(&single);
        let got = parse_syx(&file);
        assert_eq!(got.len(), 33);
        assert_eq!(voice_name(&unpack_patch(&got[0])), voice_name(&unpack_patch(&voices[0])));
        assert_eq!(unpack_patch(&got[32]), unpack_patch(&voices[3]));
        // a bad checksum drops that message only; a cut message, a file too big: nothing from them
        let mut bad = bulk.clone();
        bad[4102] ^= 1;
        bad.extend_from_slice(&single);
        assert_eq!(parse_syx(&bad).len(), 1);
        assert!(parse_syx(&bulk[..2000]).is_empty());
        assert!(parse_syx(&vec![0xF0; SYX_MAX_BYTES + 1]).is_empty());
        // never more than the cap, whatever the file
        let many: Vec<u8> = (0..20).flat_map(|_| bulk.clone()).collect();
        assert_eq!(parse_syx(&many).len(), SYX_MAX_VOICES);
        // random bytes never panic
        let mut x = 0x1234_5678u32;
        for _ in 0..200 {
            let junk: Vec<u8> = (0..5000).map(|_| { x ^= x << 13; x ^= x >> 17; x ^= x << 5; (x >> 24) as u8 }).collect();
            let _ = parse_syx(&junk);
        }
    }

    #[test]
    fn glide_slides_from_the_last_note_to_the_next_and_off_changes_nothing() {
        let sine = crate::factory::voices()[0];
        let play = |ms: i32| {
            let mut e = Synth::new(44_100.0, &sine).unwrap();
            e.set_glide(ms);
            let mut buf = vec![0i16; 4410];
            e.note_on(57, 100);
            e.render(&mut buf);
            e.note_off(57);
            e.render(&mut buf);
            e.note_on(69, 100);
            let mut out = vec![0i16; 22_050];
            e.render(&mut out);
            out
        };
        let none = play(0);
        let g = play(300);
        let f = |x: &[i16], lo: usize, hi: usize| {
            let seg = &x[lo..hi];
            let z = seg.windows(2).filter(|w| (w[0] < 0) != (w[1] < 0)).count();
            z as f64 / 2.0 * 44_100.0 / seg.len() as f64
        };
        let (n_hz, early, late) = (f(&none, 2048, 8192), f(&g, 1024, 3072), f(&g, 14_000, 22_050));
        assert!((n_hz - 440.0).abs() < 10.0, "no glide: the new pitch at once, {n_hz}");
        assert!(n_hz / early > 1.2, "glide starts below the target: {n_hz} vs {early}");
        assert!((late / n_hz - 1.0).abs() < 0.03, "and arrives: {late} vs {n_hz}");
        // glide 0 is msfa's output exactly: the same as a synth that was never told about glide
        let mut plain = Synth::new(44_100.0, &sine).unwrap();
        let mut buf = vec![0i16; 4410];
        plain.note_on(57, 100);
        plain.render(&mut buf);
        plain.note_off(57);
        plain.render(&mut buf);
        plain.note_on(69, 100);
        let mut out = vec![0i16; 22_050];
        plain.render(&mut out);
        assert_eq!(out, none);
        // a huge value is clamped, not trusted
        let mut e = Synth::new(44_100.0, &sine).unwrap();
        e.set_glide(i32::MAX);
        e.note_on(127, 100);
        e.note_on(0, 100);
        e.render(&mut out[..2048]);
        assert!(out[..2048].iter().any(|&v| v != 0));
    }

    fn voice(alg: u8) -> [u8; 128] {
        let mut v = [0u8; 128];
        for op in 0..6 {
            let o = &mut v[op * 17..op * 17 + 17];
            o[..4].copy_from_slice(&[90, 60, 50, 60]);
            o[4..8].copy_from_slice(&[99, 80, 60, 0]);
            o[14] = 90;
            o[15] = 2; // coarse 1
        }
        v[106..110].copy_from_slice(&[50, 50, 50, 50]);
        v[102..106].copy_from_slice(&[99, 99, 99, 99]);
        v[110] = alg;
        v[111] = 3;
        v[117] = 24;
        v
    }

    #[test]
    fn a_note_sounds_and_dies() {
        let mut s = Synth::new(44100.0, &voice(4)).unwrap();
        s.note_on(60, 100);
        let mut out = vec![0i16; 44100 / 2];
        s.render(&mut out);
        assert!(out.iter().any(|&x| x.abs() > 100), "no sound");
        s.note_off(60);
        let mut tail = vec![0i16; 44100 * 8];
        s.render(&mut tail);
        assert_eq!(s.live_voices(), 0, "the note never freed its slot");
    }

    #[test]
    fn is_deterministic() {
        let run = || {
            let mut s = Synth::new(44100.0, &voice(31)).unwrap();
            s.note_on(48, 90);
            s.note_on(67, 60);
            let mut out = vec![0i16; 5000];
            s.render(&mut out);
            out
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn render_in_odd_pieces_equals_one_piece() {
        let mut a = Synth::new(44100.0, &voice(7)).unwrap();
        let mut b = Synth::new(44100.0, &voice(7)).unwrap();
        a.note_on(60, 100);
        b.note_on(60, 100);
        let mut whole = vec![0i16; 1000];
        a.render(&mut whole);
        let mut parts = vec![0i16; 1000];
        let mut at = 0;
        for n in [1usize, 63, 64, 65, 7, 300, 500] {
            let n = n.min(1000 - at);
            b.render(&mut parts[at..at + n]);
            at += n;
        }
        assert_eq!(whole[..at], parts[..at]);
    }

    #[test]
    fn bad_voices_never_panic() {
        // every byte pattern in turn and random garbage: an engine fed untrusted data (rule 5)
        let mut x = 0x1234_5678_9abc_def0u64;
        for round in 0..300 {
            let mut v = [0u8; 128];
            for b in v.iter_mut() {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                *b = if round < 3 { [0x00, 0xff, 0x80][round] } else { (x >> 24) as u8 };
            }
            let mut s = Synth::new(44100.0, &v).unwrap();
            s.set_pitch_bend(((x >> 8) & 0xffff) as i32);
            s.note_on((x >> 3) as u8, (x >> 11) as u8);
            let mut out = [0i16; 700];
            s.render(&mut out);
            s.note_off(0);
            s.all_off();
            s.render(&mut out);
        }
    }

    #[test]
    fn felucca_tuning_is_the_measured_model() {
        // the detune step: 1.98 cents at note 36, 0.905 at 72, 0.37 at 108 (the measured values), clamped outside
        assert!((felucca_detune_step_cents(36) - 1.9812).abs() < 0.01);
        assert!((felucca_detune_step_cents(72) - 0.9054).abs() < 0.01);
        assert!((felucca_detune_step_cents(108) - 0.3677).abs() < 0.01);
        assert_eq!(felucca_detune_step_cents(0), felucca_detune_step_cents(36));
        assert_eq!(felucca_detune_step_cents(127), felucca_detune_step_cents(108));
        let cents_of = |x: i32| x as f64 * 1200.0 / (1u32 << 24) as f64;
        let base = osc_freq(60, 0, 1, 0, 7, None, Tuning::Msfa);
        let cents = |carrier: Option<usize>, note: i32, detune: i32, dtun: u8| cents_of(osc_freq(note, 0, 1, 0, detune, carrier, Tuning::Felucca { dtun }) - osc_freq(note, 0, 1, 0, 7, None, Tuning::Msfa));
        // DTUN 0: no spread, whatever the note; the spread grows by 0.0945 cent a step to 64 and stops there, and a modulator has none
        for note in [36, 60, 96] {
            for place in 0..6 {
                assert!(cents(Some(place), note, 7, 0).abs() < 0.001, "no spread at DTUN 0");
            }
            for (place, units) in FELUCCA_CARRIER_UNITS.iter().enumerate() {
                assert!((cents(Some(place), note, 7, 30) - *units as f64 * 0.0945 * 30.0).abs() < 0.001, "carrier {place} note {note}");
                assert!((cents(Some(place), note, 7, 64) - *units as f64 * 6.048).abs() < 0.001);
                assert_eq!(cents(Some(place), note, 7, 64), cents(Some(place), note, 7, 127), "the spread stops at 64");
            }
            assert!(cents(None, note, 7, 100).abs() < 0.001, "a modulator has no spread");
        }
        // the carriers' places: algorithm 32 has six, algorithm 5 has operators 1, 3 and 5 (the record holds operator 6 first)
        let t = Tables::new(44100.0).unwrap();
        let basepitch = |alg: u8, dtun: u8| { let mut patch = unpack_patch(&voice(alg)); for op in 0..6 { patch[op * 21 + 20] = 7; } Voice::with_tuning(&t, &patch, 60, 100, Tuning::Felucca { dtun }).basepitch };   // the centre detune
        let (a32, a5) = (basepitch(31, 30), basepitch(4, 30));
        let m = |n: usize, v: [i32; 6]| cents_of(v[6 - n] - base);
        for (n, units) in [(1, 0), (2, 1), (3, -1), (4, 2), (5, -2), (6, 3)] { assert!((m(n, a32) - units as f64 * 2.835).abs() < 0.01, "alg 32 operator {n}"); }
        for (n, units) in [(1, 0), (3, 1), (5, -1)] { assert!((m(n, a5) - units as f64 * 2.835).abs() < 0.01, "alg 5 carrier {n}"); }
        for n in [2, 4, 6] { assert!(m(n, a5).abs() < 0.01, "alg 5 modulator {n}"); }
        // a detune step is larger on a low note, and detune 14 against 7 moves seven steps
        assert!(cents(Some(0), 36, 14, 0) > cents(Some(0), 96, 14, 0));
        assert!((cents(Some(0), 72, 14, 0) - 7.0 * 0.9054).abs() < 0.02);
        // msfa's own tuning is untouched, and fixed-frequency mode is the same under both
        assert_eq!(osc_freq(60, 0, 1, 0, 10, Some(3), Tuning::Msfa), osc_freq(60, 0, 1, 0, 7, None, Tuning::Msfa) + 3 * 12606);
        assert_eq!(osc_freq(60, 1, 1, 50, 10, Some(4), Tuning::Msfa), osc_freq(60, 1, 1, 50, 10, Some(4), Tuning::Felucca { dtun: 40 }));
        // it never panics, detune and DTUN out of range included, and plays
        for d in [-5, 0, 14, 15, 99] {
            for dt in [0u8, 64, 255] {
                let _ = osc_freq(60, 0, 1, 0, d, Some(5), Tuning::Felucca { dtun: dt });
            }
        }
        let mut s = Synth::new(44100.0, &voice(31)).unwrap();
        s.set_tuning(Tuning::Felucca { dtun: 30 });
        s.note_on(60, 100);
        let mut out = [0i16; 300];
        s.render(&mut out);
        assert!(out.iter().any(|&x| x != 0));
    }

    #[test]
    fn the_felucca_output_stage_is_the_measured_law_and_off_by_default() {
        let db = |g: f64| 20.0 * g.log10();
        assert!((db(felucca_master_gain(1023)) - -0.774).abs() < 0.005);
        assert!((db(felucca_master_gain(900)) - -2.998).abs() < 0.005);
        assert!((db(felucca_master_gain(500)) - -13.21).abs() < 0.01);
        assert_eq!(felucca_master_gain(5000), felucca_master_gain(1023), "the pot stops at 1023");
        // the integer square: no change between 100 and 101, 105 and 106, 112 and 113 (measured), steps of 4 and 5 near 600
        assert_eq!(felucca_master_gain(100), felucca_master_gain(101));
        assert_eq!(felucca_master_gain(105), felucca_master_gain(106));
        assert_eq!(felucca_master_gain(112), felucca_master_gain(113));
        assert_ne!(felucca_master_gain(102), felucca_master_gain(103));
        assert_eq!(felucca_master_gain(10), 0.0, "silent below pot 16");
        // the voice count: none up to six, then the power stays constant
        for n in 0..=6 {
            assert_eq!(felucca_voice_gain(n), 1.0);
        }
        for (n, want) in [(7, -0.669), (8, -1.249), (10, -2.218), (12, -3.010)] {
            assert!((db(felucca_voice_gain(n)) - want).abs() < 0.005, "{n} voices");
        }
        let mut quiet_voice = voice(31);
        for op in 0..6 {
            quiet_voice[op * 17 + 14] = 45;   // quiet enough that twelve of them do not clip at 16 bits (a clipped sum is not a linear gain)
        }
        let render = |output: Output, notes: &[u8]| {
            let mut s = Synth::new(44100.0, &quiet_voice).unwrap();
            s.set_output(output);
            for &n in notes {
                s.note_on(n, 100);
            }
            let mut out = vec![0i16; 4000];
            s.render(&mut out);
            out
        };
        assert_eq!(render(Output::Msfa, &[60]), render(Output::default(), &[60]), "msfa's level by default");
        let peak = |v: &[i16]| v.iter().map(|x| (*x as i32).abs()).max().unwrap() as f64;
        let (plain, loud) = (render(Output::Msfa, &[60]), render(Output::Felucca { pot: 1023 }, &[60]));
        assert!((peak(&loud) / peak(&plain) - felucca_master_gain(1023)).abs() < 0.003, "{} {}", peak(&loud), peak(&plain));
        assert!(render(Output::Felucca { pot: 0 }, &[60]).iter().all(|&x| x == 0), "a pot at 0 is silent");
        // twelve voices are 3 dB quieter than a plain sum of twelve (and a thirteenth note adds nothing: the 13th is refused by the allocation)
        let twelve: Vec<u8> = (50..62).collect();
        let (sum, mixed) = (render(Output::Msfa, &twelve), render(Output::Felucca { pot: 1023 }, &twelve));
        let rms = |v: &[i16]| (v.iter().map(|x| (*x as f64).powi(2)).sum::<f64>() / v.len() as f64).sqrt();
        assert!((db(rms(&mixed) / rms(&sum)) - db(felucca_master_gain(1023)) - db(felucca_voice_gain(12))).abs() < 0.2);
    }

    #[test]
    #[allow(clippy::needless_range_loop)]
    fn packing_is_the_inverse_of_unpacking() {
        let mut x = 0x1357_9bdf_2468_ace0u64;
        for _ in 0..200 {
            // a random voice with every field in its range
            let mut v = [0u8; 128];
            for op in 0..6 {
                for i in 0..11 {
                    x ^= x << 13; x ^= x >> 7; x ^= x << 17;
                    v[op * 17 + i] = (x % 100) as u8;
                }
                x ^= x << 13; x ^= x >> 7; x ^= x << 17;
                v[op * 17 + 11] = (x % 16) as u8;
                v[op * 17 + 12] = ((x >> 8) % 8) as u8 | ((((x >> 16) % 15) as u8) << 3);
                v[op * 17 + 13] = ((x >> 24) % 4) as u8 | ((((x >> 32) % 8) as u8) << 2);
                v[op * 17 + 14] = ((x >> 40) % 100) as u8;
                v[op * 17 + 15] = ((x >> 48) % 2) as u8 | ((((x >> 50) % 32) as u8) << 1);
                v[op * 17 + 16] = ((x >> 4) % 100) as u8;
            }
            x ^= x << 13; x ^= x >> 7; x ^= x << 17;
            for i in 102..110 { v[i] = ((x >> (i % 7)) % 100) as u8; }
            v[110] = (x % 32) as u8;
            v[111] = ((x >> 5) % 8) as u8 | ((((x >> 9) % 2) as u8) << 3);
            for i in 112..116 { v[i] = ((x >> (i % 9)) % 100) as u8; }
            v[116] = ((x >> 3) % 2) as u8 | ((((x >> 7) % 6) as u8) << 1) | ((((x >> 11) % 8) as u8) << 4);
            v[117] = 24;
            for i in 118..128 { v[i] = b'A' + (i as u8 % 26); }
            assert_eq!(pack_patch(&unpack_patch(&v)), v);
        }
    }

    #[test]
    fn the_stock_output_stage_is_the_measured_law() {
        let db = |g: f64| 20.0 * g.log10();
        assert!((db(stock_master_gain(1023)) - -2.14).abs() < 0.01);
        assert!((db(stock_master_gain(900)) - -3.25).abs() < 0.02);
        assert!((db(stock_master_gain(500)) - -8.36).abs() < 0.02);
        assert_eq!(stock_master_gain(9999), stock_master_gain(1023));
        for n in 0..=4 {
            assert_eq!(stock_voice_gain(n), 1.0);
        }
        for (n, want) in [(5, -0.969), (6, -1.761), (8, -3.010), (16, -6.021)] {
            assert!((db(stock_voice_gain(n)) - want).abs() < 0.005, "{n} voices");
        }
        // the low-cut: a high note is untouched, a 33 Hz one is 1.4 dB down, DC dies away
        let mut quiet_voice = voice(31);
        for op in 0..6 {
            quiet_voice[op * 17 + 14] = 45;
        }
        let level = |output: Output, note: u8| {
            let mut s = Synth::new(44100.0, &quiet_voice).unwrap();
            s.set_output(output);
            s.note_on(note, 100);
            let mut out = vec![0i16; 44100];
            s.render(&mut out);
            let tail = &out[22050..];
            (tail.iter().map(|x| (*x as f64).powi(2)).sum::<f64>() / tail.len() as f64).sqrt()
        };
        let flat = |note| level(Output::Msfa, note);
        let ratio_db = |note| db(level(Output::Stock { pot: 1023 }, note) / flat(note)) - db(stock_master_gain(1023));
        assert!(ratio_db(96).abs() < 0.05, "{}", ratio_db(96));
        assert!((ratio_db(24) - -1.4).abs() < 0.5, "{}", ratio_db(24));
    }

    #[test]
    fn amplitude_modulation_is_the_stock_engines_only() {
        // a patch with LFO amp depth 80, a square wave, and operator 1 at AMS 3
        let mut p = unpack_patch(&voice(31));
        p[137] = 20;
        p[139] = 0;
        p[140] = 80;
        p[141] = 1;
        p[142] = 3;
        let mut with_ams = p;
        for op in 0..6 {
            with_ams[op * 21 + 14] = 3;
        }
        let run = |patch: &[u8; 156], tuning: Tuning| {
            let mut s = Synth::new(44100.0, &pack_patch(patch)).unwrap();
            s.set_tuning(tuning);
            s.note_on(60, 100);
            let mut out = vec![0i16; 44100 * 2];
            s.render(&mut out);
            out
        };
        // msfa has none: AMS changes nothing, bit for bit
        assert_eq!(run(&p, Tuning::Msfa), run(&with_ams, Tuning::Msfa));
        // the stock engine swings the level between the two halves of the square wave by about 38 dB (depth 80, AMS 3)
        let a = run(&with_ams, Tuning::Stock);
        let rms = |x: &[i16]| (x.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / x.len() as f64).sqrt().max(1e-9);
        let windows: Vec<f64> = a.chunks(4410).map(|w| 20.0 * rms(w).log10()).collect();
        let (hi, lo) = (windows.iter().cloned().fold(-1e9, f64::max), windows.iter().cloned().fold(1e9, f64::min));
        assert!(hi - lo > 10.0, "swing {}", hi - lo);
        // the table: nothing at 0, monotone, and AMS scales the depth
        assert_eq!(am_attenuation_db(80, 0, 1.0), 0.0);
        assert!((am_attenuation_db(50, 3, 1.0) - 8.98).abs() < 0.01);
        assert!((am_attenuation_db(80, 2, 1.0) - am_attenuation_db(34, 3, 1.0)).abs() < 0.3);
    }

    #[test]
    fn refuses_a_bad_sample_rate() {
        assert!(Tables::new(0.0).is_err());
        assert!(Tables::new(f64::NAN).is_err());
        assert!(Tables::new(1e9).is_err());
        assert!(Tables::new(44100.0).is_ok());
    }

    #[test]
    fn a_voice_survives_the_sysex_round_trip_and_its_parameters_are_named() {
        let mut v = [0u8; 128];
        for (i, b) in v.iter_mut().enumerate() {
            *b = (i * 7 % 90) as u8;
        }
        v[111] = 0x0d; // oks 5, fb... in range
        v[110] = 31;
        for (i, c) in b"INIT VOICE".iter().enumerate() {
            v[118 + i] = *c;
        }
        // the random bytes put some fields out of range; one pass through packing leaves a voice a DX7 could hold
        let p = unpack_patch(&pack_patch(&unpack_patch(&v)));
        let syx = vced_sysex(&p, 3);
        assert_eq!(syx.len(), 163);
        assert_eq!(&syx[..6], &[0xF0, 0x43, 3, 0, 1, 0x1B]);
        assert_eq!(syx[162], 0xF7);
        assert_eq!(parse_vced_sysex(&syx), Some(p));
        assert_eq!(voice_name(&p), "INIT VOICE");
        let mut bad = syx.clone();
        bad[20] ^= 1;
        assert_eq!(parse_vced_sysex(&bad), None, "the checksum catches a changed byte");
        assert_eq!(parse_vced_sysex(&syx[..100]), None);
        assert_eq!(param_name(0), "OP6 EG R1");
        assert_eq!(param_name(125), "OP1 DETUNE");
        assert_eq!(param_name(134), "ALGORITHM");
        assert_eq!(param_name(144), "TRANSPOSE");
        assert_eq!(param_name(145), "NAME 1");
        assert_eq!(param_name(155), "");
    }

    #[test]
    fn the_stock_velocity_curve_rises_and_is_msfas_at_the_top() {
        assert!(STOCK_VELOCITY_DATA.windows(2).all(|w| w[0] <= w[1]), "the curve never falls");
        assert_eq!(STOCK_VELOCITY_DATA[127], 254);
        // the stock reference is 255: full velocity changes nothing, and each step down is quieter, at every sensitivity
        for sens in 1..=7 {
            assert_eq!(scale_velocity(127, sens, true), 0);
            assert!(scale_velocity(100, sens, true) <= scale_velocity(127, sens, true));
            assert!(scale_velocity(40, sens, true) <= scale_velocity(100, sens, true));
        }
    }

    #[test]
    fn carriers_of_the_algorithms() {
        // the DX7's: algorithm 1 has two carriers, 5 three, 32 six
        assert_eq!(carriers(0), 2);
        assert_eq!(carriers(4), 3);
        assert_eq!(carriers(31), 6);
    }
}
