# FM1-NTT

A cross-platform sandbox, playground and emulator for FM-1 firmware (the M-VAVE FM-1 pocket FM synth), R36S first through r3i6nos,
then macOS, Windows, Linux and the web. **Public and MIT.** The research is `docs/fm-1_reference-kit.md`; what is known of the machine
is `docs/HARDWARE.md`; the decisions are `docs/ARCHITECTURE.md`; the licence line is `docs/LICENSING.md`.

**`CHANGELOG.md`**: add a bullet whenever a change lands.
**`ROADMAP.md`**: tick items in the same commit as the work, and say what is blocked and on what.

## The ansiapps hub

This app's entry is `../ansiapps-apps/apps/fm1ntt.md` (only this app's sessions write it). **Depends on:** FM1-NTT-Firmware-Pack (copies of the two firmware checkers; the copyleft tier), r3i6nos (port rules, input mapping, the vendored report header, `ports.conf`). fm1tastik depends on this app (the vendored wasm core and `audition.rs`'s script). Nothing else of another app's state is copied here. r3i6nos's `scripts/roadmap_effort.py` reads r3i6nos's roadmap whatever it is given: never quote its figures as this app's.

## Layout

- `core/`: the Rust library (`machine`, `firmware`, `devices`, `capi`) and its C header `fm1ntt.h`, over the vendored `core/vendor/fm1-emu` (MIT; `VENDORED.md`).
- `host/`: `fm1ntt.c` (SDL window, audio, input) and `pix.h` (the pixel canvas, the font, the Standard and Zoomed layouts); `host/build.sh` builds it here.
- `web/`: the app in a page (`docs/ARCHITECTURE.md` section 10). `web/host/` stands in for libc, POSIX and SDL2 so **the page runs `host/fm1ntt.c` itself**: a libc, POSIX or SDL call new to `host/` needs its line in `web/host/include` and `platform.c` (`web/build.sh` fails without it), and nothing in `host/` may wait in a loop outside `app_open` (a page cannot block; long work is a job with progress). `web/app/` links it with the core, `web/wasm/` is the core alone (fm1tastik's: keep its hash unless the core changes), `web/public/` the page, `web/server.ts`, and `app.test.ts`, `page.test.ts`, `pwa.test.ts`; `scripts/build-icons.ts` draws the icons.
- `r36s/`: `build-deb.sh` (Docker) and `package/`.
- `host/report.h` (Device report, Benchmark), `host/demo.h` (Rec demo), `host/vendor/r3i6nos_report.h` (MIT, from r3i6nos; `NOTICE`).
- `scripts/check.sh`: everything CI runs (and the Pack repository's own check when it is beside this one); `scripts/bench-compare.py` compares benchmark files; `scripts/check-firmware-updates.py` (with `firmware-watchlist.tsv`) asks each curated firmware's release feed for news and licence changes, and watches what was left out (Shrub, SLOOP, Melodee, X0X, Quod).
- **`../FM1-NTT-Firmware-Pack/`** (a separate repository; its folder is inside this working tree, ignored, until moved out): the GPL pack. Its `scripts/` hold copies of the two firmware checkers: change them here first, then copy.
- **`docs/FM-1-manual.pdf`, `docs/FM-1 MIDI EN.docx`, `docs/FM-1.fwsc`**: M-VAVE's own manual, MIDI table and stock firmware, **local only and gitignored** (vendor files: rule 2; never `git add -A docs`); what they say is in `docs/HARDWARE.md` and `docs/FM-1-MIDI.md`.
- `docs/PORTING.md` (the sound side of a port) and `docs/PORTING-UI.md` (the UI side: `core/src/ui.rs`, `core/src/screen.rs`, `core/examples/uiport.rs`, the plan and the VNL-1 study).
- `docs/BENCHMARKS.md`, `docs/SCREEN-MIRROR.md` (the plan for mirroring a pixel screen), `host/showcase.h` and `docs/SHOWCASE.md` (the headless demo of a firmware, the sidecar, the worker, the page and the player), `docs/MONITOR.md` (the MONITOR panel, `host/monitor.h`: it must cost nothing while not showing; `g_mon_reads` is the test's witness).

## Rules

1. **Say what was not run.** Nothing has run on a real R36S or a real FM-1, and the CPU runs no firmware yet; a claim about either is
   "untested" until a device report or the maintainer says otherwise (r3i6nos rule 1).
2. **Firmware ships in two tiers, and only what a manifest lists** (the maintainer's instructions, 2026-11-16, and what I recommended when asked
   whether MIT allows bundling GPL: yes as separate works, with obligations; `docs/FIRMWARE.md`, `docs/FIRMWARE-CATALOG.md`).
   **`bundled-firmware/` is the permissive tier** and ships inside the MIT app and its package: identifiers from MIT, BSD, Apache-2.0, ISC, Unlicense,
   CC0-1.0, Zlib, plus MPL-2.0 and OFL-1.1 as components; never GPL, AGPL or LGPL. **The copyleft tier is its own repository, FM1-NTT Firmware Pack** (`https://github.com/joashchee/FM1-NTT-Firmware-Pack`; its folder sits beside this one, `../FM1-NTT-Firmware-Pack`): GPL-2.0/3.0 and LGPL-2.1/3.0
   firmware with its own package (`./build-deb.sh` there), each entry with its **complete corresponding source**, a
   written offer (its issues page is the contact) and the licence texts; **this repository must hold none of it** (`check-bundled.py` fails if a `firmware-pack/` or a pack manifest appears here); **it is never in the MIT app's package and never in a Mac App Store build** (`scripts/check-bundled.py --no-pack DIR`
   must pass on every app bundle before it is signed). Both tiers: each file is byte for byte the author's release, with SHA-256, source, built-from
   commit, an **AND-only** licence expression from the allowlist, the licence texts, `SOURCES.md` and `NOTICE`; `scripts/check-bundled.py` enforces it and
   fails on any other `*.fwsc` or `*.fm1save`. **Never bundle AGPL, non-commercial, closed or unlicensed firmware, or one that embeds third-party data whose
   rights are not granted** (Melodee: Casio and Sequential sound data), and **read the firmware's own licence files, not the repository's badge** (a permissive
   repository can ship a GPL firmware; a GPL one can embed reserved assets). The emulator reads a firmware as data and links none of it: keep it that way,
   or the MIT core is no longer MIT. No ROM, SDK or vendor binary other than these is in the repo, a CI artifact or a release.
3. **MIT only; GPL emulators are black boxes** (`docs/LICENSING.md`). Never read or copy GPL-3.0 source (`fm1-emulator`, the browser
   emulator, FM1 Open, Felucca). `fm1-emu` (MIT) is vendored in `core/vendor/fm1-emu` at a pinned commit: never edit a file there without
   recording it in `VENDORED.md` first; update it by diffing a fresh copy (fetched into an empty folder outside the repo) and reading the diff.
4. **The core's only dependencies are the vendored crates, it is deterministic, and the C API never unwinds** (`panic = "abort"`; every function tolerates null). No new dependency without asking.
5. **Firmware is untrusted input:** an `Error`, never a crash, a hang or unbounded memory. Bound every size, check every access.
6. **The window is pixel graphics, not r3i6nos's text theme** (the maintainer, 2026-11-16): the FM-1's 240 x 240 screen flush top left,
   pixel for pixel; **F1** toggles Standard (1x, panels right and below) and Zoomed (2x, one panel at the right).
   **Fn (raw button 16) turns the panel carousel** (MACHINE FILES CPU MEMORY CONSOLE MIDI SOUND MONITOR TOOLS), **L1+R1 open the menu** (the maintainer, 2026-11-16);
   Start pauses off MACHINE; the FM-1's own controls (notes, sticks, L1/L2/R2 modifiers: README) are the pad only on MACHINE. Only the app's folder is written (`firmware/ slots/ recordings/ screenshots/`), temp name then rename.
   Text is the project's own 5 x 7 font (**not ANSIapps Mono**: the GUI is tuned to the R36S's small screen, not the ansiapps text mode; the maintainer, 2026-12-02); every text pair passes 4.5:1; nothing scrolls (a long list is whole pages). **Quit is how the app is left**
   (the main menu's Quit item, r3i6nos rule 17, 2026-11-19, and only that: not a TOOLS row, not a button, not Esc, the maintainer, 2026-11-20). Esc closes a menu or a question.
7. **The R36S target is Pockette, never r3i6nos** (2026-12-16; this wins over any line here that names r3i6nos as the system to build, install or test for): package and install as Pockette's `docs/APPS.md` says. **The r3i6nos port rules that are not about the theme** (`../r3i6nos/CLAUDE.md` 9 to 17, rule 8 excepted; refreshed 2026-11-20), all in pixels and in this repo. **15 (one nttplay) does not apply**: this app decodes no ansiapps format. **16 (app data on the data card) is done**: `base_dir`, `root_pick` and `r3i6nos-appdata`, every write and read under the folder they return. **17 (the input mapping) is rule 13 below.**
   a **Device report** (`fm1ntt --report [FIRMWARE]`, TOOLS > Device report -> `/roms/FM1-NTT/r36s-report.txt`, r3i6nos's grammar and shared
   writer vendored at `host/vendor/r3i6nos_report.h`, with `# NEEDS:` setup lines, progress files and the `== power ==` section), a **Rec demo**
   (`--rec-demo`, TOOLS > Rec demo -> `/roms/FM1-NTT/Demo/`: a checklist of hero features, the lock and status files in `/run/loveos/demo/`,
   Select+Start held to cancel, deterministic PNGs, WAV and mp4 opening on the splash with the version line, `rec-demo.txt`), a local build
   script (`r36s/build-deb.sh`, still to be in r3i6nos's `scripts/ports.conf`), the splash, and the power section. **Hot-plug toast** (`host/toast.h`) is built, and Rec demo polls it and stops on a failure. **Keep the hero list in `README.md` and `HEROES` in `host/demo.h` in step**: a new hero feature gets a step in the tour that works
   alone (it starts from `rec_place`), a row in the checklist and a frame count in `DEMO_FRAMES_FEATURE` (the self-test fails when the table
   is out of date), and the two recordings must stay byte-identical. The `firmware` hero feature is shown
   with a real firmware (the one given, else the one loaded, else the bundled UNTRUE STEP); with none at all it is SKIPped and the log says so.
   **The Benchmark report** (`fm1ntt --bench`, TOOLS > Benchmark, `docs/BENCHMARKS.md`) is the cross-platform comparison: bump
   `WORKLOAD_VERSION` (core/src/bench.rs) whenever a workload changes and `format` when the grammar does, and keep `scripts/bench-compare.py`
   and its tests in step.
8. **Fast start:** the splash shows at once, before any heavy work; slow work runs off the UI thread; any load error shows on the splash. **Progress is always visible** (the maintainer, 2026-11-17): anything the person waits for (start-up, a firmware load, Device report, Benchmark, Rec demo, any new job) shows a progress box on screen with the step, a bar and the elapsed time, and a press is answered on the next frame (the first frame is drawn before the first wait; never block the loop on a job). Not just a status line, not just a file.
9. **The web build is an installable PWA from the first commit** (`web/`): manifest, icons by `scripts/build-icons.ts`, no service worker,
   `manifest-src 'self'`, and a test that fetches the manifest and every icon. Say untested what was not tried on a phone (Add to Home Screen on iOS and Android).
10. **A free macOS app ships once, as a signed, notarized direct download; there is no Mac App Store build** (the maintainer, 2026-11-18, overriding the global two-ways rule for this app; `check-bundled.py --no-pack` stays as a guard should that change), published as ANSI Apps, bundle id `com.ansiapps.fm1ntt`, signed and notarized by Scoreless Music (the only Apple account),
    built on the maintainer's Mac, never on CI (the global rules). Never change a shipped bundle id.
11. **The app never mentions its development docs** in anything a user sees (UI text, errors, empty states): say what is needed in the UI.
12. **CI is Linux and GCC:** run changed C and scripts in Debian 12 under Docker (`r36s/build-deb.sh`) before saying done on the R36S side.
    **CI's shellcheck is 0.9 (Ubuntu apt), the Mac's is 0.11 and misses SC2015** (`A && B || C`; 2026-11-18, `web/build.sh`): never write it.
    `scripts/check.sh` lints with the pinned `koalaman/shellcheck:v0.9.0` image when Docker runs (CI's version) and says in its output which shellcheck ran; a line
    saying it used the local one is not CI's result, so say so.
13. **The r3i6nos input mapping** (r3i6nos rule 17, `../r3i6nos/docs/r3i6nos-mapping.md`; built here 2026-11-20, decisions 2026-11-20 below; `host/padmap.h` is the reader, the menus and the Keymap are in `host/fm1ntt.c`):
    **L1+R1 opens the main menu** (About, Colour theme, **Keymap**, Device report, Rec demo, Benchmark, Quit in this order, never renamed, reordered or missing, then Tools), **L2+R2 the context menu**;
    **Fn the next panel, L1+Fn the first, R1+Fn the one before** (a history); **R1 held is "increase"** (Page up and down, Home and End; on MACHINE the octave and the key). **L1, R1, L2, R2, Fn, L3, R3 are the
    system's: no panel binds them. A panel binds the other ten buttons as it needs** (the maintainer, 2026-11-20: panels may remap the one-touch buttons while in focus, as close to the defaults as their
    context allows); the binding is a permutation per panel (`g_bind`), so the **Keymap** (help, test, remap with conflict checking, saved in `keymap.txt`, reverts by row, page and all) can swap but never
    double-bind, and a menu or a question always uses the defaults. **Quit is deliberate: only the main menu's Quit leaves, never a button or Esc.** Keyboard: the backquote key the main menu, the backslash key the context menu (the maintainer, 2026-11-20). **The keyboard is r3i6nos's map of 2026-11-23** (`KB_MAP` in `host/fm1ntt.c`: W A S D, I J K L, F H, T Fn, Q E O U, R Y, plus Space A, Tab Y, Backspace X, Esc B; the maintainer's decisions of that day): a key is dispatched as its pad button; the keyboard plays no note rows; zoom is F1 only.
    The right stick moves the selection off MACHINE (dead zone 0.35, 6 a second; MACHINE's knobs stay 12). **Rec demo, screenshots and the Device report use whatever colour theme is on** (the maintainer, 2026-11-20);
    the tour sets the person's Keymap aside. Every colour theme passes 4.5:1 (the self-test checks each); the self-test never writes the person's `theme.txt` or `keymap.txt` (it uses a temp folder).

## Check before committing

`scripts/check.sh` (core tests and clippy, host build and self-test, web test, shellcheck), then `r36s/build-deb.sh` after packaging changes.
Report tools that were not installed rather than calling the run clean.
