/* Browser-only mock of the Rust commands, used for `npm run dev` without
 * Tauri and for UI screenshots. Never loaded inside the desktop app. */
const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

function art(w, h, smooth = true) {
  const c = document.createElement("canvas")
  c.width = w
  c.height = h
  const g = c.getContext("2d")
  const grd = g.createLinearGradient(0, 0, w, h)
  grd.addColorStop(0, "#2b1d4e")
  grd.addColorStop(0.5, "#ff7a8a")
  grd.addColorStop(1, "#ffc86b")
  g.fillStyle = grd
  g.fillRect(0, 0, w, h)
  g.fillStyle = "rgba(255,255,255,0.85)"
  g.beginPath()
  g.arc(w * 0.72, h * 0.32, Math.min(w, h) * 0.12, 0, Math.PI * 2)
  g.fill()
  g.fillStyle = "#1b1433"
  g.beginPath()
  g.moveTo(0, h)
  g.lineTo(w * 0.3, h * 0.45)
  g.lineTo(w * 0.55, h * 0.75)
  g.lineTo(w * 0.8, h * 0.5)
  g.lineTo(w, h * 0.8)
  g.lineTo(w, h)
  g.fill()
  g.strokeStyle = "#ffffff"
  g.lineWidth = Math.max(1, w / 120)
  g.font = `bold ${Math.round(w / 9)}px sans-serif`
  g.fillStyle = "#fff"
  g.fillText("曲奇", w * 0.08, h * 0.25)
  if (!smooth) {
    const t = document.createElement("canvas")
    t.width = w / 6
    t.height = h / 6
    const tg = t.getContext("2d")
    tg.drawImage(c, 0, 0, t.width, t.height)
    g.imageSmoothingEnabled = false
    g.drawImage(t, 0, 0, w, h)
  }
  return c.toDataURL("image/png")
}

const files = [
  ["cover.webp", "webp", 1280, 720, 182_000],
  ["avatar.webp", "webp", 512, 512, 41_000],
  ["banner.webp", "webp", 1920, 600, 240_000],
  ["sticker_01.webp", "webp", 320, 320, 18_000],
  ["sticker_02.webp", "webp", 320, 320, 19_500],
  ["photo_0012.jpg", "jpg", 4032, 3024, 3_400_000],
  ["photo_0013.jpg", "jpg", 3024, 4032, 3_100_000],
  ["logo.png", "png", 800, 800, 92_000],
  ["sub/old_scan.bmp", "bmp", 1700, 2200, 11_200_000],
  ["sub/icon.webp", "webp", 256, 256, 12_000],
  ["sub/deep/party.gif", "gif", 480, 270, 860_000],
]
let settings = { backend: "cpu", algorithm: "Lanczos3", quality: 92, output_folder: null, keep_aspect_ratio: true, filename_template: "{name}_upscaled_{size}.{ext}", recent_files: ["C:/Users/you/Pictures/photo_0012.jpg", "C:/Users/you/Pictures/cover.webp"] }

export async function invoke(cmd, args) {
  switch (cmd) {
    case "read_settings": return { ...settings }
    case "write_settings": settings = { ...args.settings }; return null
    case "add_recent_file": settings.recent_files = [args.path, ...settings.recent_files.filter((p) => p !== args.path)].slice(0, 5); return { ...settings }
    case "select_image": return window.__mockGif ? "C:/Users/you/Pictures/party.gif" : "C:/Users/you/Pictures/sunset.png"
    case "load_image": return { width: 960, height: 640, format: /\.gif$/.test(args.path) ? "GIF" : "PNG", preview: art(960, 640), file_size: 845_000, animated: /\.gif$/.test(args.path) }
    case "select_input_folder": return "C:/Users/you/Pictures/素材"
    case "select_output_folder": return "D:/輸出"
    case "select_save_path": return "C:/Users/you/Pictures/" + args.defaultName
    case "select_multiple_images": return []
    case "cancel_job": return null
    case "scan_folder":
      await sleep(250)
      return {
        folder: args.folder,
        truncated: false,
        files: files
          .filter(([n]) => args.recursive || !n.includes("/"))
          .map(([n, f, w, h, s]) => ({ path: args.folder + "/" + n, name: n.split("/").pop(), relative: n, format: f, size: s, width: w, height: h })),
      }
    case "upscale": {
      const ch = args.onEvent
      if (window.__mockFail) {
        await sleep(200)
        throw "failed to publish staged output to \"D:/輸出/sunset_upscaled_2x.png\": Access is denied. (os error 5)"
      }
      ch.onmessage({ event: "Started", job_id: "job-1" })
      for (let p = 10; p <= 90; p += 20) {
        await sleep(160)
        ch.onmessage({ event: "Progress", stage: "upscaling", percent: p, message: "" })
      }
      const s = args.job.size
      const f = s.mode === "scale" ? s.factor : s.px / 960
      const res = { job_id: "job-1", output_path: args.job.output_path, width: Math.round(960 * f), height: Math.round(640 * f), used_fallback: false, source_width: 960, source_height: 640, output_bytes: 4_120_000 }
      ch.onmessage({ event: "Completed", job_id: "job-1", result: res })
      return res
    }
    case "compare_crop":
      await sleep(120)
      return { before: art(360, 360, false), after: art(360, 360, true), x: Math.round(Math.min(Math.max(args.centerX * 1920 - 180, 0), 1560)), y: Math.round(Math.min(Math.max(args.centerY * 1280 - 180, 0), 920)), size: 360 }
    case "convert_image": return { output_path: args.outputPath, input_bytes: 845_000, output_bytes: 212_000 }
    case "batch_upscale":
    case "batch_convert": {
      const ch = args.onEvent
      const items = args.dto.items
      ch.onmessage({ event: "Started", batch_id: "job-9", total: items.length })
      let i = 0
      for (const it of items) {
        const p = typeof it === "string" ? it : it.input_path
        ch.onmessage({ event: "Progress", batch_id: "job-9", done: i, total: items.length, current: p })
        await sleep(220)
        i++
        if (i === 3) ch.onmessage({ event: "ItemSkipped", batch_id: "job-9", done: i, total: items.length, current: p, reason: "輸出檔已存在" })
        else if (i === 4) ch.onmessage({ event: "ItemFailed", batch_id: "job-9", done: i, total: items.length, current: p, error: "failed to decode image at \"" + p + "\": Format error decoding Png: CRC error" })
        else {
          const fallback = cmd === "batch_upscale" && args.dto.backend === "ai" && i === 2 ? "AI 放大無法使用（找不到可用的 Vulkan 顯示卡，無法執行 AI 放大），已改用 CPU Lanczos3" : undefined
          // Each item reports its own source file's numbers, like the real backend.
          const src = files.find(([n]) => p.endsWith("/" + n)) || [p, "", 960, 640, 180_000]
          const [, , sw, sh, sb] = src
          const up = cmd === "batch_upscale"
          const ratio = { jpg: 0.62, png: 1.9, webp: 0.55, gif: 1.1, bmp: 3.0, tiff: 3.1, ico: 0.4, ppm: 3.0 }[args.dto.format] || 0.7
          const info = up
            ? { input_bytes: sb, output_bytes: Math.round(sb * 3.6), width: sw * 2, height: sh * 2, fallback, animated: /\.gif$/.test(p) }
            : { input_bytes: sb, output_bytes: Math.round(sb * ratio), width: sw, height: sh, fallback, animated: /\.gif$/.test(p) }
          ch.onmessage({ event: "ItemCompleted", batch_id: "job-9", done: i, total: items.length, current: p, output_path: p.replace(/\.\w+$/, up ? "_upscaled_2x.png" : "." + args.dto.format), info })
        }
      }
      ch.onmessage({ event: "Completed", batch_id: "job-9", total: items.length, successes: items.length - (items.length >= 4 ? 2 : items.length >= 3 ? 1 : 0), failures: items.length >= 4 ? 1 : 0 })
      return { batch_id: "job-9", total: items.length }
    }
    default:
      console.warn("mock: unhandled", cmd, args)
      return null
  }
}
