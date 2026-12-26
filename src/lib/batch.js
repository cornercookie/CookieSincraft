/* Folder batch page (shared by 批次放大 and 批次轉檔).
 *
 * Flow (task #5, items 8 and 9): pick a folder → pick source format(s) →
 * review the matching files and untick any you don't want → choose the
 * target (format, or resolution) → run, with live progress per file. */
import { invoke, makeChannel } from "./ipc.js"
import { h, toast, isOnScreen, setParts, fmtBytes, fmtDims, baseName, dirName, joinPath, ring, icons, stemOf, errorText, errorDetail } from "./ui.js"
import { createUpscaleOptions, createFormatPicker, qualityRule, computeSize, OUTPUT_FORMATS } from "./options.js"
import { settings, prefs, outputExt, outputPathFor, saveSettings } from "./store.js"

const FORMAT_LABELS = { png: "PNG", jpg: "JPG", webp: "WebP", gif: "GIF", tiff: "TIFF", bmp: "BMP", ico: "ICO", pnm: "PNM", tga: "TGA", qoi: "QOI" }
const PAGE_SIZE = 300

export function createBatchPage(root, kind) {
  const isUpscale = kind === "upscale"
  const key = (k) => `${kind}:${k}`

  const state = {
    folder: null,
    recursive: prefs.get(key("recursive"), false),
    files: [], // ScannedFile + { on }
    formats: new Set(),
    search: "",
    shown: PAGE_SIZE,
    outMode: prefs.get(key("outMode"), "source"),
    outFolder: null,
    conflict: prefs.get(key("conflict"), "rename"),
    keepTree: prefs.get(key("keepTree"), true),
    running: false,
    batchId: null,
  }

  // ---------- Step 1: source ----------
  const pathTitle = h("b", { text: "還沒選資料夾" })
  const pathSub = h("span", { text: "選一個資料夾，會列出裡面所有圖片" })
  const recursive = h("input", { type: "checkbox" })
  recursive.checked = state.recursive
  recursive.addEventListener("change", () => {
    state.recursive = recursive.checked
    prefs.set(key("recursive"), state.recursive)
    if (state.folder) scan()
  })
  const btnFolder = h("button", { class: "btn", onclick: pickFolder }, [
    h("span", { html: icons.folder.replace('stroke="#ffb35c"', 'stroke="currentColor"') }),
    "選擇資料夾",
  ])
  const btnFiles = h("button", { class: "btn btn-ghost", onclick: pickFiles, text: "或挑選多個檔案" })
  const step1 = h("div", { class: "card card-pad" }, [
    h("div", { class: "section-title" }, [h("span", { class: "step-no", text: "1" }), "來源資料夾"]),
    h("div", { class: "folder-pick" }, [
      h("div", { class: "folder-icon", html: icons.folder }),
      h("div", { class: "folder-path grow" }, [pathTitle, pathSub]),
      btnFolder,
    ]),
    h("div", { class: "row wrap list-tools" }, [h("label", { class: "switch" }, [recursive, "包含子資料夾"]), h("span", { class: "grow" }), btnFiles]),
  ])

  // ---------- Step 2: formats + list ----------
  const formatChips = h("div", { class: "chips" })
  const countAside = h("span", { class: "aside" })
  const search = h("input", { class: "input", placeholder: "搜尋檔名…", type: "search" })
  search.addEventListener("input", () => {
    state.search = search.value.trim().toLowerCase()
    state.shown = PAGE_SIZE
    renderList()
  })
  const btnAll = h("button", { class: "btn btn-sm", text: "全選", onclick: () => setAll(true) })
  const btnNone = h("button", { class: "btn btn-sm", text: "全不選", onclick: () => setAll(false) })
  const btnInvert = h("button", { class: "btn btn-sm btn-ghost", text: "反選", onclick: invert })
  const headCheck = h("input", { type: "checkbox", class: "cbox", title: "全選／全不選" })
  headCheck.addEventListener("change", () => setAll(headCheck.checked))
  const body = h("div", { class: "file-body" })
  const table = h("div", { class: "file-table" }, [
    h("div", { class: "file-head" }, [headCheck, h("span", { text: "檔案" }), h("span", { text: "格式" }), h("span", { class: "num", text: "尺寸" }), h("span", { class: "num", text: "大小" })]),
    body,
  ])
  const step2 = h("div", { class: "card card-pad" }, [
    h("div", { class: "section-title" }, [h("span", { class: "step-no", text: "2" }), "來源格式與檔案清單", countAside]),
    h("div", { class: "field-label", text: "要處理資料夾裡哪些來源格式？（可多選，不是輸出格式）" }),
    h("div", { class: "list-tools" }, [formatChips]),
    h("div", { class: "list-tools" }, [search, btnAll, btnNone, btnInvert]),
    table,
  ])

  // ---------- Progress ----------
  const progRing = ring()
  const progTitle = h("b", { text: "準備中…" })
  const progSub = h("span", { text: "" })
  const log = h("div", { class: "log" })
  const btnCancel = h("button", { class: "btn btn-danger btn-sm", text: "取消", onclick: cancel })
  const progress = h("div", { class: "card progress-panel hidden" }, [
    h("div", { class: "ring-wrap" }, [progRing.el, h("div", { class: "prog-meta grow" }, [progTitle, progSub]), btnCancel]),
    log,
  ])

  const left = h("div", { class: "batch-left" }, [step1, step2, progress])

  // ---------- Step 3: options ----------
  const optHost = h("div")
  let upOpts = null
  let fmtPicker = null
  const qualityInput = h("input", { type: "range", min: "50", max: "100", value: String(prefs.get(key("quality"), isUpscale ? 92 : 85)) })
  const qualityVal = h("span", { class: "slider-val", text: qualityInput.value })
  const qualityLabel = h("label", { text: "品質" })
  const qualityHint = h("small", { class: "muted" })
  const qualityField = h("div", { class: "field" }, [qualityLabel, h("div", { class: "slider-row" }, [qualityInput, qualityVal]), qualityHint])
  qualityInput.addEventListener("input", () => {
    qualityVal.textContent = qualityInput.value
    prefs.set(key("quality"), Number(qualityInput.value))
  })
  const upFormat = h("select", { class: "select" }, [
    h("option", { value: "same", text: "與原檔相同" }),
    h("option", { value: "png", text: "PNG（無損）" }),
    h("option", { value: "jpg", text: "JPG" }),
    h("option", { value: "webp", text: "WebP" }),
  ])
  upFormat.value = prefs.get(key("format"), "same")
  upFormat.addEventListener("change", () => {
    prefs.set(key("format"), upFormat.value)
    updateQuality()
  })

  if (isUpscale) {
    upOpts = createUpscaleOptions(optHost, {
      initial: prefs.get(key("opts"), {}),
      onChange: (o) => {
        prefs.set(key("opts"), { algoId: o.algoId, mode: o.mode, factor: o.factor, px: o.px })
        updateSummary()
      },
      previewText: (spec) => batchPreview(spec),
    })
    optHost.append(h("div", { class: "field" }, [h("label", { text: "輸出格式" }), upFormat]))
  } else {
    const grid = h("div", { class: "format-grid two" })
    optHost.append(h("div", { class: "field" }, [h("div", { class: "section-title", text: "轉成哪種格式？" }), grid]))
    fmtPicker = createFormatPicker(grid, {
      value: prefs.get(key("target"), "jpg"),
      onChange: (v) => {
        prefs.set(key("target"), v)
        updateQuality()
        updateSummary()
      },
    })
  }
  optHost.append(qualityField)

  const outCards = h("div", { class: "radio-cards" })
  const outFolderText = h("span", { text: "點此選擇" })
  function renderOut() {
    outCards.replaceChildren(
      h("button", { class: "radio-card" + (state.outMode === "source" ? " on" : ""), onclick: () => setOut("source") }, [h("b", { text: "原資料夾" }), h("span", { text: "存在每個原檔旁邊" })]),
      h("button", { class: "radio-card" + (state.outMode === "folder" ? " on" : ""), onclick: () => setOut("folder", true) }, [h("b", { text: "指定資料夾" }), outFolderText])
    )
    outFolderText.textContent = state.outFolder ? baseName(state.outFolder) || state.outFolder : "點此選擇"
    syncKeepTree()
  }
  async function setOut(mode, pick = false) {
    if (mode === "folder" && (pick || !state.outFolder)) {
      const f = await invoke("select_output_folder", { remember: false })
      if (!f) return
      state.outFolder = f
    }
    state.outMode = mode
    prefs.set(key("outMode"), mode === "folder" ? "source" : mode) // folder grant is per session
    renderOut()
  }
  const keepTree = h("input", { type: "checkbox" })
  keepTree.checked = state.keepTree
  keepTree.addEventListener("change", () => {
    state.keepTree = keepTree.checked
    prefs.set(key("keepTree"), state.keepTree)
  })
  const keepTreeRow = h("label", { class: "switch keep-tree hidden" }, [keepTree, "保留子資料夾結構"])
  function syncKeepTree() {
    keepTreeRow.classList.toggle("hidden", !(state.outMode === "folder" && state.files.some((f) => dirName(f.relative || ""))))
  }
  const conflict = h("select", { class: "select" }, [
    h("option", { value: "rename", text: "自動改名（保留兩個檔）" }),
    h("option", { value: "skip", text: "略過，不處理這張" }),
    h("option", { value: "overwrite", text: "覆寫已存在的檔案" }),
  ])
  conflict.value = state.conflict
  conflict.addEventListener("change", () => {
    state.conflict = conflict.value
    prefs.set(key("conflict"), state.conflict)
  })

  const summaryN = h("b", { text: "0" })
  const summaryS = h("span", { text: "個檔案" })
  const btnStart = h("button", { class: "btn-hero", disabled: true, onclick: start }, [
    h("span", { class: "fill" }),
    h("span", { class: "label", html: (isUpscale ? icons.play : icons.convert) + `<span>${isUpscale ? "開始批次放大" : "開始批次轉檔"}</span>` }),
  ])
  const right = h("aside", { class: "card controls" }, [
    h("div", { class: "controls-scroll" }, [
      h("div", { class: "section-title" }, [h("span", { class: "step-no", text: "3" }), isUpscale ? "放大設定" : "目標格式"]),
      optHost,
      h("div", { class: "field" }, [h("label", { text: "存到哪裡" }), outCards, keepTreeRow]),
      h("div", { class: "field" }, [h("label", { text: "檔名重複時" }), conflict]),
    ]),
    h("div", { class: "controls-foot" }, [h("div", { class: "more-hint", text: "往下捲動還有更多設定" }), h("div", { class: "summary" }, [summaryN, " ", summaryS]), btnStart]),
  ])
  root.append(left, right)

  // ---------- logic ----------
  function updateQuality() {
    const fmt = isUpscale ? upFormat.value : fmtPicker.get()
    const rule = qualityRule(fmt === "same" ? "jpg" : fmt)
    const show = isUpscale ? ["jpg", "webp", "same"].includes(fmt) : rule.show
    qualityField.classList.toggle("hidden", !show)
    if (!show) return
    qualityInput.min = String(rule.min)
    qualityInput.max = String(rule.max)
    if (Number(qualityInput.value) < rule.min) qualityInput.value = String(rule.min)
    qualityVal.textContent = qualityInput.value
    qualityLabel.textContent = fmt === "same" ? "品質（原檔是 JPG／WebP 時套用）" : rule.label
    qualityHint.textContent = rule.hint
  }

  function filtered() {
    return state.files.filter(
      (f) => state.formats.has(f.format) && (!state.search || f.relative.toLowerCase().includes(state.search))
    )
  }
  function selected() {
    return state.files.filter((f) => f.on && state.formats.has(f.format))
  }

  function batchPreview(spec) {
    const sel = selected()
    if (!sel.length) return null
    const sizes = sel.map((f) => computeSize(f.width, f.height, spec)).filter(Boolean)
    const bad = sizes.filter((s) => !s.ok).length
    const first = sel.find((f) => f.width)
    const ex = first ? computeSize(first.width, first.height, spec) : null
    return {
      from: first ? `例：${fmtDims(first.width, first.height)}` : `${sel.length} 張`,
      to: bad ? `${bad} 張超過上限` : ex ? fmtDims(ex.w, ex.h) : "—",
      bad: bad > 0,
    }
  }

  function updateSummary() {
    const sel = selected()
    const bytes = sel.reduce((a, f) => a + (f.size || 0), 0)
    summaryN.textContent = String(sel.length)
    setParts(summaryS, ["個檔案已選", `共 ${fmtBytes(bytes)}`])
    // Say the target on the button itself, so the source-format chips in
    // step 2 cannot be mistaken for the output format (v0.4.1 report).
    const startText = btnStart.querySelector(".label span")
    if (startText && !state.running) {
      if (isUpscale) startText.textContent = "開始批次放大"
      else startText.textContent = `開始批次轉檔，轉成 ${(OUTPUT_FORMATS.find((f) => f.id === fmtPicker.get()) || { name: fmtPicker.get() }).name}`
    }
    countAside.textContent = state.files.length ? `已選 ${sel.length} / ${filtered().length}` : ""
    const list = filtered()
    headCheck.checked = list.length > 0 && list.every((f) => f.on)
    headCheck.indeterminate = list.some((f) => f.on) && !headCheck.checked
    btnStart.disabled = state.running || sel.length === 0
    if (upOpts) upOpts.refresh()
  }

  function renderFormats() {
    const counts = {}
    for (const f of state.files) counts[f.format] = (counts[f.format] || 0) + 1
    const keys = Object.keys(counts).sort((a, b) => counts[b] - counts[a])
    formatChips.replaceChildren(
      ...(keys.length
        ? keys.map((k) =>
            h("button", {
              class: "chip" + (state.formats.has(k) ? " on" : ""),
              onclick: () => {
                state.formats.has(k) ? state.formats.delete(k) : state.formats.add(k)
                state.shown = PAGE_SIZE
                renderFormats()
                renderList()
              },
            }, [`.${(FORMAT_LABELS[k] || k).toLowerCase()}`, h("span", { class: "count", text: String(counts[k]) })])
          )
        : [h("span", { class: "muted small", text: "選好資料夾後，這裡會列出找到的格式" })])
    )
  }

  function renderList() {
    const list = filtered()
    body.replaceChildren()
    if (!state.files.length) {
      body.append(h("div", { class: "empty" }, [h("div", { class: "big", text: "🗂️" }), state.folder ? "這個資料夾裡沒有可處理的圖片" : "還沒有檔案"]))
    } else if (!list.length) {
      body.append(h("div", { class: "empty" }, [h("div", { class: "big", text: "🔎" }), state.formats.size ? "沒有符合的檔案" : "先在上面選一種來源格式"]))
    }
    for (const f of list.slice(0, state.shown)) {
      const cb = h("input", { type: "checkbox", class: "cbox" })
      cb.checked = f.on
      const row = h("div", { class: "file-row" + (f.on ? "" : " off") }, [
        cb,
        h("div", { class: "grow" }, [h("div", { class: "fname", text: f.name, title: f.path }), dirName(f.relative) ? h("div", { class: "fdir", text: dirName(f.relative) }) : null]),
        h("span", { class: "fmt-tag", text: FORMAT_LABELS[f.format] || f.format }),
        h("span", { class: "num", text: fmtDims(f.width, f.height) }),
        h("span", { class: "num", text: fmtBytes(f.size) }),
      ])
      cb.addEventListener("change", () => {
        f.on = cb.checked
        row.classList.toggle("off", !f.on)
        updateSummary()
      })
      body.append(row)
    }
    if (list.length > state.shown) {
      body.append(h("div", { class: "more-row" }, [h("button", { class: "btn btn-sm", text: `再顯示 ${Math.min(PAGE_SIZE, list.length - state.shown)} 個（共 ${list.length}）`, onclick: () => { state.shown += PAGE_SIZE; renderList() } })]))
    }
    updateSummary()
  }

  function setAll(on) {
    for (const f of filtered()) f.on = on
    renderList()
  }
  function invert() {
    for (const f of filtered()) f.on = !f.on
    renderList()
  }

  async function pickFolder() {
    if (state.running) return
    try {
      const folder = await invoke("select_input_folder")
      if (!folder) return
      state.folder = folder
      await scan()
    } catch (e) {
      toast("無法開啟資料夾：" + errorText(e), "err")
    }
  }

  async function scan() {
    pathTitle.textContent = state.folder
    pathSub.textContent = "掃描中…"
    try {
      const res = await invoke("scan_folder", { folder: state.folder, recursive: state.recursive })
      useFiles(res.files)
      pathSub.textContent = `找到 ${res.files.length} 張圖片${res.truncated ? "（已達 20000 張上限）" : ""}${state.recursive ? "，含子資料夾" : ""}`
    } catch (e) {
      pathSub.textContent = "掃描失敗"
      toast("掃描失敗：" + errorText(e), "err")
    }
  }

  async function pickFiles() {
    if (state.running) return
    const paths = await invoke("select_multiple_images")
    if (!paths || !paths.length) return
    state.folder = null
    pathTitle.textContent = `已挑選 ${paths.length} 個檔案`
    pathSub.textContent = dirName(paths[0])
    useFiles(
      paths.map((p) => {
        const ext = (p.split(".").pop() || "").toLowerCase()
        const format = { jpeg: "jpg", jfif: "jpg", tif: "tiff", ppm: "pnm", pgm: "pnm", pbm: "pnm", pam: "pnm" }[ext] || ext
        return { path: p, name: baseName(p), relative: baseName(p), format, size: 0, width: null, height: null }
      })
    )
  }

  function useFiles(files) {
    state.files = files.map((f) => ({ ...f, on: true }))
    const present = new Set(state.files.map((f) => f.format))
    // Keep the user's last source formats when present; otherwise select the
    // most common one (e.g. all .webp) so the list is ready to confirm.
    const remembered = prefs.get(key("sources"), [])
    state.formats = new Set(remembered.filter((f) => present.has(f)))
    if (!state.formats.size && present.size) {
      const counts = {}
      for (const f of state.files) counts[f.format] = (counts[f.format] || 0) + 1
      state.formats.add(Object.keys(counts).sort((a, b) => counts[b] - counts[a])[0])
    }
    state.shown = PAGE_SIZE
    log.replaceChildren()
    progress.classList.add("hidden")
    syncKeepTree()
    renderFormats()
    renderList()
  }

  // ---------- run ----------
  function logItem(kind, file, right, err, note) {
    const icon = { ok: "✓", skip: "–", fail: "✕" }[kind]
    const el = h("div", { class: `log-item ${kind}${note ? " noted" : ""}` }, [
      h("span", { class: "ico", text: icon }),
      h("span", { class: "t", text: baseName(file), title: file }),
      h("span", { class: "r", text: right || "" }),
      err ? h("span", { class: "err", text: kind === "fail" ? errorText(err) : err, title: errorDetail(err) || null }) : null,
      note ? h("span", { class: "note", text: note.text, title: note.title || null }) : null,
    ])
    log.prepend(el)
  }

  async function start() {
    const sel = selected()
    if (!sel.length || state.running) return
    if (state.outMode === "folder" && !state.outFolder) {
      await setOut("folder", true)
      if (!state.outFolder) return
    }
    const outFolder = state.outMode === "folder" ? state.outFolder : null
    const total = sel.length
    let done = 0
    let ok = 0
    let skipped = 0
    let failed = 0
    let savedIn = 0
    let savedOut = 0
    let fellBack = 0
    let animated = 0
    state.running = true
    state.runFormat = isUpscale ? null : fmtPicker.get()
    btnStart.disabled = true
    btnStart.classList.add("busy")
    btnCancel.disabled = false
    btnCancel.classList.remove("hidden")
    progress.classList.remove("hidden")
    log.replaceChildren()
    progRing.set(0)
    progTitle.textContent = `0 / ${total}`
    progSub.textContent = "準備中…"
    progress.scrollIntoView({ behavior: "smooth", block: "nearest" })
    const fill = btnStart.querySelector(".fill")

    const channel = makeChannel((ev) => {
      switch (ev.event) {
        case "Started":
          state.batchId = ev.batch_id
          break
        case "Progress":
          progSub.textContent = `處理中：${baseName(ev.current)}`
          break
        case "ItemCompleted": {
          ok++
          done = ev.done
          const info = ev.info
          if (info) {
            savedIn += info.input_bytes
            savedOut += info.output_bytes
          }
          const notes = []
          if (info?.fallback) {
            fellBack++
            notes.push(/^AI/.test(info.fallback) ? (/Anime4K/.test(info.fallback) ? "AI 無法使用，改用 Anime4K" : "AI 無法使用，改用 CPU Lanczos3") : "GPU 無法使用，改用 CPU Lanczos3")
          }
          if (info?.animated) {
            animated++
            notes.push("動圖：只處理第一格")
          }
          logItem("ok", ev.output_path, info ? (isUpscale ? `${fmtDims(info.width, info.height)} · ${fmtBytes(info.output_bytes)}` : `${fmtBytes(info.input_bytes)} → ${fmtBytes(info.output_bytes)}`) : "", null, notes.length ? { text: notes.join("；"), title: info?.fallback } : null)
          break
        }
        case "ItemSkipped":
          skipped++
          done = ev.done
          logItem("skip", ev.current, "略過", ev.reason)
          break
        case "ItemFailed":
          failed++
          done = ev.done
          logItem("fail", ev.current, "失敗", ev.error)
          break
        case "Completed":
        case "Cancelled":
        case "Failed":
          finish(ev.event, ev.error)
          return
      }
      const pct = (done / total) * 100
      progRing.set(pct)
      fill.style.width = pct + "%"
      progTitle.textContent = `${done} / ${total}`
    })

    function finish(kindOfEnd, error) {
      state.running = false
      state.batchId = null
      btnStart.classList.remove("busy")
      fill.style.width = "0%"
      btnCancel.classList.add("hidden")
      if (kindOfEnd === "Completed") progRing.set(100)
      const parts = [`成功 ${ok}`]
      const target = isUpscale ? null : (OUTPUT_FORMATS.find((f) => f.id === state.runFormat) || { name: state.runFormat }).name
      if (skipped) parts.push(`略過 ${skipped}`)
      if (failed) parts.push(`失敗 ${failed}`)
      if (fellBack) parts.push(`${fellBack} 張改用一般演算法`)
      if (animated) parts.push(`${animated} 張動圖只處理第一格`)
      progTitle.textContent = kindOfEnd === "Completed" ? "完成！" : kindOfEnd === "Cancelled" ? "已取消" : "批次失敗"
      const segs = target ? [`轉成 ${target}`, ...parts] : [...parts]
      if (!isUpscale && savedIn && savedOut) {
        const diff = savedOut - savedIn
        segs.push(`總大小 ${fmtBytes(savedIn)} → ${fmtBytes(savedOut)}`, `${diff <= 0 ? "省下" : "多了"} ${fmtBytes(Math.abs(diff))}`)
      }
      setParts(progSub, segs)
      if (error) progSub.append(" · ", errorText(error))
      // The progress panel shows the result; notify only when the user left the page.
      if (!isOnScreen(root)) toast(`${isUpscale ? "批次放大" : "批次轉檔"}${progTitle.textContent} ${parts.join("、")}`, failed || fellBack ? "warn" : kindOfEnd === "Completed" ? "ok" : "warn", 7000, root.closest(".page")?.id)
      updateSummary()
    }

    const quality = Number(qualityInput.value)
    try {
      if (isUpscale) {
        const o = upOpts.get()
        const tree = outFolder && state.keepTree && state.folder
        const items = sel.map((f) => ({
          input_path: f.path,
          output_path: outputPathFor(f.path, o.spec, outputExt(f.path, upFormat.value), tree && dirName(f.relative) ? joinPath(outFolder, dirName(f.relative).replace(/\//g, sepOf(outFolder))) : outFolder),
        }))
        await invoke("batch_upscale", {
          dto: { items, backend: o.backend, algorithm: o.algorithm, quality, size: o.size, conflict: state.conflict },
          onEvent: channel,
        })
      } else {
        await invoke("batch_convert", {
          dto: { items: sel.map((f) => f.path), format: state.runFormat, quality, output_folder: outFolder, conflict: state.conflict, source_root: outFolder && state.keepTree && state.folder ? state.folder : null },
          onEvent: channel,
        })
      }
    } catch (e) {
      if (state.running) finish("Failed", String(e))
    }
  }

  async function cancel() {
    if (!state.batchId) return
    btnCancel.disabled = true
    try {
      await invoke("cancel_job", { id: state.batchId })
      progSub.textContent = "正在停止，目前這張完成後就會停…"
    } catch (e) {
      btnCancel.disabled = false
    }
  }

  renderOut()
  renderFormats()
  renderList()
  updateQuality()
  return { refresh: updateSummary, stem: stemOf }
}

/** Path separator used by `folder` (Windows paths use "\\"). */
function sepOf(folder) {
  return folder.includes("\\") && !folder.includes("/") ? "\\" : "/"
}

export { OUTPUT_FORMATS }
