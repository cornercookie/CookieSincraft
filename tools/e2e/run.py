#!/usr/bin/env python3
"""End-to-end run of the real app with real mouse input.

Drives the release build (cargo feature e2e, so native dialogs answer from
files) through tauri-driver, clicks and drags like a person, then checks
every output file with `file` and by reading pixels.

Usage (inside the e2e image, under Xvfb, with tauri-driver on :4444 and
CS_E2E_PICKS=/tmp/e2e/picks in the environment):
  python3 tools/e2e/run.py <app binary> <out dir> [scenario ...] [--sizes 960x600,...]
Writes <out dir>/results.json and screenshots; exit code 1 on any failure.
"""
import json
import os
import shutil
import sys
import time
import traceback

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
args = sys.argv[1:]
APP, OUT_DIR = args[0], args[1]
rest = args[2:]
SIZES = ["1280x720"]
if "--sizes" in rest:
    i = rest.index("--sizes")
    SIZES = rest[i + 1].split(",")
    rest = rest[:i] + rest[i + 2:]
ONLY = set(rest)
os.environ["CS_E2E_OUT"] = OUT_DIR

import common  # noqa: E402
import fixtures  # noqa: E402
import scenarios  # noqa: E402
from common import record, shot  # noqa: E402
from wd import Session  # noqa: E402

HITS = r"""
const bad=[];
const id=(n)=>n? n.tagName.toLowerCase()+(n.id?'#'+n.id:'')+(typeof n.className==='string'&&n.className?'.'+n.className.trim().split(/\s+/).join('.'):''):'null';
for (const e of document.querySelectorAll(arguments[0])) {
  if (e.closest('.page') && !e.closest('.page.active')) continue;
  if (e.closest('details:not([open])') && e.tagName!=='SUMMARY') continue;
  if (e.closest('.hidden') || getComputedStyle(e).visibility==='hidden' || e.disabled) continue;
  let r=e.getBoundingClientRect();
  if (!r.width||!r.height) continue;
  // Bring it to the middle of the window the way a person scrolls to it, then
  // ask the browser what is under its centre.
  e.scrollIntoView({block:'center', inline:'nearest'});
  r=e.getBoundingClientRect();
  const x=r.left+r.width/2, y=r.top+r.height/2;
  const t=document.elementFromPoint(x,y);
  const lab=e.closest('label');
  if (!t || !(t===e || e.contains(t) || (lab && lab.contains(t)))) bad.push(id(e)+'「'+(e.textContent||e.value||'').trim().slice(0,12)+'」被 '+id(t)+' 擋住');
}
return bad"""
CONTROLS = "button, input, select, summary, .fmt, .algo, .chip, .radio-card, .nav-item, #upPreview, #upCompareFrame, .file-row .cbox"


def scroll_sweep(s, page, label):
    """Every visible control, scrolled to like a person would, must receive the click."""
    found = s.js(HITS, CONTROLS)
    s.js(f"document.getElementById('page-{page}').scrollTop=0")
    record("版面", f"{label}：每個控制項都點得到", "逐一捲到每個控制項，檢查游標位置上的元素", not found, "；".join(sorted(set(found))) or "沒有被擋住的")


def sc_layout(s):
    """Per window size: nothing covers a control, the compare can be clicked and dragged, PNG can be picked."""
    d = common.fresh_dir("layout", ["photo.jpg"])
    scenarios.go(s, "upscale")
    scenarios.up_load(s, f"{d}/photo.jpg")
    scroll_sweep(s, "upscale", "圖片放大（已開圖）")
    scenarios.set_algo(s, "#page-upscale", "cpu:Lanczos3")
    scenarios.set_size(s, "#page-upscale", "scale", 2)
    scenarios.up_run(s)
    scroll_sweep(s, "upscale", "圖片放大（放大後）")
    before = s.js("return document.getElementById('upCompareInfo').textContent")
    s.click("#upPreview", at=(0.85, 0.8))
    time.sleep(0.3)
    s.wait_for("!document.getElementById('upCompareFrame').classList.contains('loading')", 10, 0.1)
    after = s.js("return document.getElementById('upCompareInfo').textContent")
    record("版面", "點預覽圖換比較位置", "真的點", after != before, f"{before} → {after}")
    s.drag("#upCompareFrame", (0.5, 0.5), (0.2, 0.5))
    time.sleep(0.3)
    v = s.js("return parseFloat(document.getElementById('upHandle').style.left.replace('calc(',''))")
    record("版面", "拖動比較分隔線", "真的按住拖", abs(v - 20) < 4, f"{v:.1f}%")
    shot(s, "layout-compare")
    for page, label in [("batch-upscale", "批次放大"), ("convert", "格式轉換"), ("batch-convert", "批次轉檔"), ("settings", "設定")]:
        scenarios.go(s, page)
        if page in ("batch-upscale", "batch-convert"):
            root = "#bu" if page == "batch-upscale" else "#bc"
            common.batch_load(s, root, common.fresh_dir(f"layout-{page}", list(fixtures.EXPECT)))
        if page == "convert":
            scenarios.cv_load(s, f"{d}/photo.jpg")
        scroll_sweep(s, page, label)
        if page == "batch-convert":
            s.click("#bc .format-grid .fmt:nth-child(2)")
            time.sleep(0.3)
            record("版面", "批次轉檔點選 PNG", "真的點格式卡", s.js("return document.querySelector('#bc .fmt.on b').textContent") == "PNG", s.js("return document.querySelector('#bc .controls-foot .btn-hero .label span').textContent"))
        shot(s, f"layout-{page}")


ALL = {"layout": sc_layout, **scenarios.SCENARIOS}


def main():
    shutil.rmtree("/tmp/e2e", ignore_errors=True)
    os.makedirs(common.PICKS, exist_ok=True)
    os.makedirs(OUT_DIR, exist_ok=True)
    fixtures.EXPECT = fixtures.make(common.FX)
    s = Session(APP)
    try:
        for size in SIZES:
            w, h = map(int, size.split("x"))
            common.SIZE[0] = size
            s.set_window(w, h)
            time.sleep(1)
            print(f"== {size} (viewport {s.js('return [innerWidth, innerHeight]')})", flush=True)
            for name, fn in ALL.items():
                if ONLY and name not in ONLY:
                    continue
                if name != "layout" and size != SIZES[0]:
                    continue  # function scenarios once; layout at every size
                n0 = len(common.results)
                try:
                    fn(s)
                except Exception as e:  # noqa: BLE001
                    record(name, "情境執行", "", False, f"例外：{e} {traceback.format_exc()[-400:]}")
                    try:
                        shot(s, f"error-{name}")
                    except Exception:  # noqa: BLE001
                        pass
                for r in common.results[n0:]:
                    r["size"] = size
                json.dump(common.results, open(f"{OUT_DIR}/results.json", "w"), ensure_ascii=False, indent=1)
    finally:
        s.quit()
    json.dump(common.results, open(f"{OUT_DIR}/results.json", "w"), ensure_ascii=False, indent=1)
    bad = [r for r in common.results if not r["ok"]]
    print(f"{len(common.results) - len(bad)} passed, {len(bad)} failed")
    sys.exit(1 if bad else 0)


main()
