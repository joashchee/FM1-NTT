//! The C face of the two sound engines (`fm1ntt.h`): `fm6` (a DX7 voice played from the keys) and the sampler (a WAV on the keys, or a drum kit). Every function tolerates
//! null, reads only what its length says, bounds every size, and never unwinds. A handle is made by `_new` and freed by `_free`; failures say why in `fm1ntt_error`.

use crate::capi::set_error;
use crate::fm6::{self, Output, Synth, Tuning};
use crate::sampler::{parse_wav, Kit, Sampler};
use std::ffi::c_int;

/// The most frames one render call may ask for.
const MAX_FRAMES: usize = 1 << 20;

/// The synth, its sample rate, and where queued messages fall in a buffer (`fm1ntt_fm6_render_events`).
pub struct Fm6Handle(Synth, f64, crate::evq::Clock);

/// A plain test voice (a 99-level sine on operator 1, algorithm 32, full-rate envelope) for a handle made without one.
fn init_voice() -> [u8; 128] {
    let mut p = [0u8; 156];
    for op in 0..6 {
        let o = op * 21;
        p[o..o + 4].copy_from_slice(&[99, 99, 99, 99]);
        p[o + 4..o + 7].copy_from_slice(&[99, 99, 99]);
        p[o + 18] = 1;
        p[o + 16] = if op == 5 { 99 } else { 0 };
    }
    p[126..130].copy_from_slice(&[99, 99, 99, 99]);
    p[130..134].copy_from_slice(&[50, 50, 50, 50]);
    p[134] = 31;
    p[137] = 35;
    p[142] = 0;
    for (i, c) in b"INIT VOICE".iter().enumerate() {
        p[145 + i] = *c;
    }
    p[155] = 0x3f;
    fm6::pack_patch(&p)
}

/// A DX7-voice synth at `sample_rate` (8000 to 192000), playing the 128-byte packed voice at `voice` (null for a plain sine), or null with the reason in `fm1ntt_error`.
///
/// # Safety
/// `voice` is null or points at 128 readable bytes.
#[no_mangle]
pub unsafe extern "C" fn fm1ntt_fm6_new(sample_rate: f64, voice: *const u8) -> *mut Fm6Handle {
    let v: [u8; 128] = if voice.is_null() { init_voice() } else { std::slice::from_raw_parts(voice, 128).try_into().unwrap_or([0; 128]) };
    match Synth::new(sample_rate, &v) {
        Ok(s) => {
            set_error(None);
            Box::into_raw(Box::new(Fm6Handle(s, sample_rate, crate::evq::Clock::new())))
        }
        Err(e) => {
            set_error(Some(e.to_string()));
            std::ptr::null_mut()
        }
    }
}

/// # Safety
/// `h` is null or from `fm1ntt_fm6_new`, and not used afterwards.
#[no_mangle]
pub unsafe extern "C" fn fm1ntt_fm6_free(h: *mut Fm6Handle) {
    if !h.is_null() {
        drop(Box::from_raw(h));
    }
}

/// Plays the voice in a 163-byte DX7 single-voice sysex dump (what `fm6::vced_sysex` writes, what the DX7 and DX747 take). 0 on success, -1 when it is not one.
///
/// # Safety
/// `h` is live and `bytes` points at `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn fm1ntt_fm6_set_voice_sysex(h: *mut Fm6Handle, bytes: *const u8, len: usize) -> c_int {
    let (Some(h), false) = (h.as_mut(), bytes.is_null()) else { return -1 };
    match fm6::parse_vced_sysex(std::slice::from_raw_parts(bytes, len)) {
        Some(p) => {
            h.0.set_voice(&fm6::pack_patch(&p));
            0
        }
        None => set_error(Some("not a DX7 single-voice dump".into())),
    }
}

/// The output stage: 0 msfa's own level, 1 Felucca's with the master pot (0 to 1023), 2 the stock firmware's. Tuning: 0 msfa's, 1 Felucca's (with `dtun`, 0 to 99), 2 the stock engine's.
///
/// # Safety
/// `h` is null or live.
#[no_mangle]
pub unsafe extern "C" fn fm1ntt_fm6_set_model(h: *mut Fm6Handle, output: c_int, pot: c_int, tuning: c_int, dtun: c_int) {
    if let Some(h) = h.as_mut() {
        let pot = pot.clamp(0, 1023) as u16;
        h.0.set_output(match output {
            1 => Output::Felucca { pot },
            2 => Output::Stock { pot },
            _ => Output::Msfa,
        });
        h.0.set_tuning(match tuning {
            1 => Tuning::Felucca { dtun: dtun.clamp(0, 99) as u8 },
            2 => Tuning::Stock,
            _ => Tuning::Msfa,
        });
    }
}

/// # Safety
/// `h` is null or live.
#[no_mangle]
pub unsafe extern "C" fn fm1ntt_fm6_note_on(h: *mut Fm6Handle, note: c_int, velocity: c_int) {
    if let Some(h) = h.as_mut() {
        h.0.note_on(note.clamp(0, 127) as u8, velocity.clamp(0, 127) as u8);
    }
}

/// # Safety
/// `h` is null or live.
#[no_mangle]
pub unsafe extern "C" fn fm1ntt_fm6_note_off(h: *mut Fm6Handle, note: c_int) {
    if let Some(h) = h.as_mut() {
        h.0.note_off(note.clamp(0, 127) as u8);
    }
}

/// The pitch wheel, 0 to 16383 (8192 is centre).
///
/// # Safety
/// `h` is null or live.
#[no_mangle]
pub unsafe extern "C" fn fm1ntt_fm6_pitch_bend(h: *mut Fm6Handle, value: c_int) {
    if let Some(h) = h.as_mut() {
        h.0.set_pitch_bend(value);
    }
}

/// # Safety
/// `h` is null or live.
#[no_mangle]
pub unsafe extern "C" fn fm1ntt_fm6_all_off(h: *mut Fm6Handle) {
    if let Some(h) = h.as_mut() {
        h.0.all_off();
    }
}

/// Renders `frames` mono samples. Returns the frames written (0 for a null handle or buffer, or more than 1 << 20 frames).
///
/// # Safety
/// `h` is live and `out` has room for `frames` samples.
#[no_mangle]
pub unsafe extern "C" fn fm1ntt_fm6_render(h: *mut Fm6Handle, out: *mut i16, frames: usize) -> usize {
    let (Some(h), false) = (h.as_mut(), out.is_null()) else { return 0 };
    if frames > MAX_FRAMES {
        return 0;
    }
    h.0.render(std::slice::from_raw_parts_mut(out, frames));
    frames
}

/// Mono, `frames` samples, with the MIDI of `q` that falls in this buffer applied at its own frame: note on and off (any channel), and all notes off (CC 120 and 123).
/// `now_us` is the host's clock at the call, the clock the pusher stamped with; no lock is shared with the pusher. The frames written (0 for more than 1 << 20, or a null).
///
/// # Safety
/// `out` has room for `frames` samples; `h` and `q` are null or live; only the calling thread consumes `q`.
#[no_mangle]
pub unsafe extern "C" fn fm1ntt_fm6_render_events(h: *mut Fm6Handle, q: *const crate::capi_inst::EvqHandle, now_us: u64, out: *mut i16, frames: usize) -> usize {
    let (Some(h), Some(q), false) = (h.as_mut(), q.as_ref(), out.is_null()) else { return 0 };
    if frames > MAX_FRAMES {
        return 0;
    }
    let out = std::slice::from_raw_parts_mut(out, frames);
    let (start, per_us) = h.2.window(now_us, frames, h.1);
    let mut at = 0usize;
    while let Some(m) = q.0.peek() {
        let off = (m.ts_us as f64 - start) * per_us;
        if off >= frames as f64 {
            break;
        }
        q.0.pop();
        let frame = (off.max(0.0) as usize).max(at).min(frames);
        if frame > at {
            h.0.render(&mut out[at..frame]);
            at = frame;
        }
        if m.kind != crate::evq::Kind::Midi || m.len < 2 {
            continue;
        }
        let b = &m.bytes[..usize::from(m.len)];
        match (b[0] & 0xF0, b.get(1).copied().unwrap_or(0) & 0x7F, b.get(2).copied().unwrap_or(0) & 0x7F) {
            (0x90, n, v) if v > 0 => h.0.note_on(n, v),
            (0x80 | 0x90, n, _) => h.0.note_off(n),
            (0xB0, 120 | 123, _) => h.0.all_off(),
            _ => {}
        }
    }
    h.0.render(&mut out[at..]);
    frames
}

/// Voices that still sound.
///
/// # Safety
/// `h` is null or live.
#[no_mangle]
pub unsafe extern "C" fn fm1ntt_fm6_sounding(h: *const Fm6Handle) -> usize {
    h.as_ref().map_or(0, |h| h.0.live_voices())
}

/// The built-in voices (`factory.rs`): up to `max` of them written to `out` (128 bytes each), the count. For the preview when a firmware has no banks of its own.
///
/// # Safety
/// `out` is null or has room for `max` times 128 bytes.
#[no_mangle]
pub unsafe extern "C" fn fm1ntt_factory_voices(out: *mut u8, max: usize) -> usize {
    if out.is_null() {
        return 0;
    }
    let v = crate::factory::voices();
    let n = v.len().min(max);
    for (i, b) in v.iter().take(n).enumerate() {
        std::ptr::copy_nonoverlapping(b.as_ptr(), out.add(i * 128), 128);
    }
    n
}

/// The packed voices (128 bytes each) in a `.syx` file's DX7 bulk and single-voice dumps (`fm6::parse_syx`), written one after another into `out`, at most `max`; the count
/// (0 when there are none or `bytes` / `out` is null).
///
/// # Safety
/// `bytes` points at `len` readable bytes and `out` has room for `128 * max`.
#[no_mangle]
pub unsafe extern "C" fn fm1ntt_syx_voices(bytes: *const u8, len: usize, out: *mut u8, max: usize) -> usize {
    if bytes.is_null() || out.is_null() {
        return 0;
    }
    let v = crate::fm6::parse_syx(std::slice::from_raw_parts(bytes, len));
    let n = v.len().min(max);
    for (i, b) in v.iter().take(n).enumerate() {
        std::ptr::copy_nonoverlapping(b.as_ptr(), out.add(i * 128), 128);
    }
    n
}

/// The packed voices (128 bytes each) in the banks of the `.fwsc` package at `pkg`, written one after another into `out`, at most `max` of them; the count (0 when it is not a package
/// or holds no bank of 8 voices in a row: `fm1ntt_error` says which).
///
/// # Safety
/// `pkg` points at `len` readable bytes and `out` has room for `128 * max`.
#[no_mangle]
pub unsafe extern "C" fn fm1ntt_package_voices(pkg: *const u8, len: usize, out: *mut u8, max: usize) -> usize {
    if pkg.is_null() || out.is_null() || max == 0 {
        return 0;
    }
    match crate::extract::voices(std::slice::from_raw_parts(pkg, len), 8) {
        Ok(v) => {
            set_error(None);
            let n = v.len().min(max);
            for (i, voice) in v.iter().take(n).enumerate() {
                std::ptr::copy_nonoverlapping(voice.as_ptr(), out.add(i * 128), 128);
            }
            n
        }
        Err(e) => {
            set_error(Some(e.to_string()));
            0
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The sampler: one sample on the keys

pub struct SamplerHandle(Sampler);

/// A sampler playing the WAV file at `wav` (8 or 16-bit PCM or IMA ADPCM, a `smpl` loop honoured) at `out_rate`, sounding the sample's own pitch at MIDI note `root`; null with the
/// reason in `fm1ntt_error` when the file is not one.
///
/// # Safety
/// `wav` points at `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn fm1ntt_sampler_new(wav: *const u8, len: usize, out_rate: f64, root: c_int) -> *mut SamplerHandle {
    if wav.is_null() {
        set_error(Some("no data".into()));
        return std::ptr::null_mut();
    }
    match parse_wav(std::slice::from_raw_parts(wav, len)).and_then(|s| Sampler::new(s, out_rate, root.clamp(0, 127) as u8)) {
        Ok(s) => {
            set_error(None);
            Box::into_raw(Box::new(SamplerHandle(s)))
        }
        Err(e) => {
            set_error(Some(e.to_string()));
            std::ptr::null_mut()
        }
    }
}

/// # Safety
/// `h` is null or from `fm1ntt_sampler_new`, and not used afterwards.
#[no_mangle]
pub unsafe extern "C" fn fm1ntt_sampler_free(h: *mut SamplerHandle) {
    if !h.is_null() {
        drop(Box::from_raw(h));
    }
}

/// # Safety
/// `h` is null or live.
#[no_mangle]
pub unsafe extern "C" fn fm1ntt_sampler_note_on(h: *mut SamplerHandle, note: c_int, velocity: c_int) {
    if let Some(h) = h.as_mut() {
        h.0.note_on(note.clamp(0, 127) as u8, velocity.clamp(0, 127) as u8);
    }
}

/// # Safety
/// `h` is null or live.
#[no_mangle]
pub unsafe extern "C" fn fm1ntt_sampler_note_off(h: *mut SamplerHandle, note: c_int) {
    if let Some(h) = h.as_mut() {
        h.0.note_off(note.clamp(0, 127) as u8);
    }
}

/// # Safety
/// `h` is null or live.
#[no_mangle]
pub unsafe extern "C" fn fm1ntt_sampler_all_off(h: *mut SamplerHandle) {
    if let Some(h) = h.as_mut() {
        h.0.all_off();
    }
}

/// Renders `frames` mono samples; the frames written (0 for null or more than 1 << 20).
///
/// # Safety
/// `h` is live and `out` has room for `frames` samples.
#[no_mangle]
pub unsafe extern "C" fn fm1ntt_sampler_render(h: *mut SamplerHandle, out: *mut i16, frames: usize) -> usize {
    let (Some(h), false) = (h.as_mut(), out.is_null()) else { return 0 };
    if frames > MAX_FRAMES {
        return 0;
    }
    h.0.render(std::slice::from_raw_parts_mut(out, frames));
    frames
}

// ---------------------------------------------------------------------------------------------------------------
// The drum kit

pub struct KitHandle(Kit);

/// An empty drum kit at `out_rate`, or null. `ceiling` is the limiter's peak as a fraction of full scale (0 for none; X0X's is 0.4).
///
/// # Safety
/// Always safe to call.
#[no_mangle]
pub unsafe extern "C" fn fm1ntt_kit_new(out_rate: f64, ceiling: f64) -> *mut KitHandle {
    match Kit::new(out_rate) {
        Ok(mut k) => {
            if ceiling > 0.0 {
                k.set_ceiling(Some(ceiling), 0.05);
            }
            set_error(None);
            Box::into_raw(Box::new(KitHandle(k)))
        }
        Err(e) => {
            set_error(Some(e.to_string()));
            std::ptr::null_mut()
        }
    }
}

/// # Safety
/// `h` is null or from `fm1ntt_kit_new`, and not used afterwards.
#[no_mangle]
pub unsafe extern "C" fn fm1ntt_kit_free(h: *mut KitHandle) {
    if !h.is_null() {
        drop(Box::from_raw(h));
    }
}

/// Puts the WAV file at `wav` on `note`; striking it cuts the `n_chokes` notes at `chokes` (null for none). 0 on success, else -1 with the reason in `fm1ntt_error`.
///
/// # Safety
/// `h` is live, `wav` points at `len` readable bytes and `chokes` at `n_chokes` bytes (or is null).
#[no_mangle]
pub unsafe extern "C" fn fm1ntt_kit_add_wav(h: *mut KitHandle, note: c_int, wav: *const u8, len: usize, chokes: *const u8, n_chokes: usize) -> c_int {
    let (Some(h), false) = (h.as_mut(), wav.is_null()) else { return -1 };
    let ch: &[u8] = if chokes.is_null() { &[] } else { std::slice::from_raw_parts(chokes, n_chokes.min(128)) };
    match parse_wav(std::slice::from_raw_parts(wav, len)).and_then(|s| h.0.add(note.clamp(0, 127) as u8, s, ch)) {
        Ok(()) => set_error(None),
        Err(e) => set_error(Some(e.to_string())),
    }
}

/// # Safety
/// `h` is null or live.
#[no_mangle]
pub unsafe extern "C" fn fm1ntt_kit_note_on(h: *mut KitHandle, note: c_int, velocity: c_int) {
    if let Some(h) = h.as_mut() {
        h.0.note_on(note.clamp(0, 127) as u8, velocity.clamp(0, 127) as u8);
    }
}

/// # Safety
/// `h` is null or live.
#[no_mangle]
pub unsafe extern "C" fn fm1ntt_kit_all_off(h: *mut KitHandle) {
    if let Some(h) = h.as_mut() {
        h.0.all_off();
    }
}

/// Renders `frames` mono samples; the frames written (0 for null or more than 1 << 20).
///
/// # Safety
/// `h` is live and `out` has room for `frames` samples.
#[no_mangle]
pub unsafe extern "C" fn fm1ntt_kit_render(h: *mut KitHandle, out: *mut i16, frames: usize) -> usize {
    let (Some(h), false) = (h.as_mut(), out.is_null()) else { return 0 };
    if frames > MAX_FRAMES {
        return 0;
    }
    h.0.render(std::slice::from_raw_parts_mut(out, frames));
    frames
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(rate: u32, data: &[i16]) -> Vec<u8> {
        let mut b = Vec::new();
        let n = data.len() * 2;
        b.extend(b"RIFF");
        b.extend((36 + n as u32).to_le_bytes());
        b.extend(b"WAVEfmt ");
        b.extend(16u32.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(rate.to_le_bytes());
        b.extend((rate * 2).to_le_bytes());
        b.extend(2u16.to_le_bytes());
        b.extend(16u16.to_le_bytes());
        b.extend(b"data");
        b.extend((n as u32).to_le_bytes());
        for s in data {
            b.extend(s.to_le_bytes());
        }
        b
    }

    fn rms(x: &[i16]) -> f64 {
        (x.iter().map(|&v| (v as f64).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt()
    }

    #[test]
    fn a_package_without_banks_gives_no_voices() {
        unsafe {
            let mut out = [0u8; 256];
            assert_eq!(fm1ntt_package_voices(std::ptr::null(), 0, out.as_mut_ptr(), 2), 0);
            assert_eq!(fm1ntt_package_voices([1u8, 2, 3].as_ptr(), 3, out.as_mut_ptr(), 2), 0);
            assert_eq!(fm1ntt_package_voices([1u8, 2, 3].as_ptr(), 3, out.as_mut_ptr(), 0), 0);
        }
    }

    #[test]
    fn fm6_takes_queued_midi_at_its_own_frame() {
        use crate::capi_inst::{fm1ntt_evq_free, fm1ntt_evq_len, fm1ntt_evq_new, fm1ntt_evq_push};
        unsafe {
            let h = fm1ntt_fm6_new(44100.0, std::ptr::null());
            let q = fm1ntt_evq_new(16);
            let mut out = vec![0i16; 441];
            assert_eq!(fm1ntt_fm6_render_events(h, q, 100_000, out.as_mut_ptr(), 441), 441); // starts the clock: 441 frames end at 100 ms
            assert!(out.iter().all(|&x| x == 0));
            let on = [0x90u8, 69, 127];
            assert_eq!(fm1ntt_evq_push(q, 105_000, on.as_ptr(), 3), 0); // half way through the next 10 ms buffer
            assert_eq!(fm1ntt_fm6_render_events(h, q, 110_000, out.as_mut_ptr(), 441), 441);
            assert!(out[..200].iter().all(|&x| x == 0), "silent before its frame");
            assert!(out[240..].iter().any(|&x| x != 0), "sounds from its frame");
            assert_eq!(fm1ntt_evq_len(q), 0);
            let off = [0xB0u8, 123, 0];
            fm1ntt_evq_push(q, 110_000, off.as_ptr(), 3);
            for k in 0..200u64 {
                fm1ntt_fm6_render_events(h, q, 120_000 + k * 10_000, out.as_mut_ptr(), 441);
            }
            assert_eq!(fm1ntt_fm6_sounding(h), 0, "all notes off: released, and silent after the release");
            assert_eq!(fm1ntt_fm6_render_events(std::ptr::null_mut(), q, 0, out.as_mut_ptr(), 4), 0);
            assert_eq!(fm1ntt_fm6_render_events(h, std::ptr::null(), 0, out.as_mut_ptr(), 4), 0);
            assert_eq!(fm1ntt_fm6_render_events(h, q, 0, std::ptr::null_mut(), 4), 0);
            fm1ntt_evq_free(q);
            fm1ntt_fm6_free(h);
        }
    }

    #[test]
    fn fm6_through_the_c_face() {
        unsafe {
            assert!(fm1ntt_fm6_new(100.0, std::ptr::null()).is_null());
            let h = fm1ntt_fm6_new(44100.0, std::ptr::null());
            assert!(!h.is_null());
            let mut out = vec![0i16; 4410];
            assert_eq!(fm1ntt_fm6_render(h, out.as_mut_ptr(), out.len()), out.len());
            assert!(out.iter().all(|&x| x == 0), "silent until a note");
            fm1ntt_fm6_note_on(h, 69, 100);
            assert_eq!(fm1ntt_fm6_sounding(h), 1);
            fm1ntt_fm6_render(h, out.as_mut_ptr(), out.len());
            assert!(rms(&out) > 100.0, "the plain voice sounds: {}", rms(&out));
            fm1ntt_fm6_set_model(h, 2, 900, 2, 0);
            fm1ntt_fm6_pitch_bend(h, 99999);
            fm1ntt_fm6_note_off(h, 69);
            fm1ntt_fm6_all_off(h);
            assert_eq!(fm1ntt_fm6_render(h, out.as_mut_ptr(), 1 << 21), 0);
            assert_eq!(fm1ntt_fm6_render(h, std::ptr::null_mut(), 8), 0);
            let sx = fm6::vced_sysex(&fm6::unpack_patch(&init_voice()), 0);
            assert_eq!(fm1ntt_fm6_set_voice_sysex(h, sx.as_ptr(), sx.len()), 0);
            assert_eq!(fm1ntt_fm6_set_voice_sysex(h, sx.as_ptr(), 10), -1);
            assert_eq!(fm1ntt_fm6_set_voice_sysex(std::ptr::null_mut(), sx.as_ptr(), sx.len()), -1);
            fm1ntt_fm6_free(h);
            fm1ntt_fm6_free(std::ptr::null_mut());
            fm1ntt_fm6_note_on(std::ptr::null_mut(), 60, 100);
            assert_eq!(fm1ntt_fm6_sounding(std::ptr::null()), 0);
        }
    }

    #[test]
    fn the_sampler_and_the_kit_through_the_c_face() {
        let tone: Vec<i16> = (0..8000).map(|i| (8000.0 * (i as f64 * 0.1).sin()) as i16).collect();
        let w = wav(22050, &tone);
        unsafe {
            assert!(fm1ntt_sampler_new(std::ptr::null(), 0, 44100.0, 60).is_null());
            assert!(fm1ntt_sampler_new([1u8, 2, 3].as_ptr(), 3, 44100.0, 60).is_null());
            let s = fm1ntt_sampler_new(w.as_ptr(), w.len(), 44100.0, 60);
            assert!(!s.is_null());
            let mut out = vec![0i16; 2205];
            fm1ntt_sampler_note_on(s, 60, 127);
            assert_eq!(fm1ntt_sampler_render(s, out.as_mut_ptr(), out.len()), out.len());
            assert!(rms(&out) > 100.0);
            fm1ntt_sampler_note_off(s, 60);
            fm1ntt_sampler_all_off(s);
            assert_eq!(fm1ntt_sampler_render(s, out.as_mut_ptr(), 1 << 21), 0);
            fm1ntt_sampler_free(s);
            fm1ntt_sampler_free(std::ptr::null_mut());

            assert!(fm1ntt_kit_new(10.0, 0.4).is_null());
            let k = fm1ntt_kit_new(44100.0, 0.4);
            assert!(!k.is_null());
            let open = [46u8];
            assert_eq!(fm1ntt_kit_add_wav(k, 46, w.as_ptr(), w.len(), std::ptr::null(), 0), 0);
            assert_eq!(fm1ntt_kit_add_wav(k, 42, w.as_ptr(), w.len(), open.as_ptr(), 1), 0);
            assert_eq!(fm1ntt_kit_add_wav(k, 36, [0u8; 4].as_ptr(), 4, std::ptr::null(), 0), -1);
            fm1ntt_kit_note_on(k, 46, 127);
            fm1ntt_kit_render(k, out.as_mut_ptr(), out.len());
            assert!(rms(&out) > 100.0);
            assert!(out.iter().all(|&x| (x as f64).abs() <= 0.4 * 32768.0 + 2.0));
            fm1ntt_kit_all_off(k);
            fm1ntt_kit_free(k);
            fm1ntt_kit_free(std::ptr::null_mut());
            assert_eq!(fm1ntt_kit_add_wav(std::ptr::null_mut(), 1, w.as_ptr(), w.len(), std::ptr::null(), 0), -1);
        }
    }
}
