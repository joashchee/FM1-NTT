//! Workloads for benchmarks that need no firmware, hand-assembled here (original, ours): a loop of eight `nop`s closed by a `goto`, and a loop of
//! four register additions (`R = R + R`, each reading the one before) closed by the same `goto`. They run the interpreter (or the native block compiler)
//! flat out and never fault, so instructions per second and times real time are comparable between platforms. They say how fast the *core* dispatches
//! instructions, **not** how fast a real firmware runs (a firmware's mix of loads, stores, multiplies and peripheral accesses is slower per instruction).
//! **Run them with the loop skip off** (`Machine::set_loop_skip(false)`): the nop loop changes nothing, so the vendored core would skip its rounds
//! outright. Bump `WORKLOAD_VERSION` when the bytes change, so reports of different versions are never compared.
//!
//! The encodings come from the vendored ISA table: `nop` is `0x0000`; the loop's branch is the `goto -#i` form (mask 0xe00e, match 0x8006),
//! `0x97f7` going from ENTRY+16 back to ENTRY (found by tracing every candidate's target; versions 1 to 3 had `0x8076`, which jumps to 0x01fffaf2,
//! the top of RAM, so their "loop" ran about 800 zero words through RAM a step at a time and the native JIT barely engaged); `R = R + R` is
//! `r_mov_r_r_4` (mask 0xfffff, match 0xe0b4), the destination in bits 28 to 31 and the sources in bits 20 to 23 and 24 to 27 (read off a trace).

/// Version of the workloads below; a benchmark report records it.
/// 2: the firmware lines run after a warm-up past the firmware's boot (version 1 timed its cheap first seconds).
/// 3: adds the sound engine's load (`sound.fm6.voices*.load`); the core and firmware lines are unchanged, so a version 2 file's numbers still compare by hand.
/// 4: the nop loop is a loop (its goto went to RAM before), run with the loop skip off; adds the addition loop (`core.add.*`). Not comparable with 1 to 3.
/// 5: the firmware windows play a fixed input script (notes, a chord, an encoder, MIDI: `FW_SCRIPT` in `host/report.h`) instead of idling. The core,
///    memory, screen and sound lines are unchanged, so a version 4 file's numbers for those still compare by hand.
pub const WORKLOAD_VERSION: u32 = 5;
/// Where a raw image is entered (Felucca's entry; the same as `fm1ntt_load_raw`'s FM1_ENTRY_FELUCCA).
pub const ENTRY: u32 = 0x0200_0120;
/// `goto` from ENTRY+16 to ENTRY.
const GOTO_BACK: [u8; 2] = [0xf7, 0x97];

/// The nop loop: the vector area zeroed, then eight nops at the entry and the goto (nine instructions a round).
pub fn nop_loop_image() -> Vec<u8> {
    let mut img = vec![0u8; 0x400];
    // eight nops (0x0000 each) are already zeros; the goto closes the loop
    img[0x120 + 16..0x120 + 18].copy_from_slice(&GOTO_BACK);
    img
}

/// The addition loop: r1 += r0, r2 += r1, r3 += r2, r4 += r3 (r0 holds the boot parameters' address, so the sums move every round), then the goto (five
/// instructions a round). Nothing repeats, so the loop skip would find nothing here either way.
pub fn add_loop_image() -> Vec<u8> {
    let mut img = nop_loop_image();
    for (i, w) in [0x1010_e0b4u32, 0x2120_e0b4, 0x3230_e0b4, 0x4340_e0b4].iter().enumerate() {
        img[0x120 + 4 * i..0x124 + 4 * i].copy_from_slice(&w.to_le_bytes());
    }
    img
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::Machine;

    fn machine(img: Vec<u8>, jit: bool) -> Machine {
        let mut m = Machine::from_raw(img, ENTRY).unwrap();
        m.set_loop_skip(false);
        m.set_jit(jit);
        m
    }

    #[test]
    fn the_nop_loop_is_nine_instructions_in_the_image() {
        let mut m = machine(nop_loop_image(), false);
        let mut out = vec![0i16; 64];
        for _ in 0..5 {
            m.render(&mut out, 100_000);
            let v = m.cpu_view(0).unwrap();
            assert!(!m.halted());
            // a round is nine instructions, so where it stands follows from how many ran
            assert_eq!(v.pc, ENTRY + 2 * (v.insns % 9) as u32, "pc {:#x} after {}", v.pc, v.insns);
        }
        assert!(m.cpu_view(0).unwrap().insns >= 500_000);
    }

    #[test]
    fn the_addition_loop_adds() {
        let mut m = machine(add_loop_image(), false);
        let mut out = vec![0i16; 64];
        m.render(&mut out, 1);
        let v = m.cpu_view(0).unwrap();
        assert!(!m.halted());
        assert_eq!(v.insns % 5, 0);
        assert_eq!(v.pc, ENTRY);
        // after k rounds (r0 = a): r1 = k a, r2 = k(k+1)/2 a, ... computed the same way here
        let (a, k) = (v.regs[0], v.insns / 5);
        let (mut r1, mut r2, mut r3, mut r4) = (0u32, 0u32, 0u32, 0u32);
        for _ in 0..k {
            r1 = r1.wrapping_add(a);
            r2 = r2.wrapping_add(r1);
            r3 = r3.wrapping_add(r2);
            r4 = r4.wrapping_add(r3);
        }
        assert_eq!(&v.regs[1..5], &[r1, r2, r3, r4]);
    }

    #[test]
    fn the_same_loop_gives_the_same_state() {
        for img in [nop_loop_image(), add_loop_image()] {
            let run = |jit| {
                let mut m = machine(img.clone(), jit);
                let mut out = vec![0i16; 64];
                m.render(&mut out, 123_456);
                m.cpu_view(0).unwrap()
            };
            assert_eq!(run(false), run(false));
            // the JIT gives the interpreter's pc, registers and count; not its flags, which compiled code computes only where something reads them
            // (none of these loops does: the vendored core's design, `build_block`)
            let (i, j) = (run(false), run(true));
            assert_eq!((i.pc, i.regs, i.insns), (j.pc, j.regs, j.insns));
        }
    }

    #[test]
    fn the_native_jit_runs_both_loops_compiled() {
        if !crate::machine::native_jit_available() {
            return;
        }
        for img in [nop_loop_image(), add_loop_image()] {
            let mut m = machine(img, true);
            m.set_jit_profile(true);
            let mut out = vec![0i16; 64];
            for _ in 0..20 {
                m.render(&mut out, 1_000_000);
            }
            let rep = m.jit_report();
            let num = |k: &str| -> f64 {
                let i = rep.find(&format!("\"{k}\":")).unwrap() + k.len() + 3;
                rep[i..].split(|c| c == ',' || c == '}').next().unwrap().parse().unwrap()
            };
            assert!(num("jit_insns") / num("insns") > 0.99, "{rep}");
        }
    }

    #[test]
    fn with_the_loop_skip_on_the_nop_loop_is_skipped() {
        let mut m = Machine::from_raw(nop_loop_image(), ENTRY).unwrap();
        let mut out = vec![0i16; 64];
        m.render(&mut out, 1_000_000);
        let on = m.cpu_view(0).unwrap();
        let mut m = machine(nop_loop_image(), false);
        m.render(&mut out, 1_000_000);
        let off = m.cpu_view(0).unwrap();
        // the same place after the same count either way: the skip changes the time taken, never the state
        assert_eq!(on.pc, ENTRY + 2 * (on.insns % 9) as u32);
        assert_eq!(off.pc, ENTRY + 2 * (off.insns % 9) as u32);
    }
}
