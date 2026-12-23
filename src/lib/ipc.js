/* IPC wrapper. Inside Tauri it uses the real @tauri-apps/api; in a plain
 * browser (`npm run dev` without Tauri) it loads a small mock so the UI can
 * be previewed and screenshotted. The mock chunk is never loaded in Tauri. */
import { invoke as tauriInvoke, Channel as TauriChannel } from "@tauri-apps/api/core"

export const inTauri = typeof window !== "undefined" && !!window.__TAURI_INTERNALS__

let mock = null
async function getMock() {
  if (!mock) mock = await import("./mock.js")
  return mock
}

export async function invoke(cmd, args = {}) {
  if (inTauri) return tauriInvoke(cmd, args)
  return (await getMock()).invoke(cmd, args)
}

export function makeChannel(onMessage) {
  if (inTauri) {
    const ch = new TauriChannel()
    ch.onmessage = onMessage
    return ch
  }
  return { __mock: true, onmessage: onMessage }
}
