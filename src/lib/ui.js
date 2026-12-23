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
  if (n < 1024) return `${n} B`
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`
  if (n < 1024 * 1024 * 1024) return `${(n / 1024 / 1024).toFixed(1)} MB`
  return `${(n / 1024 / 1024 / 1024).toFixed(2)} GB`
}

export const fmtDims = (w, h) => (w && h ? `${w} × ${h}` : "—")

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

export function toast(message, kind = "info", ms = 4200) {
  const box = $("toasts")
  const el = h("div", { class: `toast ${kind}`, text: message })
  box.append(el)
  setTimeout(() => {
    el.classList.add("out")
    setTimeout(() => el.remove(), 400)
  }, ms)
}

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
