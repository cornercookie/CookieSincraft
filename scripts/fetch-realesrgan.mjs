#!/usr/bin/env node
// Downloads the official Real-ESRGAN ncnn-vulkan release (xinntao/Real-ESRGAN v0.2.5.0,
// build 20220424), checks its SHA-256, and extracts only what CookieSincraft bundles into
// src-tauri/binaries/ (git-ignored):
//   realesrgan-ncnn-vulkan-<target-triple>[.exe]   Tauri externalBin (sidecar)
//   vcomp140.dll                                   Windows only (OpenMP runtime, next to the exe)
//   realesrgan-models/realesr-animevideov3-x{2,3,4}.{param,bin}   anime model
//   realesrgan-models/realesrgan-x4plus.{param,bin}               photo model
// Must run once before `cargo build` / `cargo test` / `tauri build`, because tauri-build
// copies the sidecar and resources at compile time and fails when they are missing.
//
// Usage: node scripts/fetch-realesrgan.mjs [--platform windows|ubuntu] [--force]
// Default platform follows the build host (win32 -> windows, linux -> ubuntu).
// Licenses: Real-ESRGAN (code + weights) BSD-3-Clause; Real-ESRGAN-ncnn-vulkan MIT;
// ncnn BSD-3-Clause. See src-tauri/binaries/THIRD_PARTY_NOTICES.txt after fetching.
import { execFileSync } from "node:child_process"
import { createHash } from "node:crypto"
import { existsSync, mkdirSync, readFileSync, writeFileSync, chmodSync, rmSync } from "node:fs"
import { dirname, join } from "node:path"
import { fileURLToPath } from "node:url"
import { inflateRawSync } from "node:zlib"

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..")
const OUT = join(ROOT, "src-tauri", "binaries")
const BASE = "https://github.com/xinntao/Real-ESRGAN/releases/download/v0.2.5.0/"
const RELEASES = {
  windows: {
    file: "realesrgan-ncnn-vulkan-20220424-windows.zip",
    sha256: "abc02804e17982a3be33675e4d471e91ea374e65b70167abc09e31acb412802d",
    exe: "realesrgan-ncnn-vulkan.exe",
    triple: "x86_64-pc-windows-msvc",
    extra: ["vcomp140.dll"],
  },
  ubuntu: {
    file: "realesrgan-ncnn-vulkan-20220424-ubuntu.zip",
    sha256: "e5aa6eb131234b87c0c51f82b89390f5e3e642b7b70f2b9bbe95b6a285a40c96",
    exe: "realesrgan-ncnn-vulkan",
    triple: "x86_64-unknown-linux-gnu",
    extra: [],
  },
}
const MODELS = [
  "realesr-animevideov3-x2", "realesr-animevideov3-x3", "realesr-animevideov3-x4", "realesrgan-x4plus",
].flatMap((m) => [`models/${m}.param`, `models/${m}.bin`])

const args = process.argv.slice(2)
const pIdx = args.indexOf("--platform")
const platform = pIdx >= 0 ? args[pIdx + 1] : process.platform === "win32" ? "windows" : "ubuntu"
const force = args.includes("--force")
const rel = RELEASES[platform]
if (!rel) {
  console.error(`unknown platform '${platform}' (use windows or ubuntu)`)
  process.exit(2)
}
const exeName = `realesrgan-ncnn-vulkan-${rel.triple}${platform === "windows" ? ".exe" : ""}`
const wanted = [join(OUT, exeName), ...rel.extra.map((f) => join(OUT, f)),
  ...MODELS.map((m) => join(OUT, "realesrgan-models", m.slice("models/".length)))]
if (!force && wanted.every((p) => existsSync(p))) {
  console.log(`[fetch-realesrgan] already present in ${OUT} (use --force to refetch)`)
  process.exit(0)
}

const cache = join(ROOT, "target", "realesrgan-cache")
mkdirSync(cache, { recursive: true })
const zipPath = join(cache, rel.file)
let zip = existsSync(zipPath) ? readFileSync(zipPath) : null
const sha = (b) => createHash("sha256").update(b).digest("hex")
if (!zip || sha(zip) !== rel.sha256) {
  console.log(`[fetch-realesrgan] downloading ${rel.file} ...`)
  try {
    const res = await fetch(BASE + rel.file)
    if (!res.ok) throw new Error(`HTTP ${res.status}`)
    zip = Buffer.from(await res.arrayBuffer())
    writeFileSync(zipPath, zip)
  } catch (err) {
    // Node's fetch ignores HTTPS_PROXY; curl (built into Windows 10+) honours it.
    console.log(`[fetch-realesrgan] fetch failed (${err.message}), retrying with curl`)
    execFileSync("curl", ["-fsSL", "--retry", "3", "-o", zipPath, BASE + rel.file], { stdio: "inherit" })
    zip = readFileSync(zipPath)
  }
}
const got = sha(zip)
if (got !== rel.sha256) {
  rmSync(zipPath, { force: true })
  throw new Error(`SHA-256 mismatch for ${rel.file}: got ${got}, expected ${rel.sha256}`)
}

// Minimal ZIP reader (central directory; stored or deflate entries).
function entries(buf) {
  let eocd = buf.length - 22
  while (eocd >= 0 && buf.readUInt32LE(eocd) !== 0x06054b50) eocd--
  if (eocd < 0) throw new Error("not a zip file")
  const count = buf.readUInt16LE(eocd + 10)
  let p = buf.readUInt32LE(eocd + 16)
  const out = new Map()
  for (let i = 0; i < count; i++) {
    if (buf.readUInt32LE(p) !== 0x02014b50) throw new Error("bad central directory")
    const method = buf.readUInt16LE(p + 10)
    const csize = buf.readUInt32LE(p + 20)
    const nlen = buf.readUInt16LE(p + 28), xlen = buf.readUInt16LE(p + 30), clen = buf.readUInt16LE(p + 32)
    const local = buf.readUInt32LE(p + 42)
    const name = buf.toString("utf8", p + 46, p + 46 + nlen)
    out.set(name, { method, csize, local })
    p += 46 + nlen + xlen + clen
  }
  return out
}
function extract(buf, e) {
  const nlen = buf.readUInt16LE(e.local + 26), xlen = buf.readUInt16LE(e.local + 28)
  const start = e.local + 30 + nlen + xlen
  const raw = buf.subarray(start, start + e.csize)
  if (e.method === 0) return Buffer.from(raw)
  if (e.method === 8) return inflateRawSync(raw)
  throw new Error(`unsupported zip method ${e.method}`)
}
const all = entries(zip)
// Release zips put files at the top level; tolerate one leading folder.
const find = (rel) => [...all.keys()].find((k) => k === rel || k.endsWith("/" + rel))
mkdirSync(join(OUT, "realesrgan-models"), { recursive: true })
const copy = (from, to, mode) => {
  const key = find(from)
  if (!key) throw new Error(`${from} not found in ${rel.file}`)
  writeFileSync(to, extract(zip, all.get(key)))
  if (mode) chmodSync(to, mode)
}
copy(rel.exe, join(OUT, exeName), 0o755)
for (const f of rel.extra) copy(f, join(OUT, f))
for (const m of MODELS) copy(m, join(OUT, "realesrgan-models", m.slice("models/".length)))
writeFileSync(join(OUT, "THIRD_PARTY_NOTICES.txt"), [
  "Real-ESRGAN (https://github.com/xinntao/Real-ESRGAN) - BSD-3-Clause License.",
  "  Models realesr-animevideov3 and realesrgan-x4plus are official Real-ESRGAN releases.",
  "Real-ESRGAN-ncnn-vulkan (https://github.com/xinntao/Real-ESRGAN-ncnn-vulkan) - MIT License.",
  "ncnn (https://github.com/Tencent/ncnn) - BSD-3-Clause License.",
  "vcomp140.dll (Windows only) - Microsoft Visual C++ redistributable OpenMP runtime.",
  "Full license texts: see each project's LICENSE file at the URLs above.",
  "",
].join("\n"))
console.log(`[fetch-realesrgan] ${platform}: wrote ${exeName}, ${rel.extra.length} runtime file(s), ${MODELS.length} model files to ${OUT}`)
