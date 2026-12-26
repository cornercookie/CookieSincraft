/* CookieSincraft 曲奇芯刻 — frontend entry (UI v0.3, task #5).
 *
 * Pages: 圖片放大 / 批次放大 / 格式轉換 / 批次轉檔 / 設定. Upscaling and
 * conversion are separate pages; both batch pages work on a whole folder.
 * All file access goes through Rust commands (native pickers grant access). */
import { invoke, makeChannel } from "./lib/ipc.js"
import { $, h, toast, clearToastsFor, isOnScreen, fmtBytes, fmtDims, baseName, extOf, setImageFromDataUrl, stemOf, icons, errorText, errorDetail } from "./lib/ui.js"
import { createUpscaleOptions, createFormatPicker, qualityRule, computeSize, OUTPUT_FORMATS } from "./lib/options.js"
import { settings, loadSettings, saveSettings, addRecent, onSettings, prefs, outputExt, outputPathFor, renderTemplate, isTempPath, DEFAULT_TEMPLATE } from "./lib/store.js"
import { createBatchPage } from "./lib/batch.js"

// Single source: src/package.json (kept in step with Cargo.toml by scripts/sync-version.js).
import { version as VERSION } from "./package.json"
const MAX_DROP = 50 * 1024 * 1024
const IMAGE_FILTER = /^image\//

// ===================== Navigation =====================
const pages = ["upscale", "batch-upscale", "convert", "batch-convert", "settings"]
function go(page) {
  if (!pages.includes(page)) page = "upscale"
  const leaving = document.querySelector(".page.active")?.id
  clearToastsFor(leaving, "page-" + page)
  document.querySelectorAll(".nav-item").forEach((b) => b.classList.toggle("active", b.dataset.page === page))
  document.querySelectorAll(".page").forEach((p) => p.classList.toggle("active", p.id === "page-" + page))
  prefs.set("page", page)
}
$("nav").addEventListener("click", (e) => {
  const btn = e.target.closest(".nav-item")
  if (btn) go(btn.dataset.page)
})

// Shared loader for a picked path or a dropped File.
async function loadFromPath(path) {
  const meta = await invoke("load_image", { path })
  return { path, name: baseName(path), width: meta.width, height: meta.height, format: meta.format, preview: meta.preview, size: meta.file_size, animated: !!meta.animated, isTemp: false }
}
async function loadFromFile(file) {
  if (file.size > MAX_DROP) throw new Error(`檔案太大（${fmtBytes(file.size)}），拖放上限 50 MB；請改用點選開啟`)
  const base64 = await new Promise((resolve, reject) => {
    const r = new FileReader()
    r.onload = () => resolve(String(r.result).split(",")[1])
    r.onerror = () => reject(new Error("讀取檔案失敗"))
    r.readAsDataURL(file)
  })
  const res = await invoke("load_image_from_base64", { base64, suggestedName: file.name })
  const m = res.image_meta
  return { path: res.temp_path, name: file.name, width: m.width, height: m.height, format: m.format, preview: m.preview, size: m.file_size || file.size, animated: !!m.animated, isTemp: true }
}
function wireDrop(zone, onFile, onClick) {
  zone.addEventListener("click", onClick)
  zone.addEventListener("dragover", (e) => {
    e.preventDefault()
    zone.classList.add("over")
  })
  zone.addEventListener("dragleave", () => zone.classList.remove("over"))
  zone.addEventListener("drop", (e) => {
    e.preventDefault()
    zone.classList.remove("over")
    const file = [...(e.dataTransfer?.files || [])].find((f) => IMAGE_FILTER.test(f.type))
    if (!file) return toast("請拖入圖片檔", "warn")
    onFile(file)
  })
}

// ===================== 圖片放大 =====================
const up = {
  file: null,
  result: null,
  jobId: null,
  running: false,
  focus: { x: 0.5, y: 0.5 },
}
const upOpts = createUpscaleOptions($("upOptions"), {
  initial: prefs.get("up:opts", {}),
  onChange: (o) => prefs.set("up:opts", { algoId: o.algoId, mode: o.mode, factor: o.factor, px: o.px }),
  previewText: (spec) => {
    if (!up.file) return null
    const s = computeSize(up.file.width, up.file.height, spec)
    if (!s) return null
    return { from: fmtDims(up.file.width, up.file.height), to: s.ok ? fmtDims(s.w, s.h) : `${fmtDims(s.w, s.h)} 超過上限`, bad: !s.ok }
  },
})

const upFormat = $("upFormat")
const upQuality = $("upQuality")
upFormat.value = prefs.get("up:format", "same")
upQuality.value = prefs.get("up:quality", 92)
$("upQualityVal").textContent = upQuality.value
upFormat.addEventListener("change", () => {
  prefs.set("up:format", upFormat.value)
  syncUpQuality()
})
upQuality.addEventListener("input", () => {
  $("upQualityVal").textContent = upQuality.value
  prefs.set("up:quality", Number(upQuality.value))
})
function syncUpQuality() {
  const fmt = upFormat.value === "same" && up.file ? outputExt(up.file.path, "same") : upFormat.value
  const lossy = ["jpg", "jpeg", "webp"].includes(fmt) || fmt === "same"
  $("upQualityRow").classList.toggle("hidden", !lossy)
  $("upQualityHint").classList.toggle("hidden", !lossy)
}

async function pickUpscaleImage() {
  if (up.running) return
  try {
    const path = await invoke("select_image")
    if (path) setUpFile(await loadFromPath(path))
  } catch (e) {
    toast("開啟失敗：" + errorText(e), "err")
  }
}
async function dropUpscaleImage(file) {
  if (up.running) return
  try {
    setUpFile(await loadFromFile(file))
  } catch (e) {
    toast("開啟失敗：" + errorText(e), "err")
  }
}
wireDrop($("upDrop"), dropUpscaleImage, pickUpscaleImage)
$("upChange").addEventListener("click", pickUpscaleImage)

function setUpFile(file) {
  up.file = file
  up.result = null
  $("upDrop").classList.add("hidden")
  $("upViewer").classList.remove("hidden")
  $("upName").textContent = file.name
  $("upExt").textContent = (extOf(file.name) || file.format || "img").slice(0, 4)
  $("upDims").textContent = fmtDims(file.width, file.height)
  $("upSize").textContent = fmtBytes(file.size)
  $("upAnim").classList.toggle("hidden", !file.animated)
  setImageFromDataUrl($("upPreview"), file.preview)
  $("upCompare").classList.add("hidden")
  $("upFocus").classList.add("hidden")
  $("upHint").classList.add("hidden")
  $("upResult").classList.add("hidden")
  $("upStart").disabled = false
  $("upStartText").textContent = "開始放大"
  syncUpQuality()
  upOpts.refresh()
  if (!file.isTemp) addRecent(file.path)
}

async function resolveUpscaleOutput(spec) {
  const ext = outputExt(up.file.path, upFormat.value)
  let folder = settings.output_folder
  if (up.file.isTemp && !folder) {
    // Dropped files live in a temp folder that is cleaned up; ask where to save.
    toast("拖放的圖片請先選一個要存放結果的資料夾", "info")
    folder = await invoke("select_output_folder", { remember: false })
    if (!folder) return null
  }
  return outputPathFor(up.file.path, spec, ext, folder)
}

$("upStart").addEventListener("click", startUpscale)
async function startUpscale() {
  if (!up.file || up.running) return
  const o = upOpts.get()
  const size = computeSize(up.file.width, up.file.height, o.spec)
  if (!size || !size.ok) return toast("輸出尺寸超過單邊 8192 像素上限，請降低倍率", "warn")
  if (size.w <= up.file.width && size.h <= up.file.height) {
    toast("目標尺寸沒有比原圖大，輸出會是縮小或相同大小", "warn")
  }
  const outputPath = await resolveUpscaleOutput(o.spec)
  if (!outputPath) return

  up.running = true
  const btn = $("upStart")
  const fill = $("upFill")
  btn.disabled = true
  btn.classList.add("busy")
  $("upStartText").textContent = "放大中… 0%"
  $("upCancel").classList.remove("hidden")
  $("upResult").classList.add("hidden")
  fill.style.width = "0%"
  const started = performance.now()

  const channel = makeChannel((ev) => {
    if (ev.event === "Started") up.jobId = ev.job_id
    if (ev.event === "Progress") {
      fill.style.width = ev.percent + "%"
      $("upStartText").textContent = ev.stage === "fallback" ? (o.backend === "ai" ? "AI 無法使用，改用一般演算法…" : "GPU 失敗，改用 CPU…") : ev.stage === "saving" ? "存檔中…" : `放大中… ${ev.percent}%`
    }
  })
  try {
    const result = await invoke("upscale", {
      job: {
        input_path: up.file.path,
        output_path: outputPath,
        backend: o.backend,
        algorithm: o.algorithm,
        jpeg_quality: Number(upQuality.value),
        size: o.size,
        conflict: "rename",
      },
      onEvent: channel,
    })
    fill.style.width = "100%"
    up.result = result
    showUpResult(result, o, (performance.now() - started) / 1000)
    addRecent(result.output_path)
    await loadCompare(0.5, 0.5)
  } catch (e) {
    const msg = String(e)
    if (/cancel/i.test(msg)) {
      toast("已取消", "warn")
    } else {
      showUpError(msg)
    }
  } finally {
    up.running = false
    up.jobId = null
    btn.disabled = false
    btn.classList.remove("busy")
    $("upStartText").textContent = up.result ? "再放大一次" : "開始放大"
    $("upCancel").classList.add("hidden")
    setTimeout(() => (fill.style.width = "0%"), 600)
  }
}
$("upCancel").addEventListener("click", async () => {
  if (up.jobId) {
    try {
      await invoke("cancel_job", { id: up.jobId })
    } catch {}
  }
})

function fallbackLabel(r, o) {
  if (o.backend !== "ai") return "已改用 CPU"
  return /Anime4K/.test(r.fallback_reason || "") ? "已改用 Anime4K" : "已改用 CPU"
}
function fallbackNote(r, o) {
  if (o.backend !== "ai") return "GPU 無法使用，已改用 CPU Lanczos3"
  return /Anime4K/.test(r.fallback_reason || "") ? "AI 放大無法使用，已改用 Anime4K" : "AI 放大無法使用，已改用 CPU Lanczos3"
}
function showUpResult(r, o, seconds) {
  const box = $("upResult")
  box.className = "result"
  const factor = r.source_width ? r.width / r.source_width : 0
  const algoName = (document.querySelector("#upOptions .algo.on .algo-name") || document.querySelector("#upOptions details.more .chip.on"))?.textContent || o.algorithm
  box.replaceChildren(
    ...[
    h("h3", {}, [h("span", { class: "ok", text: "✓" }), "放大完成"]),
    h("div", { class: "stats" }, [
      h("div", { class: "stat" }, [h("b", { text: fmtDims(r.width, r.height) }), h("span", { text: "輸出尺寸" })]),
      h("div", { class: "stat" }, [h("b", { text: factor ? `${factor.toFixed(2)}×` : "—" }), h("span", { text: `像素 ×${(factor * factor).toFixed(1)}` })]),
      h("div", { class: "stat" }, [h("b", { text: fmtBytes(r.output_bytes) }), h("span", { text: "檔案大小" })]),
      h("div", { class: "stat" }, [h("b", { text: `${seconds.toFixed(1)} 秒` }), h("span", { text: r.used_fallback ? fallbackLabel(r, o) : algoName })]),
    ]),
    r.used_fallback ? h("div", { class: "pill warn", text: fallbackNote(r, o), title: r.fallback_reason || "" }) : null,
    up.file?.animated ? h("div", { class: "pill warn", text: "這是動圖：只放大了第一格" }) : null,
    h("div", { class: "path", text: r.output_path }),
    h("div", { class: "row" }, [
      h("button", { class: "btn btn-sm", text: "另存新檔…", onclick: exportUpscaled }),
      h("button", { class: "btn btn-sm btn-ghost", text: "比較中心細節", onclick: () => loadCompare(0.5, 0.5) }),
    ]),
    ].filter(Boolean)
  )
  // The result card says it all; a notice only when the user is on another page.
  if (!isOnScreen(box)) toast(r.used_fallback ? `放大完成（${fallbackNote(r, o)}）` : "放大完成 · " + fmtDims(r.width, r.height), r.used_fallback ? "warn" : "ok", 7000, "page-upscale")
  box.scrollIntoView({ behavior: "smooth", block: "nearest" })
}
function showUpError(msg) {
  const box = $("upResult")
  box.className = "result err"
  const detail = errorDetail(msg)
  box.replaceChildren(...[h("h3", { text: "放大失敗" }), h("p", { class: "err-text", text: errorText(msg) }), detail ? h("div", { class: "path", text: "詳細：" + detail }) : null].filter(Boolean))
  box.scrollIntoView({ behavior: "smooth", block: "nearest" })
}

async function exportUpscaled() {
  if (!up.result) return
  const name = baseName(up.result.output_path)
  const ext = extOf(name) || "png"
  const savePath = await invoke("select_save_path", { defaultName: name, filters: saveFilters(ext) })
  if (!savePath) return
  try {
    await invoke("export_image", { path: up.result.output_path, outputPath: savePath, format: extOf(savePath) || ext, quality: clampQ(extOf(savePath) || ext, Number(upQuality.value)) })
    toast("已另存到 " + savePath, "ok")
    addRecent(savePath)
  } catch (e) {
    toast("另存失敗：" + errorText(e), "err")
  }
}

// ---- 1:1 detail comparison ----
// Images must never start the browser's own image drag: in WebView2
// (Chromium) that drag swallowed the pointer, so the split handle froze and
// clicks on the preview went nowhere (v0.4.1 report).
document.addEventListener("dragstart", (e) => {
  if (e.target instanceof HTMLImageElement) e.preventDefault()
})
const canvas = $("upCanvas")
let compareSeq = 0
canvas.addEventListener("click", (e) => {
  if (!up.result) return
  const img = $("upPreview")
  const r = img.getBoundingClientRect()
  const x = (e.clientX - r.left) / r.width
  const y = (e.clientY - r.top) / r.height
  if (x < 0 || x > 1 || y < 0 || y > 1) return
  loadCompare(x, y)
})
function placeFocus(x0, y0, w, h) {
  const img = $("upPreview")
  const cr = canvas.getBoundingClientRect()
  const ir = img.getBoundingClientRect()
  const box = $("upFocus")
  box.style.left = ir.left - cr.left + x0 * ir.width + "px"
  box.style.top = ir.top - cr.top + y0 * ir.height + "px"
  box.style.width = w * ir.width + "px"
  box.style.height = h * ir.height + "px"
  box.classList.remove("hidden")
}
async function loadCompare(x, y) {
  if (!up.result) return
  up.focus = { x, y }
  const seq = ++compareSeq
  // Answer the click at once: move the box where the crop will be and dim
  // the comparison until the new crop arrives.
  const fw = Math.min(1, 360 / up.result.width)
  const fh = Math.min(1, 360 / up.result.height)
  placeFocus(Math.max(0, Math.min(1 - fw, x - fw / 2)), Math.max(0, Math.min(1 - fh, y - fh / 2)), fw, fh)
  frame.classList.add("loading")
  try {
    const crop = await invoke("compare_crop", {
      inputPath: up.file.path,
      outputPath: up.result.output_path,
      centerX: x,
      centerY: y,
      size: 360,
    })
    if (seq !== compareSeq) return // a newer click already asked for another spot
    setImageFromDataUrl($("upBefore"), crop.before)
    setImageFromDataUrl($("upAfter"), crop.after)
    $("upCompare").classList.remove("hidden")
    $("upHint").classList.remove("hidden")
    $("upCompareInfo").textContent = `放大後的 ${crop.size}×${crop.size} 區塊（位置 ${crop.x}, ${crop.y}）`
    placeFocus(crop.x / up.result.width, crop.y / up.result.height, crop.size / up.result.width, crop.size / up.result.height)
    setSplit(split)
  } catch (e) {
    if (seq === compareSeq) toast("細節比較載入失敗：" + errorText(e), "err", 7000, "page-upscale")
  } finally {
    if (seq === compareSeq) frame.classList.remove("loading")
  }
}
const frame = $("upCompareFrame")
let split = 0.5
function setSplit(t) {
  split = Math.max(0, Math.min(1, t))
  $("upAfterWrap").style.clipPath = `inset(0 0 0 ${split * 100}%)`
  $("upHandle").style.left = `calc(${split * 100}% - 1px)`
  frame.setAttribute("aria-valuenow", String(Math.round(split * 100)))
}
let dragging = false
frame.addEventListener("pointerdown", (e) => {
  if (e.button !== 0) return
  e.preventDefault()
  dragging = true
  try {
    frame.setPointerCapture(e.pointerId)
  } catch {}
  frame.focus({ preventScroll: true })
  moveSplit(e)
})
frame.addEventListener("pointermove", (e) => dragging && moveSplit(e))
const stopDrag = () => (dragging = false)
frame.addEventListener("pointerup", stopDrag)
frame.addEventListener("pointercancel", stopDrag)
frame.addEventListener("lostpointercapture", stopDrag)
frame.addEventListener("keydown", (e) => {
  const step = e.shiftKey ? 0.1 : 0.02
  if (e.key === "ArrowLeft") setSplit(split - step)
  else if (e.key === "ArrowRight") setSplit(split + step)
  else if (e.key === "Home") setSplit(0)
  else if (e.key === "End") setSplit(1)
  else return
  e.preventDefault()
})
function moveSplit(e) {
  const r = frame.getBoundingClientRect()
  setSplit((e.clientX - r.left) / r.width)
}

// ===================== 格式轉換 =====================
const cv = { file: null }
const cvPicker = createFormatPicker($("cvFormats"), {
  value: prefs.get("cv:target", "jpg"),
  onChange: (v) => {
    prefs.set("cv:target", v)
    syncCvQuality()
  },
})
const cvQuality = $("cvQuality")
cvQuality.addEventListener("input", () => {
  $("cvQualityVal").textContent = cvQuality.value
  prefs.set("cv:quality:" + cvPicker.get(), Number(cvQuality.value))
})
function syncCvQuality() {
  const fmt = cvPicker.get()
  const rule = qualityRule(fmt)
  $("cvQualityField").classList.toggle("hidden", !rule.show)
  if (rule.show) {
    cvQuality.min = String(rule.min)
    cvQuality.max = String(rule.max)
    cvQuality.value = String(prefs.get("cv:quality:" + fmt, fmt === "webp" ? 80 : 85))
    $("cvQualityVal").textContent = cvQuality.value
    $("cvQualityLabel").textContent = rule.label
    $("cvQualityHint").textContent = rule.hint
  }
  if (cv.file && extOf(cv.file.name).replace("jpeg", "jpg") === fmt) {
    $("cvQualityHint").textContent = "和原檔同格式：會重新編碼一次"
  }
}
async function pickConvertImage() {
  try {
    const path = await invoke("select_image")
    if (path) setCvFile(await loadFromPath(path))
  } catch (e) {
    toast("開啟失敗：" + errorText(e), "err")
  }
}
wireDrop($("cvDrop"), async (file) => {
  try {
    setCvFile(await loadFromFile(file))
  } catch (e) {
    toast("開啟失敗：" + errorText(e), "err")
  }
}, pickConvertImage)
$("cvChange").addEventListener("click", pickConvertImage)
function setCvFile(file) {
  cv.file = file
  $("cvDrop").classList.add("hidden")
  $("cvInfo").classList.remove("hidden")
  setImageFromDataUrl($("cvThumb"), file.preview)
  $("cvName").textContent = file.name
  $("cvFmt").textContent = file.format
  $("cvDims").textContent = fmtDims(file.width, file.height)
  $("cvSize").textContent = fmtBytes(file.size)
  $("cvAnim").classList.toggle("hidden", !file.animated)
  $("cvStart").disabled = false
  $("cvResult").classList.add("hidden")
  syncCvQuality()
  if (!file.isTemp) addRecent(file.path)
}
$("cvStart").addEventListener("click", async () => {
  if (!cv.file) return
  const fmt = cvPicker.get()
  const ext = fmt === "pnm" ? "ppm" : fmt
  const defaultName = `${stemOf(cv.file.name)}.${ext}`
  const savePath = await invoke("select_save_path", { defaultName, filters: saveFilters(ext) })
  if (!savePath) return
  const chosen = extOf(savePath) || ext
  const btn = $("cvStart")
  btn.disabled = true
  btn.classList.add("busy")
  try {
    const res = await invoke("convert_image", {
      inputPath: cv.file.path,
      outputPath: savePath,
      format: chosen,
      quality: clampQ(chosen, Number(cvQuality.value)),
    })
    showCvResult(res, chosen)
    addRecent(savePath)
  } catch (e) {
    const box = $("cvResult")
    box.className = "result err"
    const detail = errorDetail(e)
    box.replaceChildren(...[h("h3", { text: "轉換失敗" }), h("p", { class: "err-text", text: errorText(e) }), detail ? h("div", { class: "path", text: "詳細：" + detail }) : null].filter(Boolean))
  } finally {
    btn.disabled = false
    btn.classList.remove("busy")
  }
})
function showCvResult(res, fmt) {
  const inB = res.input_bytes || cv.file.size
  const outB = res.output_bytes
  const max = Math.max(inB, outB, 1)
  const pct = inB ? Math.round(((outB - inB) / inB) * 100) : 0
  const box = $("cvResult")
  box.className = "result"
  const barIn = h("i")
  const barOut = h("i")
  box.replaceChildren(
    ...[
    h("h3", {}, [h("span", { class: "ok", text: "✓" }), `已轉成 ${fmt.toUpperCase()}`]),
    h("div", { class: "size-bars" }, [
      h("div", { class: "size-bar" }, [h("span", { text: "原檔" }), h("div", { class: "track" }, [barIn]), h("b", { text: fmtBytes(inB) })]),
      h("div", { class: "size-bar out" }, [h("span", { text: "新檔" }), h("div", { class: "track" }, [barOut]), h("b", { text: fmtBytes(outB) })]),
    ]),
    h("div", { class: "delta " + (pct <= 0 ? "down" : "up"), text: pct <= 0 ? `小了 ${Math.abs(pct)}%` : `大了 ${pct}%` }),
    cv.file?.animated ? h("div", { class: "pill warn", text: "這是動圖：只轉了第一格" }) : null,
    h("div", { class: "path", text: res.output_path }),
    ].filter(Boolean)
  )
  box.scrollIntoView({ behavior: "smooth", block: "nearest" })
  requestAnimationFrame(() => {
    barIn.style.width = (inB / max) * 100 + "%"
    barOut.style.width = (outB / max) * 100 + "%"
  })
}

// ===================== Batch pages =====================
createBatchPage($("bu"), "upscale")
createBatchPage($("bc"), "convert")

// ===================== 設定 =====================
function renderSettings() {
  const cards = $("stOutMode").querySelectorAll(".radio-card")
  const mode = settings.output_folder ? "folder" : "source"
  cards.forEach((c) => c.classList.toggle("on", c.dataset.mode === mode))
  $("stFolderText").textContent = settings.output_folder || "尚未選擇"
  const tpl = $("stTemplate")
  if (document.activeElement !== tpl) tpl.value = settings.filename_template || DEFAULT_TEMPLATE
  $("stTplPreview").textContent = "例：" + renderTemplate("C:/圖片/photo.jpg", { mode: "scale", factor: 2 }, "jpg", tpl.value)
  const list = $("stRecent")
  const files = settings.recent_files || []
  list.replaceChildren(
    ...(files.length
      ? files.map((p) =>
          h("button", { class: "recent-item", title: p, onclick: () => openRecent(p) }, [h("span", { html: icons.files }), h("span", { text: baseName(p) })])
        )
      : [h("div", { class: "muted small", text: "還沒有紀錄" })])
  )
}
onSettings(renderSettings)
$("stOutMode").addEventListener("click", async (e) => {
  const card = e.target.closest(".radio-card")
  if (!card) return
  if (card.dataset.mode === "source") {
    await saveSettings({ output_folder: null })
    toast("放大結果會存在原圖旁邊", "ok")
  } else {
    const folder = await invoke("select_output_folder", { remember: true })
    if (!folder) return
    await saveSettings({ output_folder: folder })
    toast("放大結果會存到 " + folder, "ok")
  }
})
$("stTemplate").addEventListener("input", (e) => {
  $("stTplPreview").textContent = "例：" + renderTemplate("C:/圖片/photo.jpg", { mode: "scale", factor: 2 }, "jpg", e.target.value)
})
$("stTemplate").addEventListener("change", (e) => saveSettings({ filename_template: e.target.value.trim() || DEFAULT_TEMPLATE }))
async function openRecent(path) {
  try {
    setUpFile(await loadFromPath(path))
    go("upscale")
  } catch (e) {
    toast("無法開啟：" + errorText(e), "err")
  }
}

// ===================== helpers =====================
const SAVE_FILTERS = [
  ["PNG", "png"],
  ["JPEG", "jpg", "jpeg"],
  ["WebP", "webp"],
  ["GIF", "gif"],
  ["TIFF", "tiff", "tif"],
  ["BMP", "bmp"],
  ["ICO", "ico"],
  ["PNM", "ppm", "pnm", "pgm", "pbm", "pam"],
]
/** Windows uses the first filter as the default type, so put `ext` first. */
function saveFilters(ext) {
  const i = SAVE_FILTERS.findIndex((f) => f.slice(1).includes(ext))
  if (i === -1) return SAVE_FILTERS
  const [name, ...exts] = SAVE_FILTERS[i]
  return [[name, ext, ...exts.filter((e) => e !== ext)], ...SAVE_FILTERS.filter((_, j) => j !== i)]
}
function clampQ(fmt, q) {
  if (fmt === "jpg" || fmt === "jpeg") return Math.max(50, Math.min(100, q))
  return Math.max(1, Math.min(100, q))
}

// ===================== init =====================
;(async function init() {
  $("appVersion").textContent = "v" + VERSION
  $("stVersion").textContent = "CookieSincraft v" + VERSION
  await loadSettings()
  syncUpQuality()
  syncCvQuality()
  go(prefs.get("page", "upscale"))
  // Show the fade and "more below" hint only while settings continue below.
  for (const box of document.querySelectorAll(".controls")) {
    const area = box.querySelector(".controls-scroll")
    if (!area) continue
    const sync = () => box.classList.toggle("has-more", area.scrollTop + area.clientHeight < area.scrollHeight - 2)
    area.addEventListener("scroll", sync, { passive: true })
    new ResizeObserver(sync).observe(area)
    new MutationObserver(sync).observe(area, { childList: true, subtree: true, attributes: true, attributeFilter: ["class"] })
    sync()
  }
  // Keep the window from navigating when a file is dropped outside a zone.
  window.addEventListener("dragover", (e) => e.preventDefault())
  window.addEventListener("drop", (e) => e.preventDefault())
})()

export { OUTPUT_FORMATS }
