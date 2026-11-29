//! The debugger's pieces on a real firmware (the bundled UNTRUE STEP): a step runs the instructions asked for and is deterministic, a step equals
//! the same count run any other way, a breakpoint stops the machine at its address and `resume_from_break` goes on, and a RAM poke lands and is bounded.

use fm1ntt::machine::{Machine, Region};

const FW: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../bundled-firmware/haunted-fm1/untrue-0.1.fwsc");

fn booted() -> Machine {
    let pkg = std::fs::read(FW).expect("the bundled firmware is in the repository");
    let mut m = Machine::from_package(&pkg).unwrap();
    let mut out = vec![0i16; 2 * 512];
    for _ in 0..40 {
        m.render(&mut out, 4_000_000); // past the boot, into the main loop
    }
    m
}

#[test]
fn a_step_runs_what_was_asked_and_is_deterministic() {
    let mut a = booted();
    let mut b = booted();
    let pc0 = a.cpu_view(0).unwrap().pc;
    let before = a.instructions();
    let (ran, hit) = a.step(1, None);
    assert_eq!((ran, hit), (1, false));
    assert_eq!(a.instructions(), before + 1);
    assert_ne!(a.cpu_view(0).unwrap().pc, pc0, "one instruction moved the pc");
    for _ in 0..1000 {
        a.step(1, None);
    }
    b.step(1001, None);
    assert_eq!(a.cpu_view(0), b.cpu_view(0), "a thousand single steps equal one step of a thousand");
    assert_eq!(a.step(5_000_000, None).0, 1_000_000, "a step is bounded");
}

#[test]
fn a_breakpoint_stops_the_machine_and_resume_goes_on() {
    let mut m = booted();
    // a pc the main loop comes back to: run a little, note where it is, run on and stop there again
    m.step(500, None);
    let target = m.cpu_view(0).unwrap().pc;
    m.set_break(Some((0, target)));
    assert!(!m.break_hit());
    let mut out = vec![0i16; 2 * 512];
    let mut hit = false;
    for _ in 0..200 {
        m.render(&mut out, 4_000_000);
        if m.break_hit() {
            hit = true;
            break;
        }
    }
    assert!(hit, "the main loop came back to {target:#010x}");
    assert_eq!(m.cpu_view(0).unwrap().pc, target);
    let insns = m.instructions();
    m.render(&mut out, 4_000_000);
    assert_eq!(m.instructions(), insns, "stopped at a breakpoint, nothing runs");
    m.resume_from_break();
    assert!(!m.break_hit() && m.instructions() > insns);
    assert_ne!(m.cpu_view(0).unwrap().pc, target, "resume steps off the breakpoint first");
    m.set_break(None);
    let before = m.instructions();
    m.render(&mut out, 4_000_000);
    assert!(m.instructions() > before + 10_000, "with the breakpoint cleared it runs at full speed again");
    m.set_break(Some((7, 0))); // no such core: no breakpoint
    assert_eq!(m.break_at(), None);
}

#[test]
fn a_ram_poke_lands_and_is_bounded() {
    let mut m = booted();
    let (_, size) = m.region(Region::Ram);
    assert!(m.poke_ram(0x1234, 0xA5));
    let mut b = [0u8; 1];
    m.read_mem(Region::Ram, 0x1234, &mut b);
    assert_eq!(b[0], 0xA5);
    assert!(!m.poke_ram(size, 1));
    assert!(!m.poke_ram(usize::MAX, 1));
}
