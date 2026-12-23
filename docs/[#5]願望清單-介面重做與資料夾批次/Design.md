# [#5] 願望清單：介面重做、修 bug、資料夾批次

> 需求來源：使用者 2026-12-23 在對話中提出的十點（本任務未另寫 planning.md，依 AGENTS.md「需求由對話提供時引用該次指示」）。

| 文件資訊 | 內容 |
| --- | --- |
| 版本／日期 | v1.0／2026-12-23 |
| 對應版本 | 0.3.0 |
| 驗證環境 | Linux Docker（`tools/ci/docker-verify.sh`），Mesa lavapipe（Vulkan 軟體 GPU）、Xvfb、WebKitGTK |

## 使用者需求（原文摘要）

1. UI/UX 很醜，要一眼驚艷。
2. 上傳圖片放大，產出的比例不一樣。
3. 肯定還有沒注意到的 bug，修復它。
4. 圖片真的有提高解析？
5. 轉檔真的有用？
6. 批次轉檔呢？
7. 批次提高解析呢？
8. 指定資料夾批次轉檔：選資料夾、選來源格式（例 .webp）、列出檔案讓使用者確認並可手動排除，再選目標格式（.jpg／.png…）。
9. 同上流程，但選要提高的解析度。
10. 轉檔跟放大混在一頁，應該分開。

## 實測結論（第 4–7 點）

方法：`tests/quality_report.rs` 以合成的真實細節圖（照片型、動漫型，512×384）縮小 2／4 倍再放大回來，與原圖比較 PSNR（越高越接近真正的高解析原圖）與邊緣銳利度（與原圖平均梯度比）。GPU 欄位在 lavapipe 上實跑同一份 WGSL。

| 項目 | 修正前 | 修正後 |
| --- | --- | --- |
| 解析度是否真的提高 | 像素數確實增加（輸出尺寸正確） | 同左，並保持比例 |
| Anime4K（動漫 2x） | PSNR 17.29、銳利度 16.57（棋盤格雜訊、雙邊） | PSNR **29.72**（Lanczos3 為 26.54）；與 NumPy 參考實作差 ≤1.75/255 |
| NIS | 鋸齒、色彩取最近像素；>2x 直接退回 CPU | PSNR 與 Lanczos3 相當、較銳利；>2x 先 Lanczos3 再 NIS |
| FSR 1.0 | 正常；但輸出約 4K 以上因 64 MiB 預算退回 CPU | 正常；預算放寬到 512 MiB／8192 |
| 轉檔 8×8 矩陣 | RGB 來源轉 ICO 寫出讀不回的檔；WebP 只能無損（JPG→WebP 變 2.4 倍大） | 64 組全數可讀回、尺寸正確；WebP 有損 q90 比 JPG q90 小約 25% |
| 批次放大 | 預設拉伸成 16:9（例 30×50 → 3840×2160） | 每張各自保持比例（30×50→60×100、64×16→128×32） |
| 批次轉檔 | 不存在（只能單張另存） | 新增資料夾批次轉檔 |

誠實說明：Lanczos3／FSR／NIS 屬於插值與銳化，不會生出原圖沒有的細節；Anime4K 是小型 CNN，對線條類圖像有實際提升。要做到照片的「AI 超解析」需另接模型（如 Real-ESRGAN），不在本任務範圍。

## 架構變更

```mermaid
flowchart LR
    subgraph FE["前端（五頁）"]
        P1["圖片放大"] --- P2["批次放大"]
        P3["格式轉換"] --- P4["批次轉檔"]
        P5["設定"]
    end
    subgraph BE["後端 commands.rs"]
        S["compute_target_size<br/>SizeSpec"]
        C["resolve_conflict<br/>rename/skip/overwrite"]
        SF["select_input_folder<br/>scan_folder"]
        BC["batch_convert"]
        CC["compare_crop"]
    end
    P1 -->|upscale size+conflict| S
    P1 --> CC
    P2 --> SF
    P4 --> SF
    P2 -->|batch_upscale size+conflict| S
    P4 --> BC
    S --> C
    BC --> C
```

```mermaid
sequenceDiagram
    actor U as 使用者
    participant F as 批次頁 batch.js
    participant R as Rust
    U->>F: 選擇資料夾
    F->>R: select_input_folder（原生對話框）
    R-->>F: 資料夾（加入 allowed_read_folders）
    F->>R: scan_folder(folder, recursive)
    R-->>F: 圖片清單（逐檔 allow_read）
    U->>F: 選來源格式、取消勾選不要的檔
    U->>F: 選目標格式／尺寸、存放位置、同名處理
    F->>R: batch_convert 或 batch_upscale（Channel）
    loop 每張
        R-->>F: Progress → ItemCompleted / ItemSkipped / ItemFailed
    end
    R-->>F: Completed（或 Cancelled）
```

## 其他修正的 bug（第 3 點）

| Bug | 原因 | 修正 |
| --- | --- | --- |
| 設定的輸出資料夾重開後放大失敗（access denied） | 資料夾授權只存在記憶體 | 後端 `trusted-folders.json` 記錄由對話框選的資料夾，重開時相符才重新授權 |
| 相機大圖（如 6000×4000）無法開啟、無法轉檔 | 讀取上限 4096／64 MiB，且 `load_image` 套用輸出上限 | 讀取 16384／512 MiB；`load_image` 不再套輸出上限 |
| 8K 選項永遠失敗 | 輸出上限 4096 | 輸出上限 8192／256 MiB |
| 透明 PNG 轉 JPG 變黑底 | alpha 直接丟棄 | 轉 JPEG／BMP／PNM 時合成白底 |
| 自動改名每次等 3 秒 | 前端逐一呼叫限速的 `check_path_exists` | 改由後端 `resolve_conflict` 一次決定 |
| 拖放的暫存檔被加入「最近使用」 | 前端呼叫 `add_recent_file(temp_path)` | 前端不再加入暫存路徑 |
| 尚未放大就能按「匯出」 | 載入時啟用匯出按鈕 | 新介面只在放大完成後顯示另存 |
| `{scale}` 檔名變數其實是目標寬度（`_upscaled_3840x`） | 舊樣板設計 | 新變數 `{size}`（2x、w1920…）；舊預設樣板自動換新 |
| GitHub Actions 每次 push 都在 Windows runner 跑 | ci.yml 觸發條件 | 改為只能手動觸發；日常驗證改用本機 Docker |

## 介面（第 1、10 點）

- 側邊欄五頁：圖片放大、批次放大、格式轉換、批次轉檔、設定；放大與轉檔完全分開。
- 深色極光背景、玻璃卡片、暖色漸層；演算法以卡片呈現並說明適用情境；尺寸以「倍率／寬度／高度／長邊」選擇並即時顯示輸出尺寸。
- 放大完成後可在圖上點選位置，以滑桿 1:1 比較「原圖直接拉大」與「放大後」。
- 批次頁：資料夾 → 格式晶片（附數量）→ 可搜尋、全選／全不選／反選的清單 → 設定 → 進度環與逐檔結果（含轉檔前後總大小）。
- 截圖檢查：`tools/ui/snap.py` 在 WebKitGTK 以 mock IPC 操作 12 個步驟並截圖；另在 Docker 啟動真正的 Linux 版 Tauri 程式確認可開啟並顯示新介面。

## 驗證紀錄

| 項目 | 結果 |
| --- | --- |
| `cargo test -p cookie-sincraft`（Docker，188 項） | 全數通過（含 GPU 測試在 lavapipe 實跑；1 項原本就標 ignore） |
| 真 Tauri app 指令流程（`batch_test.rs::tauri_command_flows`） | 掃資料夾、排除檔、webp→png、同名改名／略過、有損 WebP、批次放大保持比例、單張倍率與改名、超出上限的錯誤：通過 |
| `quality_report` | 放大畫質表、64 組轉檔矩陣通過 |
| Anime4K 參考比對 | 動漫圖 max 1.75、mean 0.14；照片圖 max 1.61、mean 0.42（0–255） |
| 前端建置 `npm run build` | 通過 |

### 未驗證（需要 Windows 實機）

- Windows DX12 上的 GPU 實際輸出（本任務只在 Vulkan/lavapipe 上驗證同一份 WGSL）。
- WebView2 實際畫面、原生 Windows 檔案／資料夾對話框、拖放。
- Windows 安裝檔打包（`tauri build`）與 libwebp 在 MSVC 下的編譯（Linux 已編譯通過）。

## 審查

- Spec：十點需求逐項對應如上；第 4–7 點以測試數據回答。
- Code：新邏輯集中在 `compute_target_size`、`resolve_conflict`、`scan_images`、`convert_one`、`compare_regions`，皆有測試覆蓋。
- Security：輸入資料夾授權只供掃描、不跟隨符號連結；輸出資料夾仍須原生對話框授權並經 `is_derived_output_allowed`；跨重啟授權只信任後端檔案；目的檔是來源本身時一律改名，不會覆寫原圖；解碼上限放寬但仍在配置前檢查。
