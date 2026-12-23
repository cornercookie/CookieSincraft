#!/usr/bin/env bash
# Real-ESRGAN evaluation (docs/[#6]評估Real-ESRGAN-AI超解析). Everything runs in Docker
# on Linux; real Windows GPUs (DirectML / Vulkan drivers) are NOT covered.
# Usage: tools/esrgan-eval/run.sh [WORKDIR]   (default /tmp/esrgan-eval, ~1 GB)
# Steps: download official weights + ncnn release -> export ONNX -> make test images ->
# run AI models (ONNX Runtime CPU, tiled) -> run current app algorithms (Rust test,
# lavapipe) -> ncnn sidecar prototype test -> PSNR/SSIM + comparison montages.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
W="${1:-/tmp/esrgan-eval}"; mkdir -p "$W"/{dl,onnx,imgs,out,out-cur,report,ncnn}
REL=https://github.com/xinntao/Real-ESRGAN/releases/download
dl() { [ -s "$W/dl/$(basename "$1")" ] || curl -fsSL --retry 3 -o "$W/dl/$(basename "$1")" "$1"; }
dl $REL/v0.1.0/RealESRGAN_x4plus.pth; dl $REL/v0.2.1/RealESRGAN_x2plus.pth
dl $REL/v0.2.2.4/RealESRGAN_x4plus_anime_6B.pth; dl $REL/v0.2.5.0/realesr-animevideov3.pth
dl $REL/v0.2.5.0/realesr-general-x4v3.pth; dl $REL/v0.2.5.0/realesrgan-ncnn-vulkan-20220424-ubuntu.zip
[ -x "$W/ncnn/realesrgan-ncnn-vulkan" ] || (cd "$W/ncnn" && unzip -oq ../dl/realesrgan-ncnn-vulkan-20220424-ubuntu.zip && chmod +x realesrgan-ncnn-vulkan)
cp "${HTTPS_PROXY_CA:-/root/.ccr/ca-bundle.crt}" "$ROOT/tools/esrgan-eval/proxy-ca.crt" 2>/dev/null || : > "$ROOT/tools/esrgan-eval/proxy-ca.crt"
docker build --network host --build-arg HTTPS_PROXY="${HTTPS_PROXY:-}" -t esr-eval "$ROOT/tools/esrgan-eval" >/dev/null
PY=(docker run --rm -v "$W:/esr" -v "$ROOT/tools/esrgan-eval:/scripts:ro" esr-eval python -I)
"${PY[@]}" /scripts/export_onnx.py /esr/dl /esr/onnx
"${PY[@]}" /scripts/prepare.py /esr/imgs
cp "$W/ncnn/input.jpg" "$W/imgs/real_anime1.jpg"; cp "$W/ncnn/input2.jpg" "$W/imgs/real_anime2.jpg"
"${PY[@]}" /scripts/run_onnx.py /esr/onnx /esr/imgs /esr/out realesr-animevideov3,realesr-general-x4v3,RealESRGAN_x4plus_anime_6B,RealESRGAN_x4plus
# Current app algorithms + sidecar prototype, in the regular verify image.
cp "${HTTPS_PROXY_CA:-/root/.ccr/ca-bundle.crt}" "$ROOT/tools/docker/proxy-ca.crt" 2>/dev/null || : > "$ROOT/tools/docker/proxy-ca.crt"
docker build --network host --build-arg HTTPS_PROXY="${HTTPS_PROXY:-}" -t cookiesincraft-verify -f "$ROOT/tools/docker/Dockerfile.verify" "$ROOT/tools/docker" >/dev/null
mkdir -p "$ROOT/target-docker" "$HOME/.cache/cookiesincraft-cargo"
docker run --rm --network host -e HTTPS_PROXY="${HTTPS_PROXY:-}" -e https_proxy="${HTTPS_PROXY:-}" \
  -e CARGO_TARGET_DIR=/work/target-docker -e XDG_RUNTIME_DIR=/tmp -e ESR_IN=/esr/imgs -e ESR_OUT=/esr/out-cur \
  -v "${RUSTUP_HOME:-$HOME/.rustup}:/opt/rustup:ro" -v "${CARGO_HOME:-$HOME/.cargo}/bin:/opt/cargo/bin:ro" \
  -v "$ROOT:/work" -v "$W:/esr" -v "$HOME/.cache/cookiesincraft-cargo:/opt/cargo/registry" -w /work cookiesincraft-verify \
  bash -lc 'cd src && npm ci --no-audit --no-fund >/dev/null && npm run build >/dev/null && cd .. &&
    node scripts/fetch-realesrgan.mjs --platform ubuntu && cargo test -p cookie-sincraft --test esrgan_compare --test ai_upscale -- --nocapture --test-threads=1'
FONT=$(docker run --rm cookiesincraft-verify ls /usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc 2>/dev/null || true)
mkdir -p "$W/fonts/opentype/noto"; [ -n "$FONT" ] && docker run --rm -v "$W/fonts/opentype/noto:/f" cookiesincraft-verify cp "$FONT" /f/
docker run --rm -v "$W:/esr" -v "$ROOT/tools/esrgan-eval:/scripts:ro" -v "$W/fonts:/usr/share/fonts:ro" esr-eval \
  python -I /scripts/metrics.py /esr/imgs /esr/out,/esr/out-cur /esr/report
echo "Report: $W/report"
