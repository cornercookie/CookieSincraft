#!/usr/bin/env bash
# Local verification in Docker (replaces GitHub Actions for day-to-day checks).
# Usage: tools/ci/docker-verify.sh [all|rust|front|quality|shell]
# Runs on Linux: covers Rust unit/integration tests (GPU tests use Mesa
# lavapipe Vulkan in software), the frontend build and the quality report.
# NOT covered: Windows DX12, native Windows dialogs, real WebView2 GUI.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
IMAGE=cookiesincraft-verify
MODE="${1:-all}"
if [ -f "${HTTPS_PROXY_CA:-/root/.ccr/ca-bundle.crt}" ]; then
  cp "${HTTPS_PROXY_CA:-/root/.ccr/ca-bundle.crt}" "$ROOT/tools/docker/proxy-ca.crt"
else
  : > "$ROOT/tools/docker/proxy-ca.crt"
fi
docker build --network host --build-arg HTTPS_PROXY="${HTTPS_PROXY:-}" \
  -t "$IMAGE" -f "$ROOT/tools/docker/Dockerfile.verify" "$ROOT/tools/docker" >/dev/null
mkdir -p "$ROOT/target-docker" "$HOME/.cache/cookiesincraft-cargo"
RUN=(docker run --rm --network host -e HTTPS_PROXY="${HTTPS_PROXY:-}" -e https_proxy="${HTTPS_PROXY:-}"
  -e CARGO_TARGET_DIR=/work/target-docker -e XDG_RUNTIME_DIR=/tmp
  -v "${RUSTUP_HOME:-$HOME/.rustup}:/opt/rustup:ro" -v "${CARGO_HOME:-$HOME/.cargo}/bin:/opt/cargo/bin:ro"
  -v "$ROOT:/work" -v "$HOME/.cache/cookiesincraft-cargo:/opt/cargo/registry" -w /work "$IMAGE")
# Real-ESRGAN sidecar + models (task #7): tauri-build needs them to compile.
FETCH='node scripts/fetch-realesrgan.mjs --platform ubuntu'
case "$MODE" in
  rust)    "${RUN[@]}" bash -lc "$FETCH"' && cd src && npm ci --no-audit --no-fund && npm run build && cd .. && (Xvfb :99 -screen 0 1600x1000x24 &>/dev/null &) && sleep 1 && DISPLAY=:99 cargo test -p cookie-sincraft --no-fail-fast -- --test-threads=1' ;;
  front)   "${RUN[@]}" bash -lc 'cd src && npm ci --no-audit --no-fund && npm run build' ;;
  quality) "${RUN[@]}" bash -lc "$FETCH"' && cargo test -p cookie-sincraft --test quality_report -- --nocapture --test-threads=1' ;;
  shell)   "${RUN[@]}" bash ;;
  all)     "$0" rust ;;
esac
