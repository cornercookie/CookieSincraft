# CookieSincraft 曲奇芯刻

Tauri 2 + Rust 桌面圖片放大 / 格式轉換工具。支援 GPU（wgpu：Anime4K、FSR EASU/RCAS、NIS shader）與 CPU（Lanczos3）放大，輸出 PNG / JPEG / WebP 等格式。

## 下載

到 [Releases](../../releases/latest) 下載 Windows 版：

- `CookieSincraft_x.y.z_x64-setup.exe` — NSIS 安裝檔
- `CookieSincraft_x.y.z_x64_en-US.msi` — MSI 安裝檔
- `cookie-sincraft.exe` — 免安裝執行檔（需系統已有 WebView2）

## 從原始碼建置

需求：Rust (stable)、Node.js、Windows 需 WebView2。

```bash
node scripts/fetch-realesrgan.mjs   # 第一次必做：下載 AI 放大元件（Real-ESRGAN，約 45 MB，檢查 SHA-256）
cd src
npm install
npm run build          # 前端輸出到 src-tauri/gen/dist
cd ..
./src/node_modules/.bin/tauri build
```

`fetch-realesrgan.mjs` 把官方 realesrgan-ncnn-vulkan 執行檔與兩個模型（動漫 realesr-animevideov3、照片 realesrgan-x4plus）放到 `src-tauri/binaries/`（不進版控）。沒有先執行時 `cargo build`／`cargo test`／`tauri build` 會因找不到這些檔案而失敗。

產物位於 `target/release/` 與 `target/release/bundle/`。

## 測試

```bash
node scripts/fetch-realesrgan.mjs
cargo test -p cookie-sincraft
```
