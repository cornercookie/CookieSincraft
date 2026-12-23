/* App settings (backend settings.json) + small UI prefs (localStorage). */
import { invoke } from "./ipc.js"
import { baseName, stemOf, extOf, dirName, joinPath } from "./ui.js"
import { sizeLabel } from "./options.js"

export const DEFAULT_TEMPLATE = "{name}_upscaled_{size}.{ext}"
export const WRITABLE = new Set(["png", "jpg", "jpeg", "webp", "gif", "tif", "tiff", "bmp", "ico", "ppm", "pnm", "pgm", "pbm", "pam"])

export const settings = {
  backend: "cpu",
  algorithm: "Lanczos3",
  quality: 92,
  output_folder: null,
  keep_aspect_ratio: true,
  filename_template: DEFAULT_TEMPLATE,
  recent_files: [],
}
const listeners = new Set()
export const onSettings = (fn) => listeners.add(fn)

export async function loadSettings() {
  try {
    Object.assign(settings, await invoke("read_settings"))
  } catch (e) {
    console.error("read_settings failed", e)
  }
  if (!settings.filename_template) settings.filename_template = DEFAULT_TEMPLATE
  listeners.forEach((fn) => fn(settings))
}

export async function saveSettings(patch = {}) {
  Object.assign(settings, patch)
  try {
    await invoke("write_settings", { settings })
  } catch (e) {
    console.error("write_settings failed", e)
  }
  listeners.forEach((fn) => fn(settings))
}

export async function addRecent(path) {
  if (!path || /[/\\]cookiesincraft[/\\]/i.test(path)) return // never drag-drop temp files
  try {
    Object.assign(settings, await invoke("add_recent_file", { path }))
    listeners.forEach((fn) => fn(settings))
  } catch (e) {
    console.warn("add_recent_file failed", e)
  }
}

export const prefs = {
  get(key, fallback) {
    try {
      const v = localStorage.getItem("cs:" + key)
      return v === null ? fallback : JSON.parse(v)
    } catch {
      return fallback
    }
  },
  set(key, value) {
    try {
      localStorage.setItem("cs:" + key, JSON.stringify(value))
    } catch {}
  },
}

/** Output extension for an upscale: chosen format or the source's own. */
export function outputExt(inputPath, format) {
  if (format && format !== "same") return format
  const e = extOf(inputPath)
  return WRITABLE.has(e) ? e : "png"
}

/** Build the upscale output file name from the template (sanitised). */
export function renderTemplate(inputPath, spec, ext, template = settings.filename_template) {
  const tpl = template || DEFAULT_TEMPLATE
  const label = sizeLabel(spec)
  let name = tpl
    .replace(/\{name\}/g, stemOf(inputPath))
    .replace(/\{size\}/g, label)
    .replace(/\{scale\}/g, label.replace(/x$/, ""))
    .replace(/\{ext\}/g, ext)
  name = name.replace(/[\\/:*?"<>|]/g, "_").replace(/\.\.+/g, ".")
  if (!name || name === "." || !name.toLowerCase().endsWith("." + ext)) {
    name = `${stemOf(inputPath)}_upscaled_${label}.${ext}`
  }
  return name
}

export function outputPathFor(inputPath, spec, ext, folder = settings.output_folder) {
  const dir = folder || dirName(inputPath)
  return joinPath(dir, renderTemplate(inputPath, spec, ext))
}

export const isTempPath = (p) => /[/\\]cookiesincraft[/\\]/i.test(p || "")
export { baseName }
