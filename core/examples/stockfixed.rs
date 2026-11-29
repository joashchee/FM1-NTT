//! Do the stock presets whose port does not match (6 and 128) differ because of their fixed-frequency operators? For each, the preset as it is and with every fixed
//! operator switched to ratio mode (the DX7's OSC MODE, voice parameter (6 - k) * 21 + 17 for OPk), written into the firmware by SysEx after its Program Change and into
//! the port's voice the same way; the firmware's note and the port's are compared (level, pitch). Local only (M-VAVE's firmware).
//!   cargo run --release --example stockfixed -- docs/FM-1.fwsc [PRESET...]
use fm1ntt::engine::{Engine, Fm6Engine};
use fm1ntt::fm6::{pack_patch, unpack_patch};
use fm1ntt::verify::{self, Step};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let pkg = std::fs::read(&a[1]).expect("the stock package");
    let presets: Vec<usize> = if a.len() > 2 { a[2..].iter().filter_map(|s| s.parse().ok()).collect() } else { vec![6, 128, 1] };
    let (p, _) = fm1ntt::port::port_stock(&pkg, "Stock FM-1 (local)", "FM-1.fwsc", "MIT").expect("the bank");
    for n in presets {
        let packed = p.voices[n - 1];
        let mut patch = unpack_patch(&packed);
        let fixed: Vec<usize> = (1..=6).filter(|k| patch[(6 - k) * 21 + 17] != 0).collect();
        for (label, ratio) in [("as it is", false), ("fixed operators to ratio", true)] {
            let mut steps = Vec::new();
            let mut voice = packed;
            if ratio {
                if fixed.is_empty() {
                    continue;
                }
                for &k in &fixed {
                    let param = ((6 - k) * 21 + 17) as u16;
                    steps.push(Step::Param(param, 0));
                    patch[param as usize] = 0;
                }
                voice = pack_patch(&patch);
            }
            let reference = verify::emulator_note(&pkg, 0, Some((n - 1) as u8), &steps, 60, 100, 2.0).expect("the firmware's note");
            let mut e = Fm6Engine::new(44_100.0, &voice).expect("the port's engine");
            for &(id, val) in &p.params {
                e.set(id, val);
            }
            let native = verify::render_note(&mut e, 60, 100, 2.0);
            let k = reference.len().min(native.len());
            let c = verify::compare(&reference[..k], &native[..k], 60, 100);
            let rms = |x: &[f64]| (x.iter().map(|v| v * v).sum::<f64>() / x.len().max(1) as f64).sqrt();
            println!("  firmware rms {:.5}, port rms {:.5}", rms(&reference), rms(&native));
            println!("preset {n} (fixed operators {fixed:?}), {label}: level {:+.2} dB, pitch {:?} cents", c.level_db, c.pitch_cents.map(|x| (x * 10.0).round() / 10.0));
        }
    }
}
