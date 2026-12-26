#!/usr/bin/env bash
# End-to-end check of the real app in Docker (no GitHub Actions).
# Usage: tools/e2e/run-e2e.sh [out dir] [scenario ...] [--sizes 960x600,1024x680,1280x720,1360x880]
# Builds the release app with the test-only feature `e2e` (native dialogs
# answer from files), starts it under Xvfb through tauri-driver and runs
# tools/e2e/run.py: real mouse clicks and drags, every output checked with
# `file` and by reading pixels. Results: <out dir>/results.json + screenshots.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
OUT="${1:-$ROOT/target-docker/e2e}"; shift || true
"$ROOT/tools/ci/docker-verify.sh" front >/dev/null   # makes sure cookiesincraft-verify exists
docker build -t cookiesincraft-e2e -f "$ROOT/tools/docker/Dockerfile.e2e" "$ROOT/tools/docker" >/dev/null
mkdir -p "$OUT"
RUN=(docker run --rm --network host -e XDG_RUNTIME_DIR=/tmp -e CS_E2E_PICKS=/tmp/e2e/picks
  -e CARGO_TARGET_DIR=/work/target-docker
  -v "${RUSTUP_HOME:-$HOME/.rustup}:/opt/rustup:ro" -v "${CARGO_HOME:-$HOME/.cargo}/bin:/opt/cargo/bin:ro"
  -v "$HOME/.cache/cookiesincraft-cargo:/opt/cargo/registry" -v "$ROOT:/work" -v "$OUT:/out" -w /work cookiesincraft-e2e)
"${RUN[@]}" bash -lc 'node scripts/fetch-realesrgan.mjs --platform ubuntu && cd src && npm ci --no-audit --no-fund >/dev/null && npm run build >/dev/null && cd ../src-tauri && cargo build --release --features e2e,tauri/custom-protocol'
"${RUN[@]}" bash -lc '(Xvfb :97 -screen 0 1920x1080x24 &>/dev/null &); sleep 1; export DISPLAY=:97
(tauri-driver --port 4444 >/tmp/td.log 2>&1 &); sleep 2
python3 -u tools/e2e/run.py /work/target-docker/release/cookie-sincraft /out '"$*"
