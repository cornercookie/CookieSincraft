#!/usr/bin/env bash
# Fixtures: tools/review/make_fixtures.py (needs a photo-like PNG at <review_dir>/photo_src.png).
# Run review probes in the verify image. Usage: run_probe.sh <repo> <review_dir> [--release]
# --release: optimised build, speed probes only (CS_REVIEW_SPEED_ONLY=1).
set -euo pipefail
ROOT="$1"; REV="$2"; REL="${3:-}"
EXTRA=(); FLAGS=""; LOG=probe-full.log
if [ "$REL" = "--release" ]; then EXTRA=(-e CS_REVIEW_SPEED_ONLY=1); FLAGS="--release"; LOG=probe-release.log; fi
# --release-full: optimised build, every probe except the slow AI photo model.
if [ "$REL" = "--release-full" ]; then EXTRA=(-e CS_REVIEW_SKIP_AI_PHOTO=1); FLAGS="--release"; LOG=probe-after.log; fi
docker run --rm --privileged --network host -e HTTPS_PROXY="${HTTPS_PROXY:-}" -e https_proxy="${HTTPS_PROXY:-}" \
  -e CARGO_TARGET_DIR=/work/target-docker "${EXTRA[@]}" -e FLAGS="$FLAGS" -e LOG="$LOG" -e XDG_RUNTIME_DIR=/tmp \
  -v "$HOME/.rustup:/opt/rustup:ro" -v "$HOME/.cargo/bin:/opt/cargo/bin:ro" \
  -v "$ROOT:/work" -v "$HOME/.cache/cookiesincraft-cargo:/opt/cargo/registry" -v "$REV:/review" -w /work cookiesincraft-verify bash -lc '
set -e
[ -d /review/fix/batch200 ] || python3 -I /work/tools/review/make_fixtures.py /review/fix "/review/photo_src.png"; rm -rf /review/out${FLAGS:+-release}
(Xvfb :99 -screen 0 1600x1000x24 &>/dev/null &) ; sleep 1
export DISPLAY=:99 CS_REVIEW_FIX=/review/fix CS_REVIEW_OUT=/review/out${FLAGS:+-release}
cargo test $FLAGS -p cookie-sincraft --bin cookie-sincraft review_probe -- --nocapture --test-threads=1 > /review/$LOG 2>&1 || true; grep -E "\[probe\]|test result|panicked" /review/$LOG
'
