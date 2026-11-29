#!/bin/bash
# scripts/sanitize.sh [--light]
#
# The C host's self-test under AddressSanitizer and UndefinedBehaviorSanitizer, with gcc in Debian 12 (rust:1.98-bookworm) under Docker, the way CI's
# compiler sees it. The full self-test by default (FM1NTT_SELFTEST_FULL: the real showcase runs and the worker too; slow, tens of minutes on an M1's
# arm64 VM), --light for the short one. The core is Rust and is built as usual; only the C is instrumented. Writes build/sanitize/ (its own folder,
# so the Mac's build/ is untouched) and build/sanitize.log. Exit 0 when the self-test passes and no sanitizer reported anything.
set -eu
die() { echo "sanitize: $*" >&2; exit 1; }
REPO="$(cd "$(dirname "$0")/.." && pwd)"
MODE=FULL
case "${1:-}" in --light) MODE=LIGHT ;; -h|--help) sed -n '2,8p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;; "") ;; *) die "unknown option $1" ;; esac
command -v docker >/dev/null || die "Docker is not installed"
if [ -z "${DOCKER_CONFIG:-}" ] && grep -q '"credsStore"[[:space:]]*:[[:space:]]*"desktop"' "$HOME/.docker/config.json" 2>/dev/null \
    && ! command -v docker-credential-desktop >/dev/null; then
    if [ -z "${DOCKER_HOST:-}" ]; then
        DOCKER_HOST="$(docker context inspect --format '{{.Endpoints.docker.Host}}' 2>/dev/null || true)"
        if [ -n "$DOCKER_HOST" ]; then export DOCKER_HOST; fi
    fi
    DOCKER_CONFIG="$(mktemp -d "${TMPDIR:-/tmp}/fm1ntt-docker.XXXXXX")"
    echo '{}' > "$DOCKER_CONFIG/config.json"
    export DOCKER_CONFIG
    trap 'rm -rf "$DOCKER_CONFIG"' EXIT
fi
docker info >/dev/null 2>&1 || die "Docker is not running (colima start)"
mkdir -p "$REPO/build"
# shellcheck disable=SC2016  # expanded in the container
docker run --rm -v "$REPO":/src -w /src -e MODE="$MODE" rust:1.98-bookworm bash -c '
set -eu
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq >/dev/null && apt-get install -y -qq libsdl2-dev >/dev/null
OUT=/src/build/sanitize
mkdir -p "$OUT"
CARGO_TARGET_DIR="$OUT/target" cargo build -q --release --manifest-path /src/core/Cargo.toml
gcc -std=gnu11 -O1 -g -fno-omit-frame-pointer -fsanitize=address,undefined -fno-sanitize-recover=undefined -DFM1NTT_BUILD="\"sanitize\"" -I/src/core \
    -o "$OUT/fm1ntt" /src/host/fm1ntt.c "$OUT/target/release/libfm1ntt.a" $(sdl2-config --cflags --libs) -lgcc_s -lutil -lrt -lpthread -lm -ldl -lc
echo "gcc $(gcc -dumpversion), $(uname -m), self-test $MODE"
export ASAN_OPTIONS=detect_leaks=0:abort_on_error=1 UBSAN_OPTIONS=print_stacktrace=1:halt_on_error=1
export SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy "FM1NTT_SELFTEST_$MODE=1"
"$OUT/fm1ntt" --selftest
' >"$REPO/build/sanitize.log" 2>&1 && rc=0 || rc=$?
tail -5 "$REPO/build/sanitize.log"
if grep -q -E 'ERROR: AddressSanitizer|runtime error:' "$REPO/build/sanitize.log"; then die "a sanitizer reported (build/sanitize.log)"; fi
[ "$rc" = 0 ] || die "the self-test failed (build/sanitize.log)"
echo "sanitize: ok ($MODE self-test, no sanitizer report)"
