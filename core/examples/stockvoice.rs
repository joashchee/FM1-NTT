//! A stock FM-1 preset's parameters, by number (1 to 128), as `port::stock_bank` reads them from the running machine: each operator's ratio, detune and level, the
//! algorithm, feedback, the pitch EG and the LFO. Local only (M-VAVE's firmware).   cargo run --release --example stockvoice -- docs/FM-1.fwsc 6 128
use fm1ntt::fm6::{unpack_patch, PatchVoice};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let pkg = std::fs::read(&a[1]).expect("the stock package");
    let (p, _) = fm1ntt::port::port_stock(&pkg, "Stock FM-1 (local)", "FM-1.fwsc", "MIT").expect("the bank");
    for n in a[2..].iter().filter_map(|s| s.parse::<usize>().ok()) {
        let v = PatchVoice::from_patch(&unpack_patch(&p.voices[n - 1]));
        println!("{n} {:?}: algorithm {} feedback {} transpose {}", v.name_text(), v.algorithm + 1, v.feedback, v.transpose);
        for (i, o) in v.ops.iter().enumerate() {
            println!("  OP{} {} coarse {} fine {} detune {:+} level {} vel {} ams {} rate-scale {} rates {:?} levels {:?}", i + 1, if o.fixed { "FIXED" } else { "ratio" }, o.freq_coarse, o.freq_fine, i32::from(o.detune) - 7, o.output_level, o.key_vel_sens, o.amp_mod_sens, o.rate_scale, o.rates, o.levels);
        }
        println!("  pitch EG rates {:?} levels {:?}; LFO speed {} delay {} PMD {} AMD {} sync {} wave {} PMS {}", v.pitch_rates, v.pitch_levels, v.lfo_speed, v.lfo_delay, v.lfo_pm_depth, v.lfo_am_depth, v.lfo_sync, v.lfo_wave, v.lfo_pm_sens);
    }
}
