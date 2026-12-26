"""Shared helpers for the end-to-end run (see run.py)."""
import os
import shutil
import subprocess
import time

from PIL import Image

FX = "/tmp/e2e/fx"
PICKS = "/tmp/e2e/picks"
OUT = os.environ.get("CS_E2E_OUT", "/tmp/e2e/out")
results = []
SIZE = ["1280x720"]
def record(area, what, how, ok, detail=""):
    results.append({"area": area, "what": what, "how": how, "ok": bool(ok), "detail": str(detail)[:400]})
    print(("PASS" if ok else "FAIL"), f"[{area}] {what}: {detail}", flush=True)


def pick(kind, *paths):
    os.makedirs(PICKS, exist_ok=True)
    with open(f"{PICKS}/{kind}", "w") as f:
        f.write("\n".join(paths))


def file_type(path):
    return subprocess.run(["file", "-b", path], capture_output=True, text=True).stdout.strip()


def inspect(path):
    im = Image.open(path)
    im.load()
    return {"fmt": im.format, "size": im.size, "mode": im.mode, "file": file_type(path), "n_frames": getattr(im, "n_frames", 1)}


def alpha_at(path, xy):
    im = Image.open(path).convert("RGBA")
    return im.getpixel(xy)


def fresh_dir(name, files):
    d = f"/tmp/e2e/{name}"
    shutil.rmtree(d, ignore_errors=True)
    os.makedirs(d)
    for f in files:
        shutil.copy(f"{FX}/{f}", d)
    return d


def shot(s, name):
    s.shot(f"{OUT}/{SIZE[0]}-{name}.png")


EXPECT_FILE = {"png": "PNG image data", "jpg": "JPEG image data", "webp": "Web/P image", "gif": "GIF image data", "bmp": "PC bitmap", "tiff": "TIFF image data"}
PIL_FMT = {"png": "PNG", "jpg": "JPEG", "webp": "WEBP", "gif": "GIF", "bmp": "BMP", "tiff": "TIFF"}


def check_output(area, what, path, want_fmt, want_size, src_alpha):
    if not os.path.exists(path):
        record(area, what, "檔案存在", False, f"沒有輸出檔 {os.path.basename(path)}")
        return
    info = inspect(path)
    ok_type = EXPECT_FILE[want_fmt] in info["file"] and info["fmt"] == PIL_FMT[want_fmt]
    ok_size = want_size is None or tuple(info["size"]) == tuple(want_size)
    detail = f"{os.path.basename(path)}: file 判斷「{info['file'][:40]}」, {info['size'][0]}×{info['size'][1]}, {info['mode']}"
    ok_alpha = True
    if src_alpha and want_fmt in ("png", "webp"):
        w, h = info["size"]
        corner = alpha_at(path, (w - 2, h - 2))[3]
        semi = alpha_at(path, (max(1, w // 300 * 5), max(1, h // 200 * 5)))[3]
        ok_alpha = corner < 10 and 90 < semi < 170
        detail += f", 透明角 α={corner}, 半透明區 α={semi}"
    if src_alpha and want_fmt in ("jpg", "bmp"):
        w, h = info["size"]
        c = Image.open(path).convert("RGB").getpixel((w - 2, h - 2))
        ok_alpha = min(c) >= 240
        detail += f", 原本透明的角落變成 {c}（應為白色）"
    if src_alpha and want_fmt == "gif":
        w, h = info["size"]
        a = alpha_at(path, (w - 2, h - 2))[3]
        ok_alpha = a == 0
        detail += f", 透明角 α={a}"
    record(area, what, "file 指令＋讀像素", ok_type and ok_size and ok_alpha, detail)


# ------------------------------------------------------------------ scenarios
def go(s, page):
    s.click(f".nav-item[data-page={page}]")
    s.wait_for(f"document.getElementById('page-{page}').classList.contains('active')", 5)
    time.sleep(0.6)


def batch_wait_done(s, root, timeout=180):
    t = s.wait_for(
        f"(()=>{{const t=document.querySelector('{root} .progress-panel b'); return t && /完成|已取消|失敗/.test(t.textContent) && !document.querySelector('{root} .btn-hero.busy') ? t.textContent : null}})()",
        timeout,
    )
    clean_text(s, "批次", f"{root} 結束畫面")
    return t


def batch_load(s, root, folder, recursive=False):
    pick("input_folder", folder)
    s.click(f"{root} .folder-pick .btn")
    s.wait_for(f"document.querySelectorAll('{root} .file-row').length > 0 || document.querySelectorAll('{root} .chip').length>0", 10)
    time.sleep(0.4)
    on = s.js(f"return document.querySelector('{root} .list-tools .switch input').checked")
    if on != recursive:
        s.click(f"{root} .list-tools .switch")
        time.sleep(0.8)
    # turn on every source format chip with a real click
    n = s.js(f"return document.querySelectorAll('{root} .list-tools .chips .chip').length")
    for i in range(n):
        if not s.js(f"return document.querySelectorAll('{root} .list-tools .chips .chip')[{i}].classList.contains('on')"):
            s.click(f"{root} .list-tools .chips .chip:nth-child({i + 1})")
            time.sleep(0.3)




def clean_text(s, area, where):
    """No stray null / undefined / NaN / [object Object] on the visible page."""
    bad = s.js(
        "const t=document.querySelector('.page.active').innerText; const m=t.match(/null|undefined|NaN|\\[object/g); return m ? [...new Set(m)] : []"
    )
    if bad:
        record(area, f"{where}：畫面文字正常", "掃描整頁文字", False, f"出現 {bad}")
    return not bad
