# Benchmarks: reports that compare across platforms

`fm1ntt --bench` (or **TOOLS > Benchmark**) writes one text file, `$BASE/bench/bench-<os>-<arch>[-r36s]-<stamp>.txt` (and a copy as
`latest.txt`), where `$BASE` is `/roms/FM1-NTT` on the R36S, else `~/FM1-NTT` (`$FM1NTT_DIR` overrides). Run it on each platform you
care about, collect the files, and compare them:

```sh
scripts/bench-compare.py bench-Darwin-arm64-....txt bench-Linux-aarch64-r36s-....txt [more...] [--baseline 2] [--markdown]
```

The table has a row per benchmark and a column per file. After the first column's numbers, each other column shows its own number and
its **ratio to the baseline, above 1.00x always meaning better** (so instructions a second and milliseconds read the same way). The last
row is the geometric mean of the ratios. Reports whose `format` or `workload` differ are refused (`--force` compares anyway and says so);
a report without its `end` line was cut short and is noted.

## The file

```
# fm1ntt benchmark
format: 1                 the file's layout
workload: 2               the benchmark's version (core/src/bench.rs): bumped whenever the workloads change
app: FM1-NTT 0.2.0 (<commit> <date>)
made: 2026-11-16 11:27:04
platform: Darwin-arm64    <sysname>-<machine>, "-r36s" appended on an R36S
os: Darwin 24.6.0 arm64
cpu: Apple M1             model name / Hardware / sysctl; cores; max_khz when cpufreq says; ram_mb
native_jit: available     whether this CPU is one the vendored core's block compiler supports
seconds_per_run: 1.00     each timed workload runs for this long, three times
runs: 3

== results ==
BENCH core.nop.interp: 33.19 Minsn/s better=higher min=33.17 max=33.29 n=3
...
# firmware: sloop.fwsc 412816 bytes fnv64=...        (only with --fw)
BENCH fw.<fnv64>.interp.xrt: ...
SKIP fw: ...
end
```

A `BENCH` line is the **median of three runs** with the extremes beside it; `better=` says which way is good; the unit is on the line.
`end` is last, written only when the run finished, and the file is written to a temporary name and renamed. The native-JIT step writes
a `# trying the native JIT` line first: **if a report stops there, the process crashed in the compiler** (the `.tmp` is left behind),
which is itself a result.

## What is measured

| id | what | better |
|---|---|---|
| `core.nop.interp`, `.xrt` | a synthetic loop (eight `nop`s and a `goto`, hand-assembled in `core/src/bench.rs`) run flat out **with the core's loop skip off**: millions of instructions a second, and times the emulated 240 MHz clock | higher |
| `core.nop.jit`, `.xrt` | the same with the native block compiler switched on (skipped on a CPU the core does not support); compiled nops cost almost nothing, so this is the cost of the compiled block chain, not of work | higher |
| `core.add.interp`, `.xrt`, `core.add.jit`, `.xrt` | **(workload 4)** a loop of four dependent register additions and the same `goto`, interpreted and compiled: the nearer figure for code that does something | higher |
| `core.boot`, `core.reset` | building a machine from an image, and back to power-on, in milliseconds | lower |
| `mem.read` | 256-byte reads of the flash region, as the MEMORY panel does them | higher |
| `screen.draw.standard`, `.zoomed` | the whole 640 x 480 canvas drawn, averaged over the eight panels of workload 2 (the MONITOR panel, added later, is left out so the figures stay comparable), ms a frame | lower |
| `io.flash.write`, `io.flash.read` | a 1 MiB flash slot written the way the app writes it (temporary name, flush, rename) and read back | lower |
| `fw.<hash>.interp.xrt`, `.jit.xrt`, `.jit.pace{1,2,3}.xrt` | **with `--fw FILE`:** that firmware, **after a warm-up past its boot** (2000 emulated ms with the JIT, at most 20 s of real time; the file says what was reached in a `# fw warm-up` line), then three consecutive windows run flat out: emulated time over real time (1.0 is real time) | higher |

**What it does not say.** The nop loop is a *ceiling for dispatch speed*, not a prediction of how any firmware runs: a real firmware
mixes loads, stores and peripheral accesses (slower per instruction) and idles most of the time (the core skips idle). So the headline for
"will it run on the R36S" is the `fw.*` line. **With no `--fw`, the benchmark runs the bundled UNTRUE STEP**, so every platform times the same real firmware (the hash in the name proves it) and the line is always there; give `--fw FILE` to time another, compared across platforms by the hash in its name (the same hash
means the same file). Before workload 4, `core.nop.jit` came out equal to `core.nop.interp`, read then as the compiler not engaging; the cause was the loop itself (below).

**The input script (workload 5, 2026-11-30).** After the warm-up, every firmware window (the five `fw.*` lines, the JIT diagnosis, the thread placement test and the Device report's buffer cost) plays the same fixed input over and over, one 2 s cycle of emulated time: three notes up the keyboard (matrix ids 26, 30, 33, 200 ms each), the three as a chord for 500 ms, one click of the SELECT encoder, and a MIDI note 60 into the jack for 300 ms (`FW_SCRIPT` in `host/report.h`). It goes in between render calls once the emulated clock reaches each step, so every computer gives the same firmware the same input at the same emulated moments (to one 1024-frame call). Before, the windows timed a firmware that nobody played; a firmware that works harder on a note now shows it. The `# fw warm-up` line says the script ran. Version 4 files' `fw.*` lines do not compare with version 5's; the other lines are unchanged. On the M1 (UNTRUE STEP, 0.5 s windows): interpreter 0.63x, JIT 4.5x, paced 5.3x to 5.9x.

**Why the warm-up (workload 2).** A firmware's first emulated seconds are cheap (boot, idle) and it gets heavier after that. Workload 1 timed 1 s windows from a cold start, so on the R36S it measured the cheap part (UNTRUE STEP, JIT, pace 3: 1.37x in the benchmark, 0.64x in the Device report, which runs 3 s). Version 1 files are refused by `bench-compare.py` against version 2 ones.

**The `# jit` lines** (with `--fw`, the best setting, pace 3, JIT counters on so never one of the timed runs): the JIT's state after the warm-up and after one window, as JSON: `blocks_cold` / `blocks_compiled` / `blocks_given_up`, `cache_bytes`, `entries` (times compiled code was entered from Rust), `jit_insns` (guest instructions run compiled) and `insns` (in all). Read the second line minus the first: `jit_insns` over `insns` is the share running compiled, and `blocks_compiled` still growing says the unit is compiling in steady state. They are notes, not `BENCH` lines, and are not compared.

**The `# threads` and `# thread placement` lines** (with `--fw`; comment lines, no result: the comparison script ignores them): `# threads during the firmware runs, over 7.6 s: fm1ntt-job 98.2% (cpu 3), main 9.1% (cpu 0); all 2 threads 107.3% of 4 cores` is the CPU time by thread over the five firmware settings (Linux only, 10 ms ticks), `# thread pin: on|off` says whether `--pin` was given, and `# thread placement (native JIT, pace 3): free 0.241x (...), pinned 0.249x (...): ...` is the free-against-pinned test (`docs/PERFORMANCE.md`, "Using the other cores"). A command-line `--bench` is on the main thread, so its placement line says to use TOOLS.

## Rules for changing it

- **Bump `WORKLOAD_VERSION`** (core/src/bench.rs) whenever the workload's bytes or a benchmark's definition change, and add a line to the
  changelog. Old files are then refused by the compare script, never silently mixed.
- **Bump `format`** when the file's grammar changes, and teach `scripts/bench-compare.py` (and its tests) both.
- Keep the benchmark short (about 30 seconds on the R36S) and free of anything that needs a firmware, a network or a person.
- A new benchmark gets an id, a unit, a direction and a row in the table above in the same commit.

## Where it fits

`--report` (the Device report, r3i6nos rule 9) answers **what is wrong on this unit** (PASS/FAIL against goals, power, the card).
`--bench` answers **how fast, compared with the others**. They share the platform facts and are separate files on purpose: the report is
read by Claude after a run on the unit, the benchmark is collected from many machines and compared by a script.

**Sound engine lines (workload 3).** `sound.fm6.voices1.load`, `voices6` and `voices12`: the fm6 engine rendering that many held notes of a plain voice in 512-frame buffers, as a percentage of the real time those buffers last (lower is better; 100 is exactly real time). It is the cost of the SOUND preview's Solo mode (the machine not run), not of the firmware or the sound system. On an M1: 0.07%, 0.35%, 0.68%. The core and firmware lines did not change in workload 3, so a workload 2 file's numbers compare by hand; `bench-compare.py` refuses the mix unless `--force`.

**Workload 4 (2026-11-29): the nop loop is a loop, and an addition loop joins it.** Versions 1 to 3 closed the nop loop with `goto` `0x8076`, which
jumps to 0x01fffaf2 (the top of RAM), not back to the entry: each "round" ran about 800 zero words through RAM, stepped one at a time, then
came back through the image. So `core.nop.*` measured single-stepping RAM (about 30 Minsn/s on an M1, the JIT the same, 19% of instructions
compiled), and the roadmap's "the JIT did not engage on the nop loop" was that. The goto is now `0x97f7` (back to the entry, found by tracing
every candidate's target), and the loops run with the core's **loop skip off** (`Machine::set_loop_skip`, `fm1ntt_loop_skip`): a loop that
changes nothing is skipped outright by the core, which would time nothing. The new `core.add.*` loop does four dependent additions a round, so
nothing repeats. On this M1 (`--seconds 1`): nop 298 Minsn/s interpreted, 12,640 with the JIT; add 217 Minsn/s interpreted (0.91x real time),
2,262 with the JIT (9.4x, 10.4 times the interpreter), 99.9% of instructions run compiled (`core/examples/jitnop.rs` prints the counters).
**Not comparable with versions 1 to 3** (`bench-compare.py` refuses the mix). The Device report's speed section prints both loops too. The
host's self-test now times the addition loop to decide a light run (below 100 Minsn/s; it was 15 on the old loop).
