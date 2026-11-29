# Vendored: fm1-emu (Joakim Eriksson)

- **Source:** https://github.com/joakimeriksson/fm1-emu
- **Commit:** `3e94cf0170479ca49b8d6a2228c84d41cfb4cf0f` (2026-11-28, "Merge pull request #237 from eubide/clock-minimum-hint"), version 0.5.1; **updated 2026-11-29** from
  `60645a58d6cd1597ed565a3f00e4981964623232` (2026-11-15), 207 commits (see "The update of 2026-11-29" at the end)
- **Licence:** MIT, "Copyright (c) 2026 Joakim Eriksson" (`LICENSE`, copied unchanged)
- **What is here:** `crates/fm1-isa` (the generated pi32v2 decoder), `crates/fm1-core` (the CPU interpreter and its JITs), `crates/fm1-soc`
  (the memory map and peripherals: LCD, flash, audio, USB, the `.fwsc` package reader), `docs/isa-notes.md`, and (since 2026-11-29) `tests/hwdsp/fm1.txt`,
  the FM-1 capture `crates/fm1-soc/tests/hwdsp_fm1.rs` reads (1.1 MB of text; without it that test could not run). All three crates have no
  dependencies of their own.
- **What is not:** `fm1-gdbstub`, `fm1-emu` (the CLI), `fm1-live` (the window, `minifb`/`cpal`/`midir`), `fm1-web`, `fm1-plugin`, the `isa/`
  tables and tools, and every firmware (upstream does not host them either).
- **Changed:** the workspace `Cargo.toml`'s `members` (three crates), so Cargo resolves `version.workspace`; and, **2026-11-17**, two files of
  `crates/fm1-core/src`, the AArch64 block compiler, **by this project** (not upstream's; an upstream pull request is still to be made, and until it
  is merged an update of this tree must carry these two files over or drop them):
  - `jit_a64.rs`: three encoders (`eor_mask`, `cmp_imm12`, `cmp_imm12_x`), each checked against clang's assembler.
  - `jit.rs` (AArch64 `Gen` only; the x86-64 and wasm compilers are untouched): the register ops (`MovI`, `Mov`, `AddRI`, `ShlI`, `SarI`,
    `Alu3`, `Alu3I`, `Alu2`, `Alu2I`, `A4`, `Ext`, `MinMax`) work on the host register that holds the guest one (`src`, `dst`, `rw`, `alu3`),
    where they copied through `w0` / `w1`; compares and branches (`BrI`, `BrIEq`, `BrINe`, `BrR`, `BitBr`, `IfBlk`) use immediates where they
    fit (`cmp_v`, `rhs_reg`); the loads and stores take their address from the operand register, and their RAM / XIP range check is `in_range`
    (an `eor` of the base and an immediate length, 3-4 instructions where the general form takes 6, and it falls back to the general form for any
    layout the shortcut does not hold for). One test is added (`loads_stores_and_compares_match_the_interpreter_at_the_edges_of_ram_and_xip`,
    AArch64 only): every width, signedness and a ring of addresses at and around both regions' edges and far outside, and compares at the
    immediates' encoding limits, each against the interpreter; broken on purpose three ways, it fails each time.
  - What it does: 14-18% fewer host instructions per guest instruction on six firmwares (an Apple M1; `docs/PERFORMANCE.md`), the same state
    after every instruction (the vendored tests, 72 with the new one, and a 6 s audio, screen, pc and instruction-count comparison of the JIT
    against the interpreter on six firmwares, are identical).
- **Changed, 2026-11-17 (by this project, a read-only addition for diagnostics):** `crates/fm1-core/src/jit.rs` gets `Jit::counts()` (blocks still cold, compiled,
  and given up on, and the code cache's bytes used) and `crates/fm1-core/src/lib.rs` gets `Cpu::jit_counts()` over it (zeros when there is no native JIT).
  Nothing executes differently; it is read by the benchmark (`fm1ntt_jit_report`) to say where the unit's time goes (blocks the JIT gave up on run in the interpreter).
- **Changed, 2026-11-17, second part (by this project; AArch64 `Gen` in `jit.rs` and `jit_a64.rs` only, the x86-64 and wasm compilers untouched):**
  - **The budget counts down** (`DONE`, x26, now holds the room left of the call's limit; `Gen::n`, `done_at`, `give_back`): a block takes its whole count off at its entry
    (`subs` and one branch, where it was an add, a compare and a branch) and a chain adds nothing, so the per-block bookkeeping is 2 instructions less; exits and the helpers'
    tick indexes give back what the block did not run (`LIMIT - DONE`). The stop checks (`cbz DONE`, `STRETCH_ROOM`) are the same tests on the new meaning.
  - **Float ops on the held host registers** (`FOp`: no copy through w0 / w1), **immediate forms** for and / or / xor (a bitmask immediate: `jit_a64::logical_imm`, with two tests: 24 encodings
    from clang's assembler, and every encodable 32-bit pattern round-tripped against a decoder), add / sub (12 bits), and bit-test branches (`tst` with an immediate).
  - **Cold code out of line**: the entry from Rust is one branch to the prologue, which sits after the block; each chain exit's slow half (`back`: pc, slot, to Rust) is emitted after the
    block's hot code (`Gen::cold`, `emit_cold`), so the hot path is dense in the instruction cache. Not measured on the unit.
  - What it does: 5-7% fewer host instructions per guest instruction on seven firmwares (an Apple M1), the same audio, final pc and instruction count as the interpreter after 6 s on nine
    firmwares at pace 0 and 3, and the vendored tests (74 with the two new ones) pass in debug and release.
- **Changed, 2026-11-22 (by this project; a crash fix, `crates/fm1-soc/src/ram.rs` only):** `Ram::read16`, `read32`, `write16`, `write32` and `restore32` (and `read8` / `write8`) indexed the
  buffer unchecked for a word that **starts inside RAM and ends past it**, so a firmware's `r0 = [r1+0]` at the last 1 to 3 bytes of RAM (`0x01CFFFFE`) made the emulator **panic**
  (`index out of bounds: the len is 1048576 but the index is 1048576`), which in a release build of the C API is an abort: a six-instruction program crashed the app, against rule 5 (firmware is
  untrusted input). Now the in-range case is the same code as before and a straddling access goes byte by byte: bytes past the end **read as 0 and writes to them are dropped**. This is an
  invention, not a measurement of the chip (the hardware's RAM ends at its own limit and what lies past it is not known here); it is the least that is not a crash. Found while trying the second
  core's flaky-load option on the stock firmware, where a misread pointer lands there; **not yet reported upstream** (the report and a pull request are still to be made; until one is
  merged an update of this tree must carry this file over). A regression test is `a_word_access_across_the_end_of_ram_is_not_a_crash` in `core/src/machine.rs`.
- **Changed, 2026-11-22 (by this project; a second crash fix, `crates/fm1-soc/src/fwsc.rs`, `unpack_n` only):** a **damaged or hostile `.fwsc`** made `Machine::from_package` **panic** (found by mutating a real package,
  `core/examples/fuzzmachine.rs --package`: `range start index 3204464640 out of range for slice of length 602112` at `unscramble`). The app area's offset is a field of the package (a 32-bit value from one of its
  32-byte records) and was used to index the flash image unchecked; and the tail's start `blk` could pass the area's end, so `end - blk` underflowed. Now `unpack_n` returns an `Err` ("app area starts past the flash
  image" when the area plus its first two blocks do not fit in the image; "app area's tail is inconsistent" when `blk > end`), and everything that was accepted before is accepted the same way. **Not yet
  reported upstream**, with the `ram.rs` change above; until they are merged an update of this tree must carry both files over. Regression tests: `a_mutated_package_is_an_error_not_a_crash` in `core/src/machine.rs`.
- **Updating:** fetch the new commit into an empty folder outside the repository, diff it against this tree, read the diff, copy, and change
  the commit above, `NOTICE`, `docs/LICENSING.md` and the changelog in the same commit. Run `scripts/check.sh`.
- **Not ours to fix here:** a bug in these crates is reported or fixed upstream; a local fix is a recorded change above.

## The update of 2026-11-29 (`60645a5` to `3e94cf0`)

Fetched as GitHub's archives of both commits into an empty folder outside the repository; for each vendored file, this tree, the old commit and the
new were merged three ways (`git merge-file`) and the result read. Upstream changed 20 files of the three crates (about 4,200 lines added),
among them **jvitkauskas's hardware ISA fixes** (`pi32v2-isa`'s author: every float NaN is `0x7f800001`; float-to-integer of a NaN gives the
infinity of its sign; register shifts take the count's low 8 bits and shift everything out from 32; a `rep` of 32 or more runs `(count & 31) + 1`
times), a `refill.rs`, an `examples/hw_replay.rs`, and more of the DSP blocks' models.

- **Our AArch64 compiler work (`jit.rs`, `jit_a64.rs`) is kept**, and upstream's changes are carried into it: the float ops on the held registers
  take upstream's NaN rules (and only ops 0-3: min / max go to upstream's new `fminmax`), `h_sti`'s new profiling flag, the short-window rule of
  the inline RAM / XIP check in `in_range`'s general form (its immediate form already never enters a window shorter than the access), and **the
  register-shift rule in `alu3`** (the held-register path does not go through upstream's `alu`, so the merge alone missed it: four of upstream's
  JIT tests failed until it was carried over by hand). The vendored tests pass (96 in `fm1-core`, with this project's three; 141 in `fm1-soc`;
  `hwdsp_fm1`'s three with the capture), as do this repository's (`core/tests/determinism.rs` holds the JIT's sound and screens equal to the
  interpreter's on a real firmware).
- **`fwsc.rs`: upstream fixed the damaged-package panic itself** (the area's offset checked before use, the same messages); this tree keeps only
  its three-line `blk > end` check on top. **`ram.rs`: upstream added `read32_end` / `write32_end`** and routes a word that straddles the end of
  RAM to them (the same rule: 0 past the end, writes there dropped); this tree's own guard in `read32` and friends stays as well. So the two
  crashes this project found are fixed upstream; reporting them is no longer needed.
- **`lib.rs`:** `Cpu::jit_counts` (this project's) carried over unchanged.
- **Measured (an Apple M1, 2026-11-29):** the native JIT is as fast as before (WORN TAPE 2.15 ms a 512-frame buffer); **the interpreter is about
  10% slower** (WORN TAPE 16.0 to 17.6 ms a buffer; the benchmark's addition loop 218 to 194 Minsn/s), the cost of the hardware rules it now
  follows. The R36S uses the JIT; nothing was run on a unit.
- `core/tests/hwfacts.rs`: two of its three known differences (0/0 and `rep`) are gone; the misaligned word load still differs.

