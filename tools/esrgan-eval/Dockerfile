# Evaluation image for docs/[#6]評估Real-ESRGAN-AI超解析: PyTorch (CPU use only, to
# export the official .pth weights to ONNX), ONNX Runtime CPU, scikit-image and Mesa
# lavapipe (software Vulkan) for realesrgan-ncnn-vulkan. Used by run.sh.
FROM ubuntu:24.04
ARG HTTPS_PROXY
ENV DEBIAN_FRONTEND=noninteractive HTTPS_PROXY=${HTTPS_PROXY} https_proxy=${HTTPS_PROXY}
COPY proxy-ca.crt /usr/local/share/ca-certificates/extra-ca.crt
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl \
      mesa-vulkan-drivers libvulkan1 vulkan-tools libgomp1 build-essential pkg-config \
      python3 python3-pip python3-venv && update-ca-certificates && rm -rf /var/lib/apt/lists/*
ENV SSL_CERT_FILE=/etc/ssl/certs/ca-certificates.crt PIP_CERT=/etc/ssl/certs/ca-certificates.crt REQUESTS_CA_BUNDLE=/etc/ssl/certs/ca-certificates.crt CARGO_HTTP_CAINFO=/etc/ssl/certs/ca-certificates.crt
RUN python3 -m venv /opt/venv && /opt/venv/bin/pip install --no-cache-dir torch && \
    /opt/venv/bin/pip install --no-cache-dir onnx onnxruntime numpy pillow scikit-image
ENV PATH=/opt/venv/bin:$PATH RUSTUP_HOME=/opt/rustup CARGO_HOME=/opt/cargo
