//! The machine is deterministic on a real firmware, not only on garbage (ROADMAP section 5): the bundled UNTRUE STEP (permissive, in this repository), booted
//! twice with the same scripted input (keys, an encoder, the pot, MIDI notes), gives the same audio, screen, flash and CPU state, buffer for buffer; with the
//! JIT on as well. Compiled code may leave condition flags nobody reads unset (`bench.rs`), so the JIT run is compared with another JIT run, and with the
//! interpreter on what the firmware makes (audio and screen).

use fm1ntt::machine::{CpuView, Machine};

const FW: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../bundled-firmware/haunted-fm1/untrue-0.1.fwsc");
const BUFFERS: usize = 400; // about 4.6 s at 512 frames

struct Run {
    audio: Vec<i16>,
    screens: Vec<u64>,
    flash: Vec<u8>,
    cpu: CpuView,
    insns: u64,
}

fn hash(px: &[u32]) -> u64 {
    // FNV-1a: enough to tell two screens apart in a test
    px.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &p| (h ^ u64::from(p)).wrapping_mul(0x100_0000_01b3))
}

fn run(jit: bool) -> Run {
    let pkg = std::fs::read(FW).expect("the bundled firmware is in the repository");
    let mut m = Machine::from_package(&pkg).unwrap();
    m.set_jit(jit);
    let mut out = vec![0i16; 2 * 512];
    let mut px = vec![0u32; 240 * 240];
    let mut r = Run { audio: Vec::new(), screens: Vec::new(), flash: Vec::new(), cpu: CpuView::default(), insns: 0 };
    for i in 0..BUFFERS {
        // the same input at the same buffer every time: a key pressed and let go, an encoder turned, the pot moved, MIDI notes on the jack
        match i {
            120 => m.key(14, true),
            140 => m.key(14, false),
            180 => m.encoder(0, 3),
            200 => m.pot(700),
            220 => {
                for b in [0x90u8, 60, 100] {
                    m.midi_in(b);
                }
            }
            260 => {
                for b in [0x80u8, 60, 0] {
                    m.midi_in(b);
                }
            }
            300 => m.encoder(1, -2),
            _ => {}
        }
        m.render(&mut out, 8_000_000);
        r.audio.extend_from_slice(&out);
        if i % 20 == 19 {
            m.screen(&mut px);
            r.screens.push(hash(&px));
        }
    }
    assert!(!m.halted(), "UNTRUE STEP halted (jit {jit})");
    r.flash = m.flash_image().to_vec();
    r.cpu = m.cpu_view(0).unwrap();
    r.insns = m.instructions();
    r
}

#[test]
fn a_real_firmware_runs_the_same_twice() {
    let (a, b) = (run(false), run(false));
    assert!(a.audio.iter().any(|&s| s != 0), "it made no sound: the test would prove little");
    assert!(a.screens.windows(2).any(|w| w[0] != w[1]), "its screen never changed: the test would prove little");
    assert_eq!(a.audio, b.audio, "audio");
    assert_eq!(a.screens, b.screens, "screens");
    assert!(a.flash == b.flash, "flash");
    assert_eq!((a.cpu, a.insns), (b.cpu, b.insns), "cpu");
}

#[test]
fn with_the_jit_it_runs_the_same_twice_and_makes_what_the_interpreter_makes() {
    if !fm1ntt::machine::native_jit_available() {
        eprintln!("skipped: no native JIT on this CPU");
        return;
    }
    let (a, b) = (run(true), run(true));
    assert_eq!(a.audio, b.audio, "audio");
    assert_eq!(a.screens, b.screens, "screens");
    assert!(a.flash == b.flash, "flash");
    assert_eq!((a.cpu.pc, a.cpu.regs, a.insns), (b.cpu.pc, b.cpu.regs, b.insns), "cpu");
    let i = run(false);
    assert_eq!(a.audio, i.audio, "the JIT's audio differs from the interpreter's");
    assert_eq!(a.screens, i.screens, "the JIT's screens differ from the interpreter's");
}
