# [#7] 接入 Real-ESRGAN AI 放大

> 需求來源：使用者 2026-12-23 看完 [#6] 評估後選「兩個模型都包」（動漫加照片，安裝檔多約 34 MB，離線可用）。本任務未另寫 planning.md，依 AGENTS.md「需求由對話提供時引用該次指示」。評估細節（接法比較、畫質、速度、授權）見 [`docs/[#6]評估Real-ESRGAN-AI超解析/Design.md`](../[%236]評估Real-ESRGAN-AI超解析/Design.md)。

| 文件資訊 | 內容 |
| --- | --- |
| 版本／日期 | v1.0／2026-12-24 |
| 對應版本 | 0.4.0 |
| 驗證環境 | Linux Docker（`tools/ci/docker-verify.sh rust`），Mesa lavapipe（軟體 Vulkan）、Xvfb、WebKitGTK |
| dev-workflow 技能 | 未套用：技能檔在使用者 Windows 電腦上，雲端機器讀不到 |

## 範圍

1. 圖片放大、批次放大新增「AI 動漫」「AI 照片」兩個演算法（Real-ESRGAN）。
2. 安裝檔附上官方 `realesrgan-ncnn-vulkan` 與兩個模型，離線可用。
3. 任意倍率與四種尺寸模式照舊保持比例；透明 PNG 保留透明度。
4. 沒有 Vulkan 顯示卡或 AI 執行失敗時自動退回，並在結果上註明。
5. 設定頁說明 AI 選項並列出授權。

## 架構

```mermaid
flowchart TB
  UI["前端 options.js<br/>AI 動漫 / AI 照片卡片<br/>backend: ai"] --> CMD["commands::execute_upscale<br/>（upscale 與 batch_upscale 共用）"]
  CMD -->|Backend::Ai| AI["ai::AiUpscaler"]
  AI --> PLAN["ai::plan<br/>選模型倍數；輸出過大時先縮輸入"]
  PLAN --> TMP["%TEMP%/cookiesincraft/ai-pid-n/in.png（只有 RGB）"]
  TMP --> SC["ai_ncnn::NcnnSidecar<br/>realesrgan-ncnn-vulkan 子程序"]
  SC -->|stderr 百分比| PROG["UpscaleControl 進度／取消（kill）"]
  SC --> OUT["out.png"] --> FIT["Lanczos3 到精確尺寸<br/>alpha 另以 Lanczos3 放大後合回"]
  AI -.->|失敗（非取消）| FB["commands::ai_fallback<br/>動漫：GPU Anime4K → CPU Lanczos3<br/>照片：CPU Lanczos3"]
```

| 元件 | 位置 |
| --- | --- |
| 列舉 | `upscaler.rs`：`Backend::Ai`；`Algorithm::RealEsrganAnime`、`RealEsrganPhoto`。`commands::parse_backend` 接受 `ai`，`parse_algorithm` 接受 `realesrgan-anime`／`realesrgan-photo`（另收 `ai-anime`、`ai-photo`）。 |
| 倍率規劃 | `ai::plan`：目標不大於原圖 → 不跑模型；動漫取 2／3／4 中最小足夠者；照片固定 4；`原圖×倍數` 超過單邊 8192 或 256 MiB 時，先把輸入縮到 `ceil(目標 ÷ 倍數)`。超過 4 倍時跑 x4 後 Lanczos3 放到目標。 |
| sidecar | `ai_ncnn.rs`：參數陣列呼叫（不經 shell），`-f png -m <models>`；每 100 ms 讀 stderr 百分比、檢查取消；`invalid gpu device`／`vkCreateInstance failed` → `NoVulkanDevice`。Windows 以 `CREATE_NO_WINDOW` 隱藏主控台。 |
| 位置 | `ai::locate`：sidecar 在主程式同資料夾（Tauri 會去掉 target triple）；模型在 `resource_dir()/realesrgan-models`，找不到時用主程式資料夾。除錯版另找上一層（`cargo test` 的執行檔在 `deps/`）。 |
| 打包 | `tauri.conf.json`：`externalBin: binaries/realesrgan-ncnn-vulkan`、`resources: realesrgan-models/`、`THIRD_PARTY_NOTICES.txt`；`tauri.windows.conf.json` 另加 `vcomp140.dll`（放安裝資料夾根目錄，與 exe 同層）。 |
| 取得元件 | `scripts/fetch-realesrgan.mjs`：下載 xinntao/Real-ESRGAN v0.2.5.0 的 `realesrgan-ncnn-vulkan-20220424-{windows,ubuntu}.zip`，比對寫死的 SHA-256 後解出 exe、`vcomp140.dll`、8 個模型檔到 `src-tauri/binaries/`（不進版控）。Node `fetch` 失敗時改用 `curl`（支援 proxy）。`npm run fetch:ai`（在 `src/`）是同一個指令。 |
| 前端 | `options.js` 兩張 AI 卡片（漸層 AI 標籤）；`app.js` 退回時顯示「AI 放大無法使用，已改用 Anime4K／CPU Lanczos3」；設定頁說明與授權；版本 0.4.0。 |

```mermaid
sequenceDiagram
  participant F as 前端
  participant C as execute_upscale
  participant A as AiUpscaler
  participant S as realesrgan-ncnn-vulkan
  F->>C: upscale {backend: "ai", algorithm: "realesrgan-anime", size}
  C->>A: upscale_with_control(job, image, control)
  A->>A: plan → 倍數 3（例：2.5×）
  A->>S: spawn -i in.png -o out.png -n realesr-animevideov3 -s 3
  S-->>A: 進度 %（每塊）
  A->>A: Lanczos3 到 100×75；合回 alpha
  A-->>C: 圖片
  alt 無 Vulkan / 失敗
    A-->>C: Err(BackendUnavailable…)
    C->>C: ai_fallback → Anime4K 或 Lanczos3，used_fallback=true
    C-->>F: Progress {stage: "fallback"}
  end
  C-->>F: Completed {used_fallback, fallback_reason}
```

## 安裝檔大小

| 檔案 | 大小 | 壓縮後（估） |
| --- | --- | --- |
| realesrgan-ncnn-vulkan.exe | 6.2 MB | 1.4 MB |
| vcomp140.dll | 0.2 MB | 0.1 MB |
| realesr-animevideov3 x2／x3／x4 | 3 × 1.25 MB | 3.4 MB |
| realesrgan-x4plus | 33.4 MB | 30 MB |
| 合計 | 約 44 MB | **約 35 MB** |

Linux 實際打包：`CookieSincraft_0.4.0_amd64.deb` 44.4 MiB（含 11.4 MB 的 Linux 版 sidecar）。Windows NSIS／MSI 沒有在這台機器打包。

## 驗證紀錄

| 項目 | 結果 |
| --- | --- |
| `tools/ci/docker-verify.sh rust` | 全部通過（7 個測試執行檔，無失敗） |
| `tests/ai_upscale.rs`（真 sidecar，lavapipe） | x2／x3／x4 輸出尺寸正確、進度到 100%；不支援倍率先擋；缺模型回報；1.5 秒取消有效且不留檔；無 Vulkan 回 `NoVulkanDevice`；動漫 2.5× 輸出 200×150 且透明區維持透明；照片 1.5× 輸出 72×48；縮小不跑模型；找不到 sidecar 回 `BackendUnavailable` |
| `batch_test.rs` 真 Tauri 指令流程 | 單張 AI 動漫 2.5× → 100×75、無退回；批次 AI 照片長邊 100 → 100×75 與 100×50（PNG、JPG）；拿掉 Vulkan 驅動後 AI 動漫退回並回報「AI 放大無法使用（…），已改用 CPU Lanczos3」、尺寸正確 |
| `ai.rs` 單元測試 | 倍數選擇、照片固定 x4、輸出過大先縮輸入、模型位置解析 |
| `tauri build --bundles deb` | 成功；deb 內有 `/usr/bin/realesrgan-ncnn-vulkan`、`/usr/lib/CookieSincraft/realesrgan-models/`（8 檔）、`THIRD_PARTY_NOTICES.txt` |
| `fetch-realesrgan.mjs` | Windows 與 Ubuntu 兩種都下載、比對雜湊、解壓成功；解出的 Windows exe 與官方壓縮檔內的檔案雜湊相同 |
| 介面截圖 | `tools/ui/snap.py` + `tools/ui/ai-steps.json`（mock IPC）：AI 卡片、完成畫面、設定頁說明與授權 |

### 未驗證（需要 Windows 實機）

- Windows 上 sidecar 實際執行、真實顯示卡（NVIDIA／AMD／Intel 內顯）的速度與輸出；顯示記憶體不足時的行為。
- Windows NSIS／MSI 打包：`vcomp140.dll` 是否真的放在 exe 旁、sidecar 名稱是否為 `realesrgan-ncnn-vulkan.exe`（依 Tauri 文件推定）。
- 路徑含中文的使用者名稱（`%TEMP%` 在中文路徑下）時 sidecar 能否讀寫。
- 防毒軟體對 sidecar 子程序的反應。
- Anime4K 退回路徑：Docker 裡拿掉 Vulkan 後 wgpu 也找不到裝置，所以實測只走到 CPU Lanczos3；Windows 用 DX12，預期會先走 Anime4K。

## 審查

| 階段 | 結論 |
| --- | --- |
| Spec | 兩個模型都包、離線可用、單張與批次都有、保持比例、透明度、退回並提示、授權列出：皆已實作並有測試；Windows 實機項目列在未驗證。 |
| Code | AI 走 `execute_upscale` 同一條路，權限檢查、同名策略、輸出上限、取消與存檔流程不變；新測試在 sidecar 不存在時略過。既有測試全數通過。 |
| Security | 前端只能送 `backend`／`algorithm` 字串，不能指定執行檔或參數；sidecar 路徑固定在主程式資料夾（除錯版才會找上一層），以參數陣列啟動不經 shell，未啟用 Tauri shell 外掛；下載腳本比對寫死的 SHA-256；暫存檔放在既有的 `%TEMP%/cookiesincraft/` 並在結束時刪除，啟動時的過期清理也涵蓋。 |
