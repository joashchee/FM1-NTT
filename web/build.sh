#!/bin/bash
# Builds the core as WebAssembly for the web app (and for fm1tastik's Preview and its headless verify):
#   web/public/fm1ntt-<first 12 hex of its SHA-256>.wasm   the module, named by its hash so it can be cached for good
#   web/public/build-info.json                             which file is current, its full SHA-256, size, core version, commit, date
# and the app itself (the page's worker), the same core with the C host (host/fm1ntt.c over web/host) linked in:
#   web/public/fm1ntt-app-<first 12 hex of its SHA-256>.wasm and web/public/app-info.json (the same fields)
# All are build output (gitignored). The page loads build-info.json (no-cache), then the hashed file, and checks the hash (fm1ntt.js: loadBuild).
#   web/build.sh
# Needs: a clang that can make wasm32 (Linux's own; on a Mac Homebrew's llvm, Apple's cannot; FM1NTT_WASM_CC names another), cargo and the wasm32 target (rustup target add wasm32-unknown-unknown), and node (to check the module's imports and exports).
# wasm-opt (binaryen 133) is deliberately not used: tried 2026-11-17 on one firmware (-O3, -Os): raw -6%, gzipped +1.8%, JIT speed unchanged, interpreter -8% (docs/PERFORMANCE.md).
set -euo pipefail
REPO="$(cd "$(dirname "$0")/.." && pwd)"
PUB="$REPO/web/public"
die() { echo "web/build.sh: $*" >&2; exit 1; }

command -v cargo >/dev/null || die "cargo is not installed"
command -v node >/dev/null || die "node is not installed (it checks the module's imports and exports)"
libdir="$(rustc --print target-libdir --target wasm32-unknown-unknown 2>/dev/null || true)"
[ -n "$libdir" ] || die "the wasm32 target is not installed: rustup target add wasm32-unknown-unknown"
[ -d "$libdir" ] || die "the wasm32 target is not installed: rustup target add wasm32-unknown-unknown"

CC=""
for c in "${FM1NTT_WASM_CC:-}" clang /opt/homebrew/opt/llvm/bin/clang /usr/local/opt/llvm/bin/clang clang-20 clang-19 clang-18 clang-16; do
    [ -n "$c" ] || continue
    command -v "$c" >/dev/null || continue
    "$c" --print-targets 2>/dev/null | grep -q wasm32 || continue
    # clang 14 (Debian 12's own) crashes on this code; 16, 19 and 23 were tried and are fine
    major="$("$c" -dumpversion | cut -d. -f1)"
    if [ "$major" -ge 16 ]; then CC="$c"; break; fi
done
[ -n "$CC" ] || die "no clang 16 or later here can compile for wasm32 (Mac: brew install llvm; Ubuntu 24.04: apt install clang; Debian 12: apt install clang-16)"

sha256() { if command -v sha256sum >/dev/null; then sha256sum "$1" | cut -d' ' -f1; else shasum -a 256 "$1" | cut -d' ' -f1; fi; }

echo "== compiling the C host for wasm32 ($CC)"
OBJ="$REPO/build/web-host-obj"
mkdir -p "$OBJ"
stamp="$(git -C "$REPO" rev-parse --short HEAD 2>/dev/null || echo unknown)"
[ -z "$(git -C "$REPO" status --porcelain 2>/dev/null)" ] || stamp="$stamp+dirty"
stamp="${FM1NTT_BUILD:-$stamp $(git -C "$REPO" log -1 --format=%cs 2>/dev/null || echo undated)}"
for f in web platform; do
    "$CC" --target=wasm32-unknown-unknown -std=gnu11 -O2 -Wall -Wextra -Wno-unused-parameter -Wno-unused-function -ffreestanding -nostdlibinc -mbulk-memory \
        -ffunction-sections -fdata-sections -ffile-prefix-map="$REPO"=/fm1ntt -DFM1NTT_BUILD=\""$stamp"\" -I"$REPO/web/host/include" -I"$REPO/core" \
        -c "$REPO/web/host/$f.c" -o "$OBJ/$f.o" || die "web/host/$f.c did not compile"
done

echo "== building the core, and the app, for wasm32"
# cd into the crate: its .cargo/config.toml (export and grow the function table) is found from the working directory
# Panic locations and debug strings embed source paths, and this module is published (fm1tastik): remap every path that can contain the builder's home
# directory (the last matching rule wins, so the broad one is first). CARGO_ENCODED_RUSTFLAGS replaces the crate's .cargo/config.toml rustflags, so the
# link args are repeated here and must match it. The module is checked below: it must contain neither $HOME nor $REPO.
US=$'\x1f'
export CARGO_ENCODED_RUSTFLAGS="-Clink-args=--export-table --growable-table${US}--remap-path-prefix=$HOME=/home/build${US}--remap-path-prefix=$REPO=/fm1ntt"
# A failed build must stop here: without this check a stale module from an earlier build was packaged as if it were new (found 2026-12-02: a lock file out of date for the vendored crates made --locked fail, and the old module was published under a fresh commit hash).
built="$REPO/build/web-wasm/wasm32-unknown-unknown/release/fm1ntt_web.wasm"
app="$REPO/build/web-app/wasm32-unknown-unknown/release/fm1ntt_app.wasm"
rm -f "$built" "$app"
FM1NTT_WEB_OBJS="$OBJ/web.o
$OBJ/platform.o"
export FM1NTT_WEB_OBJS
wasm_crate() { (cd "$REPO/web/$1" || exit 1; CARGO_TARGET_DIR="$REPO/build/web-$1" cargo build --release --locked --target wasm32-unknown-unknown -q 2>&1 | grep -E "^(error|warning: unused)" -A8 || true); }
wasm_crate app & wasm_crate wasm; wait            # side by side: each is one long link step
[ -f "$app" ] || die "the app's build produced no module (run it without -q to see why: web/app, with FM1NTT_WEB_OBJS set as here)"
[ -f "$built" ] || die "the build produced no module (run it without -q to see why: cd web/wasm && cargo build --release --target wasm32-unknown-unknown)"

echo "== checking the module for the builder's paths"
if grep -a -q -F -e "$HOME" -e "$REPO" "$built" "$app"; then die "the module still contains $HOME or $REPO (a source path leaked: see the remap in this script)"; fi

echo "== checking the module's contract"
node - "$built" <<'JS' || die "the module does not match what web/public/fm1ntt.js expects"
const m = new WebAssembly.Module(require('fs').readFileSync(process.argv[2]));
const imp = WebAssembly.Module.imports(m).map((i) => `${i.module}.${i.name}:${i.kind}`);
const exp = new Set(WebAssembly.Module.exports(m).map((e) => `${e.name}:${e.kind}`));
const want = ['memory:memory', '__indirect_function_table:table', 'fm1ntt_wasm_alloc:function', 'fm1ntt_wasm_free:function', 'fm1ntt_new:function', 'fm1ntt_free:function',
  'fm1ntt_load_package:function', 'fm1ntt_loaded:function', 'fm1ntt_render:function', 'fm1ntt_screen:function', 'fm1ntt_key:function', 'fm1ntt_jit:function', 'fm1ntt_version:function', 'fm1ntt_error:function', 'fm1ntt_audition:function',
  'fm1ntt_inst_load:function', 'fm1ntt_inst_factory:function', 'fm1ntt_inst_free:function', 'fm1ntt_inst_text:function', 'fm1ntt_inst_midi:function', 'fm1ntt_inst_note_on:function', 'fm1ntt_inst_note_off:function',
  'fm1ntt_inst_all_off:function', 'fm1ntt_inst_render:function', 'fm1ntt_inst_voice_count:function', 'fm1ntt_inst_program:function', 'fm1ntt_inst_set_program:function', 'fm1ntt_package_tier:function', 'fm1ntt_sha256_hex:function',
  'fm1ntt_catalog_parse:function', 'fm1ntt_catalog_free:function', 'fm1ntt_catalog_count:function', 'fm1ntt_catalog_text:function', 'fm1ntt_catalog_tier:function', 'fm1ntt_catalog_release_count:function',
  'fm1ntt_catalog_latest:function', 'fm1ntt_catalog_release_text:function', 'fm1ntt_catalog_release_size:function', 'fm1ntt_catalog_matches:function'];
const missing = want.filter((w) => !exp.has(w));
if (imp.length !== 1 || imp[0] !== 'env.fm1_jit_compile:function') { console.error('imports must be exactly env.fm1_jit_compile, got', imp); process.exit(1); }
if (missing.length) { console.error('missing exports:', missing); process.exit(1); }
JS
node - "$app" "$REPO/web/public/host.js" <<'JS' || die "the app's module does not match what web/public/host.js expects"
const { readFileSync } = require('fs');
const m = new WebAssembly.Module(readFileSync(process.argv[2])), js = readFileSync(process.argv[3], 'utf8');
const exp = new Set(WebAssembly.Module.exports(m).map((e) => e.name));
const missing = [...new Set([...js.matchAll(/\bx(?:\(\))?\.((?:web|fm1ntt)_\w+)/g)].map((k) => k[1]))].filter((n) => !exp.has(n));
const given = new Set(['fm1_jit_compile', ...[...js.matchAll(/^    (web_\w+):/gm)].map((k) => k[1])]);
const unmet = WebAssembly.Module.imports(m).map((i) => `${i.module}.${i.name}`).filter((n) => !n.startsWith('env.') || !given.has(n.slice(4)));
if (missing.length || unmet.length) { console.error('missing exports:', missing, 'imports host.js does not give:', unmet); process.exit(1); }
JS

core_version="$(sed -n 's/^version = "\(.*\)"/\1/p' "$REPO/core/Cargo.toml" | head -1)"
commit="$(git -C "$REPO" rev-parse --short HEAD 2>/dev/null || echo unknown)"
rm -f "$PUB"/fm1ntt-*.wasm
publish() {                                      # publish MODULE PREFIX INFO: the module under its hash's name, and the file that names it
    local hash name gz bytes
    hash="$(sha256 "$1")"
    name="$2-${hash:0:12}.wasm"
    bytes="$(wc -c <"$1" | tr -d ' ')"
    cp "$1" "$PUB/$name"
    printf '{\n  "format": 1,\n  "wasm": "%s",\n  "sha256": "%s",\n  "bytes": %s,\n  "core": "%s",\n  "commit": "%s",\n  "built": "%s"\n}\n' \
        "$name" "$hash" "$bytes" "$core_version" "$commit" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" >"$PUB/$3.tmp"
    mv "$PUB/$3.tmp" "$PUB/$3"
    gz="$(gzip -9 -c "$1" | wc -c | tr -d ' ')"
    echo "web/public/$name  $bytes bytes ($gz gzipped)  sha256 ${hash:0:16}…  core $core_version  commit $commit"
}
publish "$app" fm1ntt-app app-info.json
publish "$built" fm1ntt build-info.json
