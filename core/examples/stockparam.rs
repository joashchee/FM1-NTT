//! A stock preset on the firmware and on its port with the same voice-parameter writes on both sides (`PARAM=VALUE`, the DX7's voice parameter numbers 0 to 155,
//! by SysEx into the firmware after its Program Change, into the port's voice directly): the level difference over the whole note and over each quarter of it, so
//! where a difference grows shows. Local only (M-VAVE's firmware).   cargo run --release --example stockparam -- docs/FM-1.fwsc PRESET [PARAM=VALUE...]
use fm1ntt::engine::{Engine, Fm6Engine};
use fm1ntt::fm6::{pack_patch, unpack_patch};
use fm1ntt::verify::{self, Step};

fn db(x: &[f64]) -> f64 {
    10.0 * (x.iter().map(|v| v * v).sum::<f64>() / x.len().max(1) as f64).max(1e-20).log10()
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let pkg = std::fs::read(&a[1]).expect("the stock package");
    let n: usize = a[2].parse().expect("a preset number, 1 to 128");
    let (p, _) = fm1ntt::port::port_stock(&pkg, "Stock FM-1 (local)", "FM-1.fwsc", "MIT").expect("the bank");
    let mut patch = unpack_patch(&p.voices[n - 1]);
    let mut steps = Vec::new();
    for kv in &a[3..] {
        let (k, v) = kv.split_once('=').expect("PARAM=VALUE");
        let (k, v): (u16, u8) = (k.parse().unwrap(), v.parse().unwrap());
        steps.push(Step::Param(k, v));
        patch[usize::from(k.min(155))] = v;
    }
    let voice = pack_patch(&patch);
    let fw = verify::emulator_note(&pkg, 0, Some((n - 1) as u8), &steps, 60, 100, 2.0).expect("the firmware's note");
    let mut e = Fm6Engine::new(44_100.0, &voice).expect("the port");
    for &(id, val) in &p.params {
        e.set(id, val);
    }
    // PORT_SHIFT=n: the port plays note 60 + n (to try the voice's transpose, which msfa and fm6 do not apply)
    let shift: i32 = std::env::var("PORT_SHIFT").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    let port = verify::render_note(&mut e, (60 + shift).clamp(0, 127) as u8, 100, 2.0);
    let k = fw.len().min(port.len());
    let (fw, port) = (&fw[..k], &port[..k]);
    let q = k / 4;
    let quarters: Vec<String> = (0..4).map(|i| format!("{:+.1}", db(&port[i * q..(i + 1) * q]) - db(&fw[i * q..(i + 1) * q]))).collect();
    let zc = |x: &[f64]| x.windows(2).filter(|w| (w[0] < 0.0) != (w[1] < 0.0)).count();
    println!("  zero crossings over the note: firmware {}, port {}", zc(fw), zc(port));
    println!("preset {n} {:?}: whole {:+.2} dB (firmware {:.1} dBFS), quarters {} dB", &a[3..], db(port) - db(fw), db(fw), quarters.join(" "));
}
