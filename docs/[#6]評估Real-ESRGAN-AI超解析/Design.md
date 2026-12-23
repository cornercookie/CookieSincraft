# [#6] 評估 Real-ESRGAN AI 超解析

> 需求來源：使用者 2026-12-23 在對話中回覆「評估 Real-ESRGAN」（針對 v0.3.0 交付時提出的「要不要加 AI 超解析」）。本任務只做評估與小型原型，未另寫 planning.md，依 AGENTS.md「需求由對話提供時引用該次指示」。原型在 `eval/real-esrgan` 分支，沒有合併進 `main`、沒有接上介面。

| 文件資訊 | 內容 |
| --- | --- |
| 版本／日期 | v1.0／2026-12-23 |
| 對應版本 | 0.3.0（未改版號） |
| 驗證環境 | Linux Docker，4 vCPU、無實體 GPU；Mesa lavapipe（Vulkan 軟體模擬）；ONNX Runtime 1.32 CPU |
| 重現方式 | `tools/esrgan-eval/run.sh`（下載官方權重 → 轉 ONNX → 產生測試圖 → 跑 AI 與現有演算法 → 算分數與比較圖） |
| dev-workflow 技能 | 未套用：技能檔在使用者 Windows 電腦上，這台雲端機器讀不到 |

> 後續：使用者選「兩個模型都包」，已在 [#7] 正式接入（v0.4.0），原型 `ai_ncnn.rs` 移為正式模組，測試改名 `tests/ai_upscale.rs`。

## 結論

1. **畫質**：AI 模型在「本來就模糊、有 JPEG 壓縮痕跡」的真實圖上明顯勝過現有演算法：線條乾淨、沒有振鈴與方塊，照片模型會補出毛髮紋理。代價是那些細節是模型「猜」出來的，不是原圖真的有；文字和臉部細節可能被改形。
2. **接法**：建議用官方 `realesrgan-ncnn-vulkan` 當 Tauri sidecar（外部執行檔）。安裝檔只多約 1.4 MB 執行檔加模型，GPU 支援 NVIDIA／AMD／Intel，分塊與顯示記憶體控管都內建。原型已在 Docker 跑通。
3. **模型**：動漫／線稿用 `realesr-animevideov3`（1.2 MB，最快），照片用 `realesrgan-x4plus`（33 MB，品質最好但最慢）。
4. **安裝檔**：只帶動漫模型約 +4 MB；再加照片模型約 +34 MB（壓縮後）。
5. **沒有 Vulkan 的電腦**：sidecar 直接失敗（exit 255），要退回現有 Anime4K／Lanczos3 並提示使用者。

## 接法比較

```mermaid
flowchart LR
  UI[前端：AI 放大選項] --> CMD[IPC 指令]
  CMD --> PRE{有 Vulkan GPU?}
  PRE -- 有 --> SC[realesrgan-ncnn-vulkan.exe<br/>sidecar 子程序]
  SC -->|stderr 進度 %| CMD
  SC -->|PNG 暫存檔| POST[讀回 → 依目標尺寸 Lanczos3 微調 → 依格式輸出]
  PRE -- 沒有 / 失敗 --> FB[現有演算法<br/>Anime4K / Lanczos3<br/>並提示原因]
```

| 方式 | 安裝檔增加（壓縮後，不含模型） | GPU 範圍 | 沒有 GPU 時 | 維護狀態 | 工作量 |
| --- | --- | --- | --- | --- | --- |
| **A. ncnn-vulkan sidecar（建議）** | 約 1.4 MB（exe 6.2 MB + vcomp140.dll 0.2 MB） | Vulkan：NVIDIA／AMD／Intel 近年驅動 | 失敗，退回現有演算法 | 最後發行 2022-04，穩定但不再更新；MIT | 小：原型已完成 |
| B. ONNX Runtime + DirectML（`ort` crate） | 約 16 MB（onnxruntime.dll 21 MB + DirectML.dll 18.5 MB） | DirectX 12 全部 GPU | 同一套改用 CPU | DirectML 微軟已轉「持續維護」不再開發新功能；PyPI 的 DirectML 版停在 1.24.4，一般版已到 1.32 | 中 |
| C. ONNX Runtime 純 CPU | 約 8 MB | 不用 GPU | 本來就是 CPU | MIT，活躍 | 中；照片模型太慢 |
| D. 自己用 WGSL 寫推論（沿用現有 wgpu，像 Anime4K） | 只有模型權重 | DX12＋Vulkan（跟現在一樣） | 可走 CPU 版 | 自己維護 | 大；只適合小模型（animevideov3），且速度不會贏 ncnn |

不選 B 的原因：多 16 MB，而且 DirectML 已停止發展、新功能移往 Windows ML。D 可以當之後的方向（不多帶執行檔、DX12 也能跑），但第一版不值得。

## 模型比較

| 模型 | 用途 | 檔案（ncnn／ONNX fp16） | 每百萬輸入像素運算量 | CPU 1024×768→4096×3072 實測 | 授權 |
| --- | --- | --- | --- | --- | --- |
| realesr-animevideov3 | 動漫、線稿；x2／x3／x4 | 1.2 MB／1.2 MB | 1.2 TFLOP | **3.9 秒** | BSD-3 |
| realesr-general-x4v3 | 通用、較保守 | （官方無 ncnn 版）／2.4 MB | 2.4 TFLOP | 8.3 秒 | BSD-3 |
| RealESRGAN_x4plus_anime_6B | 動漫插畫 | 8.9 MB／9 MB | 11.4 TFLOP | 40 秒 | BSD-3 |
| RealESRGAN_x4plus | 照片 | 33 MB／34 MB | 35.9 TFLOP | 119 秒 | BSD-3 |

授權：Real-ESRGAN 程式與官方發佈的權重為 BSD-3-Clause（README 未另訂模型授權、未限制商用）；realesrgan-ncnn-vulkan 為 MIT；ncnn 為 BSD-3；vcomp140.dll 是 Visual C++ 可轉散發元件。需在「關於」頁列出版權聲明。

## 畫質實測

方法：scikit-image 內建照片（太空人、貓、咖啡）與合成動漫圖當「正確答案」，縮小 4 倍（另做一份 JPEG q70 版本模擬網路圖），再用各方法放大 4 倍比對；另取 ncnn 發行包附的兩張真實低解析動漫圖只做肉眼比較。現有演算法是 App 自己的程式碼（`tests/esrgan_compare.rs`，GPU 部分在 lavapipe 上跑同一份 WGSL）。AI 是 ONNX Runtime CPU，分塊 192 px、重疊 12 px。

平均分數（越高越接近原圖）：

| 方法 | PSNR 乾淨 | PSNR JPEG | SSIM 乾淨 | SSIM JPEG |
| --- | --- | --- | --- | --- |
| Lanczos3（現有） | 26.55 | 25.01 | 0.829 | 0.741 |
| FSR（現有） | 26.35 | 24.95 | 0.822 | 0.736 |
| NIS（現有） | 26.84 | 24.99 | 0.835 | 0.729 |
| Anime4K（現有） | **27.60** | **25.68** | **0.839** | 0.754 |
| AI animevideov3 | 25.82 | 24.89 | 0.798 | 0.760 |
| AI general-x4v3 | 25.90 | 24.85 | 0.816 | **0.768** |
| AI x4plus_anime_6B | 25.07 | 24.59 | 0.780 | 0.753 |
| AI x4plus | 25.77 | 24.93 | 0.803 | 0.756 |

如何解讀：PSNR／SSIM 偏愛「平均、略糊」的結果；GAN 類模型補出來的紋理位置不會跟原圖完全一樣，分數反而較低。這是已知現象，不代表看起來比較差。JPEG 輸入時 AI 的 SSIM 已超過所有現有演算法（會去掉壓縮方塊）。實際觀感請看比較圖：

- `images/比較-動漫線條.png`：AI 的線條乾淨、沒有振鈴，現有四種都有糊邊與 JPEG 雜點。
- `images/比較-照片貓毛.png`：只有 x4plus 補出毛髮紋理；動漫模型會把照片畫成油畫感。
- `images/比較-照片人像.png`、`images/比較-真實低解析動漫圖.png`：同上趨勢。

數值明細在 `metrics.json`。

## 速度與記憶體

| 環境 | animevideov3 | x4plus_anime_6B | x4plus |
| --- | --- | --- | --- |
| CPU（ONNX Runtime，4 執行緒），1024×768 輸入 | 3.9 秒 | 40 秒 | 119 秒 |
| lavapipe 軟體 Vulkan（ncnn），256×256 輸入 | 7.7 秒 | 31 秒 | 85 秒 |
| 真實 GPU | **未測** | **未測** | **未測** |

- 軟體 Vulkan 比 CPU 推論還慢，只能證明程式流程正確，不能代表速度。
- 真實 GPU 只能用運算量估算（未驗證）：x4plus 處理 1024×768 約 28 TFLOP，中階獨顯（實效 3–5 TFLOPS）約 6–10 秒，內顯可能要 1–3 分鐘；animevideov3 約為其 1/29。
- 記憶體：CPU 分塊推論峰值 0.6 GB（animevideov3）到 1.7 GB（x4plus），含 Python 與 4096×3072 浮點輸出緩衝。ncnn 會依顯示記憶體自動選分塊大小（`-t 0`），也可手動指定較小值避免顯示記憶體不足。分塊會有輕微接縫不一致（官方 README 也提到），重疊區可降低。

## 原型（`eval/real-esrgan` 分支）

| 檔案 | 內容 |
| --- | --- |
| `src-tauri/src/ai_ncnn.rs` | sidecar 包裝：模型與倍率檢查、組命令列、解析 stderr 進度、取消（kill 子程序並刪除輸出）、偵測沒有 Vulkan（`invalid gpu device`）、Windows 隱藏主控台視窗。**沒有加進 `main.rs`、沒有 IPC、沒有 UI。** |
| `src-tauri/tests/ai_ncnn_prototype.rs` | 用真實 Linux 版執行檔驗證：x2／x4 輸出尺寸正確、進度到 100%、不支援倍率先擋、缺模型回報、1.5 秒取消有效且不留檔、無 Vulkan 時回報 `NoVulkanDevice`。未設 `ESR_NCNN_DIR` 時直接略過，不影響一般測試。 |
| `src-tauri/tests/esrgan_compare.rs` | 用 App 現有演算法產生對照圖（未設 `ESR_IN` 時略過）。 |
| `tools/esrgan-eval/` | Dockerfile、轉 ONNX、測試圖、AI 推論、分數與比較圖、`run.sh` 一鍵重跑。 |

```mermaid
sequenceDiagram
  participant App as Rust（ai_ncnn.rs）
  participant Exe as realesrgan-ncnn-vulkan
  App->>App: 檢查倍率、exe 與 models/*.param|bin
  App->>Exe: spawn -i in -o out.png -n 模型 -s 倍率 -m models -f png
  loop 每 100 ms
    Exe-->>App: stderr「37.50%」
    App->>App: 回報進度；若取消 → kill、刪檔、Cancelled
  end
  Exe-->>App: 結束碼
  App->>App: stderr 含 invalid gpu device → NoVulkanDevice（呼叫端退回現有演算法）
```

## 如果決定要做（建議範圍，待使用者決定）

- 放大頁與批次放大頁新增「AI（Real-ESRGAN）」演算法，依圖片類型選「動漫」或「照片」模型。
- 安裝檔用 Tauri `externalBin` 帶 `realesrgan-ncnn-vulkan.exe`，模型放 `resources`。
- 非 2／4 倍或指定尺寸時：AI 先放到最接近的倍率，再用 Lanczos3 縮放到目標尺寸並保持比例。
- 沒有 Vulkan、顯示記憶體不足或子程序失敗時退回 Anime4K／Lanczos3，並在結果上註明。
- 「關於」頁加入 Real-ESRGAN（BSD-3）、realesrgan-ncnn-vulkan（MIT）、ncnn（BSD-3）授權。
- 需另外在 Windows 實機測：NVIDIA／AMD／Intel 內顯各一台的速度、顯示記憶體不足時的行為、防毒軟體對 sidecar 的反應。

## 未驗證

- 真實 Windows GPU 的速度與輸出（這台雲端機器沒有 GPU，也沒有 Windows）。
- Windows 版 `realesrgan-ncnn-vulkan.exe` 實際執行（只量了檔案大小；原型測試用的是同版本 Linux 執行檔）。
- DirectML 路線只量了 DLL 大小，沒有實際推論。
- 安裝檔實際增加量是以 xz／zip 壓縮估算，沒有實際跑 `tauri build`。

## 審查

| 階段 | 結論 |
| --- | --- |
| Spec | 本任務只要求評估；交付比較、實測、建議與原型，未改動 `main` 與既有功能。 |
| Code | 原型只在測試以 `#[path]` 引入；兩個新測試在未設環境變數時略過，一般 `cargo test` 不受影響。 |
| Security | sidecar 以參數陣列呼叫（不經 shell），輸入／輸出路徑由 App 決定；權重以 `torch.load(weights_only=True)` 載入，避免 pickle 執行程式碼。原型用 Rust `std::process::Command` 從後端啟動，不經前端 shell 外掛，因此不需開放 Tauri shell 權限；正式接入時執行檔路徑只取自安裝目錄（`externalBin`），不接受前端傳入。 |
