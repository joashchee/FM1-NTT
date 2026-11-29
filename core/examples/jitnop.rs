//! The benchmark loops (`bench.rs`) with the native JIT's counters: how fast each runs interpreted and compiled, and the share of instructions
//! the compiled code ran. The loop skip is off, as in the benchmark. `cargo run --release --example jitnop`
use fm1ntt::bench;
use fm1ntt::machine::Machine;
use std::time::Instant;

fn run(img: Vec<u8>, jit: bool, profile: bool, insns: u64) -> (f64, String) {
    let mut m = Machine::from_raw(img, bench::ENTRY).unwrap();
    m.set_loop_skip(false);
    m.set_jit(jit);
    m.set_jit_profile(profile);
    let mut out = vec![0i16; 1024];
    let t = Instant::now();
    let mut done = 0u64;
    while done < insns {
        m.render(&mut out, 1_000_000);
        done = m.cpu_view(0).unwrap().insns;
    }
    (done as f64 / t.elapsed().as_secs_f64() / 1e6, m.jit_report())
}

fn main() {
    println!("native JIT available: {}", fm1ntt::machine::native_jit_available());
    for (name, img) in [("nop", bench::nop_loop_image()), ("add", bench::add_loop_image())] {
        let (i, _) = run(img.clone(), false, false, 200_000_000);
        let (j, _) = run(img.clone(), true, false, 1_000_000_000);
        let (_, rep) = run(img, true, true, 50_000_000);
        println!("{name}: interpreter {i:.0} Minsn/s, JIT {j:.0} Minsn/s ({:.1}x)\n  {rep}", j / i);
    }
}
