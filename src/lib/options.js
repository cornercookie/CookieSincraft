/* Shared upscale options: algorithm cards + aspect-preserving size picker. */
import { h } from "./ui.js"

export const ALGORITHMS = [
  { id: "ai:realesrgan-anime", backend: "ai", algorithm: "realesrgan-anime", icon: "🤖", name: "AI 動漫", desc: "Real-ESRGAN，線條乾淨、去 JPEG 雜點", tag: "AI" },
  { id: "ai:realesrgan-photo", backend: "ai", algorithm: "realesrgan-photo", icon: "📷", name: "AI 照片", desc: "Real-ESRGAN，補出紋理，速度較慢", tag: "AI" },
  { id: "cpu:Lanczos3", backend: "cpu", algorithm: "Lanczos3", icon: "✨", name: "標準清晰", desc: "任何圖都適用，最穩定", tag: "CPU" },
  { id: "gpu:Anime4K", backend: "gpu", algorithm: "Anime4K", icon: "🎨", name: "動漫線條", desc: "卡通、插畫、線稿最佳", tag: "GPU" },
  { id: "gpu:FSR 1.0", backend: "gpu", algorithm: "FSR 1.0", icon: "⚡", name: "銳利邊緣", desc: "照片、遊戲截圖", tag: "GPU" },
  { id: "gpu:NIS", backend: "gpu", algorithm: "NIS", icon: "🔍", name: "細節強化", desc: "銳化較強，救模糊圖", tag: "GPU" },
]
export const MORE_ALGORITHMS = [
  { id: "cpu:CatmullRom", backend: "cpu", algorithm: "CatmullRom", label: "Catmull-Rom" },
  { id: "cpu:Bilinear", backend: "cpu", algorithm: "Bilinear", label: "雙線性（柔和）" },
  { id: "cpu:Nearest", backend: "cpu", algorithm: "Nearest", label: "最近鄰（像素風）" },
  { id: "gpu:Bilinear", backend: "gpu", algorithm: "Bilinear", label: "GPU 雙線性" },
]
const ALL = [...ALGORITHMS, ...MORE_ALGORITHMS]

const SIZE_MODES = [
  { id: "scale", label: "倍率" },
  { id: "width", label: "寬度" },
  { id: "height", label: "高度" },
  { id: "long_edge", label: "長邊" },
]
const SCALE_PRESETS = [1.5, 2, 3, 4]
export const MAX_DIM = 8192

/** Compute the output size the backend will produce (same rounding). */
export function computeSize(w, h, spec) {
  if (!w || !h) return null
  let s
  switch (spec.mode) {
    case "scale": s = spec.factor; break
    case "width": s = spec.px / w; break
    case "height": s = spec.px / h; break
    case "long_edge": s = spec.px / Math.max(w, h); break
    default: return null
  }
  if (!(s > 0) || !isFinite(s)) return null
  let ow = Math.max(1, Math.round(w * s))
  let oh = Math.max(1, Math.round(h * s))
  if (spec.mode === "width") ow = spec.px
  if (spec.mode === "height") oh = spec.px
  return { w: ow, h: oh, ok: ow <= MAX_DIM && oh <= MAX_DIM, scale: s }
}

/** Label used in file names ({size}). */
export function sizeLabel(spec) {
  switch (spec.mode) {
    case "scale": return `${+spec.factor.toFixed(2)}x`
    case "width": return `w${spec.px}`
    case "height": return `h${spec.px}`
    case "long_edge": return `long${spec.px}`
  }
  return ""
}

/**
 * Render the options into `host`. `getSource()` returns {w,h} or null for the
 * live size preview (single image), or a summary function for batches.
 */
export function createUpscaleOptions(host, { initial = {}, onChange = () => {}, previewText } = {}) {
  let algoId = initial.algoId || "cpu:Lanczos3"
  let mode = initial.mode || "scale"
  let factor = initial.factor || 2
  let px = initial.px || 1920

  const algoGrid = h("div", { class: "algo-grid" })
  const moreChips = h("div", { class: "chips" })
  const more = h("details", { class: "more" }, [h("summary", { text: "更多演算法" }), moreChips])
  const seg = h("div", { class: "seg" })
  const chips = h("div", { class: "chips" })
  const customInput = h("input", { class: "input", type: "number", min: "1", max: "8", step: "0.1" })
  const pxInput = h("input", { class: "input", type: "number", min: "16", max: String(MAX_DIM), step: "1" })
  const unit = h("span", { class: "muted small" })
  const numRow = h("div", { class: "num-row" }, [customInput, pxInput, unit])
  const flow = h("div", { class: "dim-flow" })

  host.append(
    h("div", { class: "field" }, [h("div", { class: "section-title", text: "演算法" }), algoGrid, more]),
    h("div", { class: "field" }, [
      h("div", { class: "section-title" }, [h("span", { text: "輸出尺寸" }), h("span", { class: "aside", text: "一律保持原圖比例" })]),
      seg,
      chips,
      numRow,
      flow,
    ])
  )

  function renderAlgos() {
    algoGrid.replaceChildren(
      ...ALGORITHMS.map((a) =>
        h("button", { class: "algo" + (a.id === algoId ? " on" : ""), onclick: () => setAlgo(a.id) }, [
          h("span", { class: "algo-tag" + (a.tag === "AI" ? " ai" : ""), text: a.tag }),
          h("span", { class: "algo-icon", text: a.icon }),
          h("span", { class: "algo-name", text: a.name }),
          h("span", { class: "algo-desc", text: a.desc }),
        ])
      )
    )
    moreChips.replaceChildren(
      ...MORE_ALGORITHMS.map((a) =>
        h("button", { class: "chip" + (a.id === algoId ? " on" : ""), text: a.label, onclick: () => setAlgo(a.id) })
      )
    )
    if (MORE_ALGORITHMS.some((a) => a.id === algoId)) more.open = true
  }
  function setAlgo(id) {
    algoId = id
    renderAlgos()
    changed()
  }
  function renderSize() {
    seg.replaceChildren(
      ...SIZE_MODES.map((m) =>
        h("button", { class: m.id === mode ? "on" : "", text: m.label, onclick: () => { mode = m.id; renderSize(); changed() } })
      )
    )
    const isScale = mode === "scale"
    chips.classList.toggle("hidden", !isScale)
    customInput.classList.toggle("hidden", !isScale)
    pxInput.classList.toggle("hidden", isScale)
    unit.textContent = isScale ? "倍（1–8）" : "像素"
    if (isScale) {
      chips.replaceChildren(
        ...SCALE_PRESETS.map((f) =>
          h("button", { class: "chip" + (f === factor ? " on" : ""), text: `${f}×`, onclick: () => { factor = f; customInput.value = String(f); renderSize(); changed() } })
        )
      )
      customInput.value = String(factor)
    } else {
      pxInput.value = String(px)
    }
    updatePreview()
  }
  customInput.addEventListener("input", () => {
    const v = parseFloat(customInput.value)
    if (v >= 1 && v <= 8) {
      factor = Math.round(v * 100) / 100
      chips.querySelectorAll(".chip").forEach((c) => c.classList.toggle("on", parseFloat(c.textContent) === factor))
      changed()
    }
  })
  pxInput.addEventListener("input", () => {
    const v = parseInt(pxInput.value, 10)
    if (v >= 1) {
      px = v
      changed()
    }
  })

  function spec() {
    return mode === "scale" ? { mode, factor } : { mode, px }
  }
  function apiSize() {
    const s = spec()
    return s.mode === "scale" ? { mode: "scale", factor: s.factor } : { mode: s.mode, px: s.px }
  }
  function updatePreview() {
    const info = previewText ? previewText(spec()) : null
    flow.replaceChildren()
    flow.classList.toggle("bad", !!(info && info.bad))
    if (!info) {
      flow.append(h("span", { class: "dim", text: "選好圖片後會顯示輸出尺寸" }))
      return
    }
    flow.append(
      h("span", { class: "dim", text: info.from }),
      h("span", { class: "arrow", text: "→" }),
      h("span", { class: "dim out", text: info.to })
    )
  }
  function changed() {
    updatePreview()
    onChange(get())
  }
  function get() {
    const a = ALL.find((x) => x.id === algoId) || ALGORITHMS[0]
    return { algoId, backend: a.backend, algorithm: a.algorithm, spec: spec(), size: apiSize(), mode, factor, px }
  }

  renderAlgos()
  renderSize()
  return { get, refresh: updatePreview }
}

export const OUTPUT_FORMATS = [
  { id: "jpg", name: "JPG", desc: "照片最通用，檔案小", lossy: true },
  { id: "png", name: "PNG", desc: "無損，支援透明", lossy: false },
  { id: "webp", name: "WebP", desc: "比 JPG 更小，網頁用", lossy: true },
  { id: "gif", name: "GIF", desc: "256 色，舊式動圖格式", lossy: false },
  { id: "tiff", name: "TIFF", desc: "印刷、存檔用", lossy: false },
  { id: "bmp", name: "BMP", desc: "未壓縮點陣圖", lossy: false },
  { id: "ico", name: "ICO", desc: "圖示，最大 256 px", lossy: false },
  { id: "pnm", name: "PPM", desc: "Netpbm 原始格式", lossy: false },
]

/** Format picker cards. */
export function createFormatPicker(host, { value = "jpg", onChange = () => {} } = {}) {
  let current = value
  function render() {
    host.replaceChildren(
      ...OUTPUT_FORMATS.map((f) =>
        h("button", { class: "fmt" + (f.id === current ? " on" : ""), onclick: () => { current = f.id; render(); onChange(current) } }, [
          h("b", { text: f.name }),
          h("span", { text: f.desc }),
        ])
      )
    )
  }
  render()
  return { get: () => current, set: (v) => { current = v; render() } }
}

/** Quality slider rules per format. Returns {show, min, max, label, hint}. */
export function qualityRule(format) {
  if (format === "jpg") return { show: true, min: 50, max: 100, label: "JPG 品質", hint: "數字越高越清楚、檔案越大；85–92 通常剛好" }
  if (format === "webp") return { show: true, min: 30, max: 100, label: "WebP 品質", hint: "100 為無損（檔案較大）；80 左右通常比 JPG 小很多" }
  return { show: false }
}
