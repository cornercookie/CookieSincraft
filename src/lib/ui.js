/* Small DOM / formatting helpers shared by every page. */
export const $ = (id) => document.getElementById(id)

/** Create an element: h("div", { class: "x", text: "hi", onclick }, [children]) */
export function h(tag, props = {}, children = []) {
  const el = document.createElement(tag)
  for (const [k, v] of Object.entries(props)) {
    if (v === undefined || v === null || v === false) continue
    if (k === "class") el.className = v
    else if (k === "text") el.textContent = v
    else if (k === "html") el.innerHTML = v // only for static, trusted markup
    else if (k.startsWith("on")) el.addEventListener(k.slice(2), v)
    else if (k === "dataset") Object.assign(el.dataset, v)
    else if (v === true) el.setAttribute(k, "")
    else el.setAttribute(k, v)
  }
  for (const c of [].concat(children)) {
    if (c === null || c === undefined || c === false) continue
    el.append(c instanceof Node ? c : document.createTextNode(String(c)))
  }
  return el
}

export function fmtBytes(n) {
  if (!n && n !== 0) return "—"
  if (n < 1024) return `${n}\u00a0B`
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)}\u00a0KB`
  if (n < 1024 * 1024 * 1024) return `${(n / 1024 / 1024).toFixed(1)}\u00a0MB`
  return `${(n / 1024 / 1024 / 1024).toFixed(2)}\u00a0GB`
}

export const fmtDims = (w, h) => (w && h ? `${w}\u00a0×\u00a0${h}` : "—")

/** Fill `el` with " · "-separated parts that each stay on one line, so a
 * number is never split from its unit or across its decimal point. */
export function setParts(el, parts) {
  el.replaceChildren()
  parts.filter(Boolean).forEach((p, i) => {
    if (i) el.append(" · ")
    el.append(h("span", { class: "nb", text: p }))
  })
}

export function baseName(p) {
  return (p || "").split(/[/\\]/).pop()
}
export function dirName(p) {
  const i = Math.max(p.lastIndexOf("/"), p.lastIndexOf("\\"))
  return i === -1 ? "" : p.slice(0, i)
}
export function extOf(p) {
  const n = baseName(p)
  const i = n.lastIndexOf(".")
  return i > 0 ? n.slice(i + 1).toLowerCase() : ""
}
export function stemOf(p) {
  const n = baseName(p)
  const i = n.lastIndexOf(".")
  return i > 0 ? n.slice(0, i) : n
}
export function joinPath(dir, name) {
  if (!dir) return name
  const sep = dir.includes("\\") && !dir.includes("/") ? "\\" : "/"
  return dir.endsWith("/") || dir.endsWith("\\") ? dir + name : dir + sep + name
}

/** Data URL (from Rust) -> blob: URL; CSP allows blob: images, not data:. */
const liveUrls = new WeakMap()
export function setImageFromDataUrl(img, dataUrl) {
  const old = liveUrls.get(img)
  if (old) URL.revokeObjectURL(old)
  const [, b64] = dataUrl.split(";base64,")
  const bytes = atob(b64)
  const buf = new Uint8Array(bytes.length)
  for (let i = 0; i < bytes.length; i++) buf[i] = bytes.charCodeAt(i)
  const url = URL.createObjectURL(new Blob([buf], { type: "image/png" }))
  liveUrls.set(img, url)
  img.src = url
}

/** Page a toast belongs to: the page that was showing when it was raised,
 * or the page whose work finished in the background (`page` argument). */
const activePage = () => document.querySelector(".page.active")?.id || ""

function dropToast(el) {
  if (!el.isConnected || el.classList.contains("out")) return
  el.classList.add("out")
  setTimeout(() => el.remove(), 350)
}

/** Short notice at the top right. It closes by itself (4–7 s), has a close
 * button, and is cleared when the user changes page (see clearToastsFor). */
export function toast(message, kind = "info", ms = 4200, page = activePage()) {
  const box = $("toasts")
  const el = h("div", { class: `toast ${kind}`, role: kind === "err" ? "alert" : "status", dataset: { page } }, [
    h("span", { class: "toast-text", text: message }),
    h("button", { class: "toast-close", type: "button", title: "關閉", "aria-label": "關閉", text: "×", onclick: () => dropToast(el) }),
  ])
  box.append(el)
  setTimeout(() => dropToast(el), Math.max(ms, kind === "err" ? 7000 : ms))
}

/** On a page change: drop the notices about the page being left and about the
 * page being opened (its own panels show the result). Notices raised for a
 * page the user is not on (background batch done) stay until then. */
export function clearToastsFor(...pages) {
  for (const el of document.querySelectorAll("#toasts .toast")) {
    if (pages.includes(el.dataset.page)) dropToast(el)
  }
}

/** True when the page holding `el` is the one on screen. */
export const isOnScreen = (el) => !!el?.closest(".page")?.classList.contains("active")

/** Simple modal; resolves with the chosen button value. */
export function modal(title, message, buttons) {
  return new Promise((resolve) => {
    const back = h("div", { class: "modal-back" })
    const row = h("div", { class: "row" })
    for (const b of buttons) {
      row.append(
        h("button", {
          class: b.primary ? "btn btn-primary-lite" : "btn",
          text: b.label,
          onclick: () => {
            back.remove()
            resolve(b.value)
          },
        })
      )
    }
    back.append(h("div", { class: "card modal" }, [h("h3", { text: title }), h("p", { text: message }), row]))
    document.body.append(back)
  })
}

/** Progress ring (SVG). Returns { el, set(pct) } */
export function ring() {
  const NS = "http://www.w3.org/2000/svg"
  const svg = document.createElementNS(NS, "svg")
  svg.setAttribute("viewBox", "0 0 100 100")
  svg.setAttribute("class", "ring")
  const r = 42
  const c = 2 * Math.PI * r
  const bg = document.createElementNS(NS, "circle")
  bg.setAttribute("class", "bg")
  const fg = document.createElementNS(NS, "circle")
  fg.setAttribute("class", "fg")
  for (const el of [bg, fg]) {
    el.setAttribute("cx", "50")
    el.setAttribute("cy", "50")
    el.setAttribute("r", String(r))
  }
  fg.setAttribute("stroke-dasharray", String(c))
  fg.setAttribute("stroke-dashoffset", String(c))
  const text = document.createElementNS(NS, "text")
  text.setAttribute("x", "50")
  text.setAttribute("y", "57")
  text.setAttribute("text-anchor", "middle")
  text.textContent = "0%"
  svg.append(bg, fg, text)
  return {
    el: svg,
    set(pct) {
      const v = Math.max(0, Math.min(100, pct))
      fg.setAttribute("stroke-dashoffset", String(c * (1 - v / 100)))
      text.textContent = `${Math.round(v)}%`
    },
  }
}

export const icons = {
  folder:
    '<svg viewBox="0 0 24 24" fill="none" stroke="#ffb35c" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg>',
  files:
    '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7z"/><path d="M14 2v6h6"/></svg>',
  play: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3l1.9 5.8L20 10l-5 3.6L16.2 20 12 16.6 7.8 20 9 13.6 4 10l6.1-1.2z"/></svg>',
  convert:
    '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M17 1l4 4-4 4"/><path d="M3 11V9a4 4 0 0 1 4-4h14"/><path d="M7 23l-4-4 4-4"/><path d="M21 13v2a4 4 0 0 1-4 4H3"/></svg>',
}

/* Backend errors are mostly English developer text ("access denied: …",
 * "failed to decode image at …"). Turn them into plain Chinese for the user and
 * keep the original as a detail line / tooltip for bug reports. */
const ERROR_RULES = [
  [/same file as the input/i, "輸出檔不能覆蓋原始圖片，請換個檔名或資料夾"],
  [/access denied|not authorized|access is denied|permission denied/i, "沒有權限存取這個位置，請用選擇按鈕重新選一次檔案或資料夾"],
  [/reserved device name|invalid (suggested )?file ?name/i, "檔名不能用（含有 Windows 不允許的字元或保留名稱，例如 CON、NUL）"],
  [/output file already exists/i, "輸出檔已經存在，沒有覆寫"],
  [/base64 input too large|temp quota exceeded/i, "拖放的檔案太大，請改用點選的方式開啟"],
  [/target dimensions exceed|estimated buffer size|超過單邊/i, "輸出尺寸太大（單邊最多 8192 像素），請降低倍率或目標尺寸"],
  [/exceed(s)? .*(limit|maximum)|512 MiB|decoded image buffer/i, "圖片太大，超過可以處理的上限（單邊 16384 像素）"],
  [/failed to open image|No such file|cannot find the (file|path)/i, "打不開這個檔案：可能已被移動、刪除，或正被其他程式使用"],
  [/could not determine image format|failed to decode|decode error|invalid WebP|SOF marker|unsupported image format '/i, "讀不出這張圖：檔案可能損壞，或不是支援的圖片格式"],
  [/staging|failed to publish|failed to write temp|failed to flush|No space left|disk full|Read-only|read-only/i, "無法寫入輸出位置：資料夾可能是唯讀、空間不足或沒有權限"],
  [/another job is running/i, "已經有工作在執行，請等它完成"],
  [/rate limit/i, "操作太頻繁，請稍候再試"],
  [/no items to process/i, "沒有要處理的檔案"],
  [/quality .*outside|invalid quality/i, "品質數值超出可用範圍"],
  [/panicked/i, "程式內部發生錯誤，請再試一次；持續發生請回報"],
  [/GPU|wgpu|adapter|Vulkan|DX12/i, "顯示卡無法執行這個演算法，請改用 CPU 演算法"],
]
const hasCjk = (s) => /[\u3400-\u9fff]/.test(s)
export function errorText(e) {
  const raw = String(e?.message || e || "")
  for (const [re, text] of ERROR_RULES) if (re.test(raw)) return text
  if (hasCjk(raw)) return raw
  return "發生錯誤，請再試一次"
}
/** Original message, when it adds something beyond the friendly text. */
export function errorDetail(e) {
  const raw = String(e?.message || e || "")
  return raw && raw !== errorText(e) ? raw : ""
}
