# CookieSincraft 曲奇芯刻

Tauri 2 + Rust 桌面圖片放大與格式轉換工具。

## 主要功能

- **AI 超解析放大（Real-ESRGAN）**：內建 `realesrgan-ncnn-vulkan`（Vulkan GPU）與動漫（`realesr-animevideov3`）、照片（`realesrgan-x4plus`）兩組模型；無 Vulkan 裝置或執行失敗時自動退回 GPU／CPU 備援。
- **GPU 與 CPU 傳統放大**：支援 wgpu（Anime4K CNN、FSR 1.0 EASU/RCAS、NIS、Bilinear）與 CPU（Lanczos3、CatmullRom、Bilinear、Nearest），輸出尺寸一律保持原圖長寬比，並支援 1:1 細節滑桿比較。
- **格式轉換與批次處理**：獨立的「放大」與「轉檔」分頁，支援資料夾掃描（可選子資料夾、篩選格式、同名檔案策略）批次放大／轉檔，輸出支援 PNG、JPEG、WebP（有損／無損）、GIF、TIFF、BMP、ICO、PNM。

## 下載

到 [Releases](../../releases/latest) 下載 Windows x64 版（需求：Windows 10/11、WebView2）：

- `CookieSincraft_x.y.z_x64-setup.exe` — NSIS 安裝檔（推薦，含 Real-ESRGAN AI 放大元件與模型）
- `CookieSincraft_x.y.z_x64_en-US.msi` — MSI 安裝檔（含 Real-ESRGAN AI 放大元件與模型）
- `cookie-sincraft.exe` — 免安裝單檔執行檔（不含 Real-ESRGAN 元件與模型，AI 放大將自動退回 GPU／CPU 備援）

## 從原始碼建置

需求：Rust (stable)、Node.js、Windows 需 WebView2。

```bash
node scripts/fetch-realesrgan.mjs   # 第一次必做：下載 AI 放大元件（Real-ESRGAN，約 45 MB，檢查 SHA-256）
cd src
npm install
npm run build          # 前端輸出到 src-tauri/gen/dist
cd ..
./src/node_modules/.bin/tauri build   # 會先自動重建前端（beforeBuildCommand），不會打包到舊介面
```

在 Windows 上確認版本：設定頁最下面會顯示 `CookieSincraft v0.4.x`，要和 `src/package.json` 的版本一致。

`fetch-realesrgan.mjs` 把官方 realesrgan-ncnn-vulkan 執行檔與兩個模型（動漫 realesr-animevideov3、照片 realesrgan-x4plus）放到 `src-tauri/binaries/`（不進版控）。沒有先執行時 `cargo build`／`cargo test`／`tauri build` 會因找不到這些檔案而失敗。

產物位於 `target/release/` 與 `target/release/bundle/`。

## 測試

真的操作一遍（真的 App、真的後端、真的滑鼠點擊與拖動，輸出檔用 `file` 與讀像素檢查，五個頁面與四種視窗大小）：

```bash
tools/e2e/run-e2e.sh target-docker/e2e --sizes 1280x720,960x600,1024x680,1360x880
```

結果在 `target-docker/e2e/results.json`，驗收表見 `docs/[#9]真實操作驗收/驗收表.md`。

```bash
node scripts/fetch-realesrgan.mjs
cargo test -p cookie-sincraft
```
