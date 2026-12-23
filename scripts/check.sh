#!/bin/bash
# Everything that can be checked without an R36S or an FM-1: the core's tests, a build of the host and its headless
# self-test, the web shell's PWA test and the wasm build's tests, and the scripts' syntax and shellcheck (CI's 0.9.0 in Docker when Docker runs). Same as CI.
#   scripts/check.sh
# The arm64 package is r36s/build-deb.sh (needs Docker).
set -eu
REPO="$(cd "$(dirname "$0")/.." && pwd)"
echo "== core tests"
mkdir -p "$REPO/build"
core_rc=0
CARGO_TARGET_DIR="$REPO/build/target" cargo test -q --release --manifest-path "$REPO/core/Cargo.toml" >"$REPO/build/core-tests.log" 2>&1 || core_rc=$?
grep -E "^test result|FAILED|panicked" "$REPO/build/core-tests.log" || true
[ "$core_rc" = 0 ] || { grep -E "^error" -A8 "$REPO/build/core-tests.log" | head -40; echo "core tests FAILED (build/core-tests.log)"; exit 1; }
if command -v cargo-clippy >/dev/null 2>&1 || cargo clippy --version >/dev/null 2>&1; then
    CARGO_TARGET_DIR="$REPO/build/target" cargo clippy -q --no-deps --release --manifest-path "$REPO/core/Cargo.toml" -- -D warnings >"$REPO/build/clippy.log" 2>&1 || { grep -B2 -A12 "^error" "$REPO/build/clippy.log" | head -60; echo "clippy FAILED"; exit 1; }
    echo "clippy ok"
else echo "clippy NOT INSTALLED: not run"; fi
echo "== host"
mkdir -p "$REPO/build"
"$REPO/host/build.sh" >"$REPO/build/host-build.log" 2>&1 || { cat "$REPO/build/host-build.log"; echo "host build FAILED"; exit 1; }
out="$(SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy "$REPO/build/fm1ntt" --selftest 2>&1)" || { echo "$out"; echo "self-test FAILED"; exit 1; }
echo "$out" | tail -1
echo "== web"
# the wasm build (web/build.sh): needs the wasm32 target; without it the wasm tests are SKIPPED and this says so
if rustc --print target-libdir --target wasm32-unknown-unknown >/dev/null 2>&1 && [ -d "$(rustc --print target-libdir --target wasm32-unknown-unknown)" ]; then
    "$REPO/web/build.sh" >"$REPO/build/web-build.log" 2>&1 || { cat "$REPO/build/web-build.log"; echo "web build FAILED"; exit 1; }
    tail -1 "$REPO/build/web-build.log"
else echo "wasm32 target NOT INSTALLED: web/build.sh not run, the wasm tests will be skipped (rustup target add wasm32-unknown-unknown)"; fi
if command -v node >/dev/null; then
    web_rc=0
    node --test "$REPO/web/" >"$REPO/build/web-tests.log" 2>&1 || web_rc=$?
    grep -E "^ℹ (pass|fail|skipped)" "$REPO/build/web-tests.log" || true
    [ "$web_rc" = 0 ] || { grep -E "✖" -A12 "$REPO/build/web-tests.log" | head -80; echo "web test FAILED (build/web-tests.log)"; exit 1; }
else echo "node NOT INSTALLED: web test not run"; fi
echo "== bundled-firmware checker"
if python3 "$REPO/scripts/test_check_bundled.py" >"$REPO/build/check-bundled.log" 2>&1; then tail -1 "$REPO/build/check-bundled.log"; else cat "$REPO/build/check-bundled.log"; echo "check-bundled tests FAILED"; exit 1; fi
echo "== firmware update checker"
if python3 "$REPO/scripts/test_check_firmware_updates.py" >"$REPO/build/check-updates.log" 2>&1; then tail -1 "$REPO/build/check-updates.log"; else cat "$REPO/build/check-updates.log"; echo "check-firmware-updates tests FAILED"; exit 1; fi
echo "== bench-compare"
if python3 "$REPO/scripts/test_bench_compare.py" >"$REPO/build/bench-compare.log" 2>&1; then tail -1 "$REPO/build/bench-compare.log"; else cat "$REPO/build/bench-compare.log"; echo "bench-compare tests FAILED"; exit 1; fi
echo "== bench-gate"
if python3 "$REPO/scripts/test_bench_gate.py" >"$REPO/build/bench-gate.log" 2>&1; then tail -1 "$REPO/build/bench-gate.log"; else cat "$REPO/build/bench-gate.log"; echo "bench-gate tests FAILED"; exit 1; fi
echo "== scripts"
for f in "$REPO"/scripts/check.sh "$REPO"/host/build.sh "$REPO"/web/build.sh "$REPO"/r36s/build-deb.sh "$REPO"/r36s/package/*.sh; do bash -n "$f"; done
# CI's shellcheck is 0.9 (Ubuntu apt); the Mac's Homebrew 0.11 misses what it flags (SC2015, 2026-11-18). So where Docker runs, lint with the pinned
# 0.9.0 image, the CI's version; else the local shellcheck, with a note that it may not be CI's. On CI (Linux) the local one already is.
SH_FILES=(scripts/check.sh scripts/sanitize.sh scripts/build-release.sh scripts/build-linux.sh host/build.sh web/build.sh r36s/build-deb.sh r36s/package/*.sh scripts/isa-crosscheck/run.sh)
SH_TOOL=""
if [ -z "${CI:-}" ] && command -v docker >/dev/null; then
    # Docker Desktop's leftover config names a credential helper that is not installed without it: pulls then fail. Use an empty config.
    if [ -z "${DOCKER_CONFIG:-}" ] && grep -q '"credsStore"[[:space:]]*:[[:space:]]*"desktop"' "$HOME/.docker/config.json" 2>/dev/null \
        && ! command -v docker-credential-desktop >/dev/null; then
        if [ -z "${DOCKER_HOST:-}" ]; then
            DOCKER_HOST="$(docker context inspect --format '{{.Endpoints.docker.Host}}' 2>/dev/null || true)"
            [ -z "$DOCKER_HOST" ] || export DOCKER_HOST
        fi
        DOCKER_CONFIG="$(mktemp -d "${TMPDIR:-/tmp}/fm1ntt-docker.XXXXXX")"
        echo '{}' > "$DOCKER_CONFIG/config.json"
        export DOCKER_CONFIG
        trap 'rm -rf "$DOCKER_CONFIG"' EXIT
    fi
    if docker info >/dev/null 2>&1; then SH_TOOL=docker; fi
fi
if [ "$SH_TOOL" = docker ]; then
    # the repository is mounted read-only at /mnt (Colima shares /Users only)
    if docker run --rm -v "$REPO":/mnt:ro -w /mnt koalaman/shellcheck:v0.9.0 "${SH_FILES[@]}"; then echo "shellcheck ok (0.9.0 in Docker, as CI)"
    else echo "shellcheck FAILED (0.9.0 in Docker, as CI)"; exit 1; fi
elif command -v shellcheck >/dev/null; then
    cd "$REPO"
    shellcheck "${SH_FILES[@]}" || { echo "shellcheck FAILED"; exit 1; }
    echo "shellcheck ok ($(shellcheck --version | sed -n 's/^version: //p'); CI runs 0.9: Docker was not used, so SC2015 and the like may be missed)"
else echo "shellcheck NOT INSTALLED: not run"; fi
echo "== bundled firmware"
python3 "$REPO/scripts/check-bundled.py" "$REPO" || { echo "bundled firmware check FAILED"; exit 1; }
# the mirrored MPL source of the bundled Haunted FM-1 (bundled-firmware/haunted-fm1/SOURCES.md) is the archive SOURCES.md names, byte for byte
python3 - "$REPO/bundled-firmware/haunted-fm1" <<'PY' || { echo "the mirrored MPL source does not match SOURCES.md"; exit 1; }
import hashlib, re, sys, os
d = sys.argv[1]
want = re.search(r"source/fm1-base-e35f7e2\.tar\.gz`\s*\n?\(([0-9,]+) bytes, SHA-256 `([0-9a-f]{64})`", open(os.path.join(d, "SOURCES.md")).read())
data = open(os.path.join(d, "source", "fm1-base-e35f7e2.tar.gz"), "rb").read()
assert want and int(want.group(1).replace(",", "")) == len(data) and hashlib.sha256(data).hexdigest() == want.group(2)
print("mirrored MPL source: ok")
PY
# the FM1-NTT Firmware Pack is its own repository: when it is beside this one (or still inside it, before it is moved out) check it too
for PACK in "$REPO/../FM1-NTT-Firmware-Pack" "$REPO/FM1-NTT-Firmware-Pack"; do
    if [ -f "$PACK/MANIFEST.tsv" ]; then
        python3 "$PACK/scripts/check-bundled.py" --pack "$PACK" || { echo "the firmware pack repository FAILED its check"; exit 1; }
        # the firmware scripts live here and in the Pack: change them here first, then copy (CLAUDE.md); a copy that has drifted is an error, not a surprise later
        for f in check-bundled.py check-firmware-updates.py test_check_bundled.py test_check_firmware_updates.py; do
            if ! cmp -s "$REPO/scripts/$f" "$PACK/scripts/$f"; then
                echo "scripts/$f differs from the Pack's copy: change it here first, then copy it to $PACK/scripts/ (and commit there)"
                exit 1
            fi
        done
        echo "the Pack's copies of the firmware scripts match"
        break
    fi
done
echo "fm1ntt check: ok"
