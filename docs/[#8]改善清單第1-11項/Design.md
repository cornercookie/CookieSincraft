# [#8] 改善清單第 1–11 項

> 需求來源：使用者 2026-12-25 看完 [`docs/review-2026-12/改善清單.md`](../review-2026-12/改善清單.md) 後選「連介面問題一起修」（前 7 項輸出錯誤與提示＋第 8–11 項介面）。本任務未另寫 planning.md，依 AGENTS.md「需求由對話提供時引用該次指示」。

| 文件資訊 | 內容 |
| --- | --- |
| 版本／日期 | v1.0／2026-12-25 |
| 對應版本 | 0.4.1 |
| 驗證環境 | Linux Docker（`tools/ci/docker-verify.sh rust`、`tools/review/run_probe.sh --release-full`、`tools/ui/snap.py` + `tools/ui/review-steps.json`） |
| dev-workflow 技能 | 未套用：技能檔在使用者 Windows 電腦上，雲端機器讀不到 |

## 變更

```mermaid
flowchart LR
  L["Converter::load_image"] -->|EXIF 方向轉正| B["execute_upscale"]
  B -->|bleed_transparent<br/>透明像素補鄰色| ALG["CPU / GPU / AI"]
  ALG --> S["save_image_with_cancel"]
  S -->|硬連結失敗| C["publish_by_copy<br/>獨佔建立＋複製"]
  S --> OUT["輸出檔（可在保留的子資料夾）"]
  B -->|used_fallback| INFO["BatchItemInfo.fallback / animated"] --> UI["批次紀錄逐張提示"]
```

| # | 項目 | 做法 | 位置 |
| --- | --- | --- | --- |
| 1 | 照片方向 | 讀 EXIF Orientation（`kamadak-exif`）後轉正；掃描清單尺寸同步對調 | `converter.rs`（`orientation_of_*`、`apply_orientation`）、`commands::probe_dimensions` |
| 2 | 透明黑邊 | 放大前把完全透明像素的 RGB 設為最近可見像素顏色（alpha bleeding，BFS，只存前緣 u32 索引） | `converter::bleed_transparent`、`execute_upscale`、ICO 縮圖 |
| 3 | 批次退回提示 | `BatchItemInfo.fallback` 帶原因；前端逐張與總結顯示「改用一般演算法」 | `commands.rs`、`src/lib/batch.js` |
| 4 | 隨身碟存檔 | 不覆蓋發布用硬連結；失敗（非已存在）改為 `create_new` 目的檔＋複製，複製失敗刪掉目的檔 | `Converter::publish_by_copy` |
| 5 | 拖放重壓 | 暫存檔改寫原始位元組 | `load_image_from_base64` |
| 6 | 動圖 | `Converter::is_animated`；`ImageMeta.animated`、`BatchItemInfo.animated`；放大／轉換頁標籤與結果提示 | `converter.rs`、`app.js`、`index.html` |
| 7 | 記錄檔 | WorkerGuard 存進 `LOG_GUARD`（`OnceLock`） | `commands.rs` |
| 8 | 小視窗版面 | ≤1180 寬：側欄 208px、檔案清單拿掉格式欄；視窗列可換行；細節比較標題不換行；側欄圖示不縮 | `style.css` |
| 9 | 小螢幕 | 啟動時縮到螢幕工作區 96% 並置中；最小 960×600；設定欄分成「捲動區」與「按鈕區」，按鈕永遠在捲動區下方、不蓋住設定，捲動區還有內容時底部淡出並提示「往下捲動還有更多設定」；≤960 寬單欄時按鈕列固定在視窗底部（不透明）；提示訊息移到右上角；前端版本號改讀 `src/package.json` | `main.rs`、`tauri.conf.json`、`style.css`、`app.js`、`index.html`、`batch.js` |
| 10 | 錯誤訊息 | 前端 `errorText`／`errorDetail`：依關鍵字轉中文，原文留在「詳細」 | `src/lib/ui.js`、`app.js`、`batch.js` |
| 11 | 保留子資料夾 | `BatchConvertDto.source_root`；`is_derived_output_allowed` 接受授權資料夾下的子資料夾（可尚未存在，既有部分不得經捷徑逃出）；後端建立資料夾 | `commands.rs`、`batch.js` |

## 驗證紀錄

| 項目 | 結果 |
| --- | --- |
| `docker-verify.sh rust` | 全部通過，301 項（新增：EXIF 方向 4 種、bleed、`publish_by_copy` 不覆蓋、動圖判斷、指令流程的保留子資料夾／透明邊緣／`..` 拒絕／批次動圖與 AI 退回標記） |
| 實測探針（改前→改後） | 見下表 |
| 介面截圖 | mock IPC，960×600、1024×680、1280×720、1360×880 各 14 張（第 3 輪，65be557）：載入、完成、錯誤、動圖、批次放大（含子資料夾、AI 退回、失敗中文訊息）、批次轉檔、格式轉換、設定 |

## 未驗證

- Windows 實機：視窗縮放到螢幕（`work_area`）、WebView2 的固定按鈕與捲動、FAT32／exFAT 隨身碟上的實際寫入（雲端機器掛不起這類磁碟；`publish_by_copy` 以單元測試驗證）。
- 960×600 預覽圖：查過，截圖環境（Xvfb + WebKitGTK）一秒只畫約 1 格（`requestAnimationFrame` 4 秒只觸發 2 次），淡入動畫還沒開始就被拍下；等 2.2 秒後在 960×600 正常顯示，App 本身沒有錯。WebView2 實機未確認。
- 色彩描述檔（ICC）、16 位元、真正的逐格動圖處理不在本任務範圍。

## 審查

| 階段 | 結論 |
| --- | --- |
| Spec | 11 項皆已實作並有測試或截圖；實機項目列在未驗證。 |
| Code | 所有放大共用 `execute_upscale`，bleed 只改透明像素 RGB；EXIF 只在讀取端處理，輸出不帶 EXIF，不會轉兩次。 |
| Security | 新的子資料夾授權仍拒絕 `..`、ADS、保留名稱，並以 canonicalize 檢查既有路徑不離開授權資料夾；`source_root` 必須是對話框授權的輸入資料夾；`publish_by_copy` 用 `create_new` 保證不覆蓋。 |
