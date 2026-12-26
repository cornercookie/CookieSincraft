"""Scenarios for tools/e2e/run.py: every page used the way a person would."""
import glob
import os
import time

from PIL import Image

import fixtures
from common import FX, batch_load, batch_wait_done, check_output, clean_text, fresh_dir, go, pick, record, shot

ALGO_INDEX = {"ai:anime": 1, "ai:photo": 2, "cpu:Lanczos3": 3, "gpu:Anime4K": 4, "gpu:FSR": 5, "gpu:NIS": 6}
MORE_INDEX = {"cpu:CatmullRom": 1, "cpu:Bilinear": 2, "cpu:Nearest": 3, "gpu:Bilinear": 4}
SEG = {"scale": 1, "width": 2, "height": 3, "long_edge": 4}
FMT_INDEX = {"jpg": 1, "png": 2, "webp": 3, "gif": 4, "tiff": 5, "bmp": 6, "ico": 7, "ppm": 8}


# ---------------------------------------------------------------- helpers
def set_algo(s, root, algo):
    if algo in ALGO_INDEX:
        s.click(f"{root} .algo-grid .algo:nth-child({ALGO_INDEX[algo]})")
    else:
        if not s.js(f"return document.querySelector('{root} details.more').open"):
            s.click(f"{root} details.more summary")
            time.sleep(0.3)
        s.click(f"{root} details.more .chip:nth-child({MORE_INDEX[algo]})")
    time.sleep(0.25)


def set_size(s, root, mode, value):
    s.click(f"{root} .seg button:nth-child({SEG[mode]})")
    time.sleep(0.2)
    if mode == "scale":
        presets = {1.5: 1, 2: 2, 3: 3, 4: 4}
        if value in presets:
            s.click(f"{root} .seg + .chips .chip:nth-child({presets[value]})")
        else:
            s.type_into(f"{root} .num-row input[step='0.1']", str(value))
    else:
        s.type_into(f"{root} .num-row input[step='1']", str(value))
    time.sleep(0.25)


def expected_size(w, h, mode, value):
    if mode == "scale":
        return round(w * value), round(h * value)
    if mode == "width":
        return value, max(1, round(h * value / w))
    if mode == "height":
        return max(1, round(w * value / h)), value
    k = value / max(w, h)
    return max(1, round(w * k)), max(1, round(h * k))


def up_load(s, path):
    pick("image", path)
    if s.js("return !document.getElementById('upDrop').classList.contains('hidden')"):
        s.click("#upDrop")
    else:
        s.click("#upChange")
    return s.wait_for(f"document.getElementById('upName').textContent === {repr(os.path.basename(path))} && document.getElementById('upPreview').naturalWidth > 0", 15)


def up_run(s, timeout=240):
    s.click("#upStart")
    t0 = time.time()
    done = s.wait_for(
        "(()=>{const r=document.getElementById('upResult'); return !r.classList.contains('hidden') && /放大完成|放大失敗/.test(r.textContent) && !document.getElementById('upStart').classList.contains('busy') ? r.textContent : null})()",
        timeout,
    )
    path = s.js("return document.querySelector('#upResult .path')?.textContent || ''")
    clean_text(s, "圖片放大", "放大結果")
    return done or "", path, time.time() - t0


# ---------------------------------------------------------------- 圖片放大
def sc_upscale(s):
    area = "圖片放大"
    go(s, "upscale")
    d = fresh_dir("up", list(fixtures.EXPECT))
    # every input format, standard algorithm, 2x, same format
    for name, (fmt, (w, h), alpha) in fixtures.EXPECT.items():
        ok = up_load(s, f"{d}/{name}")
        record(area, f"開啟 {name}", "點選開啟圖片", ok, s.js("return [document.getElementById('upDims').textContent, document.getElementById('upSize').textContent]"))
        if name == "photo.jpg":
            shot(s, "up-loaded")
        set_algo(s, "#page-upscale", "cpu:Lanczos3")
        set_size(s, "#page-upscale", "scale", 2)
        s.select("#upFormat", "same")
        text, out, sec = up_run(s)
        want_fmt = {"JPEG": "jpg", "PNG": "png", "WEBP": "webp", "GIF": "gif"}[fmt]
        record(area, f"{name} 放大 2 倍", "按開始放大", "放大完成" in text, f"{sec:.1f} 秒，{text[:60]}")
        if "放大完成" in text:
            check_output(area, f"{name} 2 倍輸出（與原檔相同格式）", out, want_fmt, (w * 2, h * 2), alpha)

    # compare: click and drag with the real pointer
    up_load(s, f"{d}/photo.jpg")
    text, out, _ = up_run(s)
    before = s.js("return document.getElementById('upCompareInfo').textContent")
    s.click("#upPreview", at=(0.12, 0.15))
    time.sleep(1.2)
    after = s.js("return document.getElementById('upCompareInfo').textContent")
    record(area, "比較區：點圖換位置", "真的點預覽圖左上角", after != before and "位置 0, 0" in after or ("位置" in after and after != before), f"{before} → {after}")
    s.click("#upPreview", at=(0.9, 0.85))
    t0 = time.time()
    s.wait_for("!document.getElementById('upCompareFrame').classList.contains('loading')", 10, 0.05)
    after2 = s.js("return document.getElementById('upCompareInfo').textContent")
    record(area, "比較區：再點右下角（第二次點應很快）", "真的點預覽圖右下角", after2 != after, f"{after2}，約 {time.time() - t0:.2f} 秒更新")
    focus = s.js("const b=document.getElementById('upFocus'); return !b.classList.contains('hidden') && parseFloat(b.style.left) > 100")
    record(area, "比較區：預覽上的方框跟著移動", "看方框位置", focus, s.js("return document.getElementById('upFocus').style.cssText"))
    for frm, to in [((0.5, 0.5), (0.15, 0.5)), ((0.15, 0.5), (0.85, 0.5))]:
        s.drag("#upCompareFrame", frm, to)
        time.sleep(0.4)
        v = s.js("return parseFloat(document.getElementById('upHandle').style.left.replace('calc(',''))")
        record(area, f"比較區：拖動分隔線到 {int(to[0] * 100)}%", "真的按住滑鼠拖", abs(v - to[0] * 100) < 4, f"分隔線在 {v:.1f}%")
    s.click("#upCompareFrame", at=(0.3, 0.5))
    time.sleep(0.3)
    v = s.js("return parseFloat(document.getElementById('upHandle').style.left.replace('calc(',''))")
    record(area, "比較區：單點一下移動分隔線", "真的點一下", abs(v - 30) < 4, f"{v:.1f}%")
    shot(s, "up-compare")
    s.click("#upResult .btn-ghost")
    time.sleep(1.0)
    record(area, "「比較中心細節」按鈕", "真的點按鈕", "位置" in s.js("return document.getElementById('upCompareInfo').textContent"), s.js("return document.getElementById('upCompareInfo').textContent"))

    # 另存新檔
    save = f"{d}/exported.webp"
    pick("save", save)
    s.click("#upResult .row .btn:not(.btn-ghost)")
    s.wait_for(f"true", 1)
    time.sleep(2)
    check_output(area, "另存新檔成 WebP", save, "webp", (1600, 1200), False)

    # algorithms
    up_load(s, f"{d}/alpha.png")
    for algo in ["cpu:Lanczos3", "cpu:CatmullRom", "cpu:Bilinear", "cpu:Nearest", "gpu:Anime4K", "gpu:FSR", "gpu:NIS", "gpu:Bilinear", "ai:anime", "ai:photo"]:
        set_algo(s, "#page-upscale", algo)
        set_size(s, "#page-upscale", "scale", 2)
        s.select("#upFormat", "png")
        text, out, sec = up_run(s, timeout=900)
        note = s.js("return [...document.querySelectorAll('#upResult .pill.warn')].map(e=>e.textContent).join('；')")
        used = s.js("return document.querySelector('#upResult .stat:last-child span')?.textContent")
        picked = s.js("return (document.querySelector('#page-upscale .algo.on .algo-name') || document.querySelector('#page-upscale details.more .chip.on'))?.textContent")
        record(area, f"演算法 {algo}", "選演算法卡後放大", "放大完成" in text, f"畫面選中「{picked}」，結果寫「{used}」，{sec:.1f} 秒{('，' + note) if note else ''}")
        if "放大完成" in text:
            check_output(area, f"{algo} 輸出 PNG 保留透明", out, "png", (600, 400), True)

    # size modes and output formats on the upright photo (EXIF orientation)
    up_load(s, f"{d}/portrait.jpg")
    set_algo(s, "#page-upscale", "cpu:Lanczos3")
    for mode, value, fmt in [("scale", 1.5, "jpg"), ("scale", 3, "webp"), ("scale", 2.5, "png"), ("width", 1000, "png"), ("height", 900, "jpg"), ("long_edge", 1200, "webp")]:
        set_size(s, "#page-upscale", mode, value)
        s.select("#upFormat", fmt)
        preview = s.js("return document.querySelector('#page-upscale .dim-flow .out')?.textContent")
        text, out, sec = up_run(s)
        want = expected_size(400, 600, mode, value)
        record(area, f"尺寸 {mode}={value}、輸出 {fmt.upper()}", "選尺寸方式＋輸入數字＋選格式", "放大完成" in text, f"畫面預告 {preview}")
        if "放大完成" in text:
            check_output(area, f"直拍照片 {mode}={value} → {fmt.upper()}，比例不變", out, fmt, want, False)
            mode_ = Image.open(out).mode
            record(area, f"直拍照片 {mode}={value} → {fmt.upper()} 不多加透明層", "讀檔案色彩模式", mode_ in ("RGB", "L"), mode_)
            im = Image.open(out).convert("RGB")
            top = im.getpixel((im.width // 2, 3))
            record(area, f"直拍照片 {mode}={value} 方向正確", "讀像素：藍色條應在上方", top[2] > 180 and top[0] < 80, f"上方中間像素 {top}")

    # cancel while running (AI photo on a larger image is slow here)
    up_load(s, f"{d}/photo.jpg")
    set_algo(s, "#page-upscale", "ai:photo")
    set_size(s, "#page-upscale", "scale", 4)
    s.click("#upStart")
    time.sleep(2.5)
    s.click("#upCancel")
    t = s.wait_for("(()=>{const b=document.getElementById('upStart'); return !b.classList.contains('busy') ? document.getElementById('upStartText').textContent : null})()", 60)
    leftovers = [p for p in glob.glob(f"{d}/photo_upscaled_4x*") if os.path.getsize(p) > 0]
    record(area, "處理中按取消", "放大中按「取消」", t is not None, f"按鈕回到「{t}」，留下的輸出檔 {len(leftovers)} 個")
    shot(s, "up-cancel")
    set_algo(s, "#page-upscale", "cpu:Lanczos3")
    set_size(s, "#page-upscale", "scale", 2)

    # double click start: only one job
    before = set(os.listdir(d))
    s.click("#upStart")
    s.click("#upStart")
    s.wait_for("!document.getElementById('upStart').classList.contains('busy')", 60)
    time.sleep(1)
    new = sorted(set(os.listdir(d)) - before)
    record(area, "連點兩下開始放大", "快速點兩下", len(new) <= 1, f"新增檔案：{new}")


# ---------------------------------------------------------------- 格式轉換
def cv_load(s, path):
    pick("image", path)
    if s.js("return !document.getElementById('cvDrop').classList.contains('hidden')"):
        s.click("#cvDrop")
    else:
        s.click("#cvChange")
    return s.wait_for(f"document.getElementById('cvName').textContent === {repr(os.path.basename(path))}", 15)


def sc_convert(s):
    area = "格式轉換"
    go(s, "convert")
    d = fresh_dir("cv", list(fixtures.EXPECT))
    outdir = f"{d}/out"
    os.makedirs(outdir)
    for name, (fmt0, (w, h), alpha) in fixtures.EXPECT.items():
        ok = cv_load(s, f"{d}/{name}")
        record(area, f"開啟 {name}", "點選開啟圖片", ok, s.js("return [document.getElementById('cvFmt').textContent, document.getElementById('cvDims').textContent]"))
        for fmt in ["png", "jpg", "webp", "gif", "tiff", "bmp", "ico", "ppm"]:
            s.click(f"#cvFormats .fmt:nth-child({FMT_INDEX[fmt]})")
            time.sleep(0.2)
            if fmt == "ppm":
                continue
            out = f"{outdir}/{name.replace('.', '_')}.{fmt}"
            pick("save", out)
            s.click("#cvStart")
            s.wait_for("!document.getElementById('cvStart').classList.contains('busy') && !document.getElementById('cvResult').classList.contains('hidden')", 30)
            time.sleep(0.4)
            res = s.js("return document.getElementById('cvResult').textContent")
            clean_text(s, area, f"{name} → {fmt} 結果")
            if fmt == "ico":
                k = min(1, 256 / max(w, h))
                want = (max(1, round(w * k)), max(1, round(h * k)))
                ok_res = "已轉成" in res
                record(area, f"{name} → ICO", "點格式卡＋轉換並另存", ok_res, res[:50])
                if ok_res:
                    info = Image.open(out)
                    record(area, f"{name} → ICO 尺寸不超過 256", "讀檔", max(info.size) <= 256 and info.format == "ICO", f"{info.format} {info.size}，預期約 {want}")
                continue
            ok_res = "已轉成" in res
            record(area, f"{name} → {fmt.upper()}", "點格式卡＋轉換並另存", ok_res, res[:50])
            if ok_res:
                check_output(area, f"{name} → {fmt.upper()} 檔案內容", out, fmt, (w, h), alpha and fmt in ("png", "webp"))
        if name == "alpha.png":
            shot(s, "cv-done")
    # quality slider affects size
    cv_load(s, f"{d}/photo.jpg")
    s.click(f"#cvFormats .fmt:nth-child({FMT_INDEX['jpg']})")
    sizes = []
    for frac in (0.02, 0.98):
        s.click("#cvQuality", at=(frac, 0.5))
        q = s.js("return document.getElementById('cvQuality').value")
        out = f"{outdir}/q{q}.jpg"
        pick("save", out)
        s.click("#cvStart")
        s.wait_for("!document.getElementById('cvStart').classList.contains('busy')", 30)
        time.sleep(0.6)
        sizes.append((q, os.path.getsize(out) if os.path.exists(out) else 0))
    record(area, "JPG 品質滑桿", "真的點滑桿兩端再轉換", sizes[0][1] and sizes[1][1] > sizes[0][1], f"品質/大小：{sizes}")
    # cancel the save dialog: nothing happens
    pick("save")
    s.click("#cvStart")
    time.sleep(1)
    record(area, "另存視窗按取消", "取消存檔", not s.js("return document.getElementById('cvStart').classList.contains('busy')"), "按鈕恢復可按")


# ---------------------------------------------------------------- 批次放大
def sc_batch_upscale(s):
    area = "批次放大"
    go(s, "batch-upscale")
    root = "#bu"
    d = fresh_dir("bu", list(fixtures.EXPECT))
    os.makedirs(f"{d}/sub")
    Image.open(f"{FX}/photo.jpg").resize((200, 150)).save(f"{d}/sub/small.jpg", quality=90)
    out = "/tmp/e2e/bu-out"
    os.makedirs(out)
    batch_load(s, root, d, recursive=True)
    rows = s.js(f"return document.querySelectorAll('{root} .file-row').length")
    record(area, "選資料夾＋包含子資料夾", "點選擇資料夾、切開關", rows == 6, f"清單 {rows} 列")
    # exclude one file with its checkbox, search, select none/all/invert
    s.click(f"{root} .file-row:nth-child(1) .cbox")
    n1 = s.js(f"return document.querySelector('{root} .summary b').textContent")
    s.click(f"{root} button::text(反選)")
    n2 = s.js(f"return document.querySelector('{root} .summary b').textContent")
    s.click(f"{root} button::text(反選)")
    s.type_into(f"{root} input[type=search]", "photo")
    time.sleep(0.4)
    shown = s.js(f"return document.querySelectorAll('{root} .file-row').length")
    s.type_into(f"{root} input[type=search]", "")
    time.sleep(0.4)
    record(area, "勾選／反選／搜尋", "點勾選框、反選、輸入搜尋", n1 == "5" and n2 == "1" and shown == 1, f"排除一張後 {n1}，反選後 {n2}，搜尋 photo 剩 {shown} 列")
    excluded = s.js(f"return document.querySelector('{root} .file-row:nth-child(1) .fname').textContent")
    # output folder + keep tree, Anime4K, 1.5x, WebP
    pick("output_folder", out)
    s.click(f"{root} .radio-cards .radio-card:nth-child(2)")
    time.sleep(0.5)
    set_algo(s, root, "gpu:Anime4K")
    set_size(s, root, "scale", 1.5)
    s.select(f"{root} select:not(.select-conflict)", "webp") if False else s.select(f"{root} .controls-scroll select", "webp")
    s.click(f"{root} .controls-foot .btn-hero")
    title = batch_wait_done(s, root, 300)
    shot(s, "bu-done")
    record(area, "批次放大跑完", "按開始批次放大", title and "完成" in title, s.js(f"return document.querySelector('{root} .prog-meta span').textContent"))
    produced = sorted(glob.glob(f"{out}/**/*", recursive=True))
    record(area, "被排除的檔案沒有處理", "檢查輸出資料夾", not any(excluded.rsplit(".", 1)[0] + "_" in os.path.basename(p) for p in produced), f"排除 {excluded}；輸出 {[os.path.relpath(p, out) for p in produced]}")
    record(area, "保留子資料夾結構", "檢查輸出資料夾", any(p.startswith(f"{out}/sub/") for p in produced), "sub/ 底下有檔案" if any(p.startswith(f"{out}/sub/") for p in produced) else "沒有 sub/")
    for name, (fmt0, (w, h), alpha) in list(fixtures.EXPECT.items()) + [("sub/small.jpg", ("JPEG", (200, 150), False))]:
        if os.path.basename(name) == excluded:
            continue
        stem = name.rsplit(".", 1)[0]
        cand = glob.glob(f"{out}/{stem}_upscaled_1.5x*.webp")
        check_output(area, f"{name} → 1.5 倍 WebP", cand[0] if cand else f"{out}/{stem}_upscaled_1.5x.webp", "webp", (round(w * 1.5), round(h * 1.5)), alpha)
    # conflict: run again with skip, then overwrite
    for policy, word in [("skip", "略過"), ("overwrite", "覆寫")]:
        s.select(f"{root} .controls-scroll .field:last-child select", policy)
        before = {p: os.path.getmtime(p) for p in glob.glob(f"{out}/**/*.webp", recursive=True)}
        s.click(f"{root} .controls-foot .btn-hero")
        title = batch_wait_done(s, root, 300)
        sub = s.js(f"return document.querySelector('{root} .prog-meta span').textContent")
        after = {p: os.path.getmtime(p) for p in glob.glob(f"{out}/**/*.webp", recursive=True)}
        changed = sum(1 for p in before if after.get(p) != before[p])
        extra = len(after) - len(before)
        ok = (changed == 0 and extra == 0 and "略過" in sub) if policy == "skip" else (changed == len(before) and extra == 0)
        record(area, f"檔名重複時：{word}", "選下拉選單再跑一次", ok, f"{sub}；改動 {changed} 個、新增 {extra} 個")
    # cancel mid-run and switch pages while running
    s.select(f"{root} .controls-scroll .field:last-child select", "rename")
    set_algo(s, root, "ai:photo")
    set_size(s, root, "scale", 4)
    s.click(f"{root} .controls-foot .btn-hero")
    time.sleep(2)
    go(s, "settings")
    time.sleep(1)
    go(s, "batch-upscale")
    running = s.js(f"return !!document.querySelector('{root} .btn-hero.busy')")
    s.click(f"{root} .progress-panel .btn-danger")
    title = batch_wait_done(s, root, 120)
    record(area, "處理中換頁再回來、按取消", "跑 AI 時切到設定頁再回來，按取消", running and title and "取消" in title, f"回來時仍在處理={running}；結束狀態「{title}」")
    time.sleep(2)
    shot(s, "bu-cancel")
    set_algo(s, root, "cpu:Lanczos3")
    set_size(s, root, "scale", 2)


# ---------------------------------------------------------------- 批次轉檔
def sc_batch_convert(s):
    area = "批次轉檔"
    go(s, "batch-convert")
    root = "#bc"
    names = list(fixtures.EXPECT)
    for fmt in ["png", "jpg", "webp", "bmp", "tiff", "gif"]:
        d = fresh_dir(f"bc-{fmt}", names)
        batch_load(s, root, d)
        s.click(f"{root} .format-grid .fmt:nth-child({FMT_INDEX[fmt]})")
        time.sleep(0.3)
        chosen = s.js(f"return document.querySelector('{root} .fmt.on b').textContent")
        label = s.js(f"return document.querySelector('{root} .controls-foot .btn-hero .label span').textContent")
        record(area, f"點選目標格式 {fmt.upper()}", "真的用滑鼠點格式卡", chosen.lower().startswith(fmt[:3]) or (fmt == "jpg" and chosen == "JPG"), f"選中 {chosen}；按鈕寫「{label}」")
        s.click(f"{root} .controls-foot .btn-hero")
        title = batch_wait_done(s, root)
        if fmt == "png":
            shot(s, "bc-png")
        record(area, f"轉成 {fmt.upper()} 跑完", "按開始批次轉檔", title and "完成" in title, s.js(f"return document.querySelector('{root} .prog-meta span').textContent"))
        for n in names:
            stem = n.rsplit(".", 1)[0]
            out = f"{d}/{stem}.{fmt}"
            if n.endswith("." + fmt):
                out = f"{d}/{stem} (1).{fmt}"
            _, size, alpha = fixtures.EXPECT[n]
            check_output(area, f"{n} → {fmt.upper()}", out, fmt, size, alpha)
    # exclude files, re-pick another folder, then convert
    d1 = fresh_dir("bc-a", ["photo.jpg", "pic.webp"])
    d2 = fresh_dir("bc-b", ["alpha.png", "anim.gif", "portrait.jpg"])
    batch_load(s, root, d1)
    batch_load(s, root, d2)
    rows = s.js(f"return [...document.querySelectorAll('{root} .file-row .fname')].map(e=>e.textContent)")
    record(area, "重選資料夾", "選了 A 再選 B", sorted(rows) == ["alpha.png", "anim.gif", "portrait.jpg"], f"清單 {rows}")
    s.click(f"{root} .file-row:nth-child(2) .cbox")
    excluded = s.js(f"return document.querySelector('{root} .file-row:nth-child(2) .fname').textContent")
    s.click(f"{root} .format-grid .fmt:nth-child({FMT_INDEX['png']})")
    s.click(f"{root} .controls-foot .btn-hero")
    batch_wait_done(s, root)
    made = sorted(os.listdir(d2))
    record(area, "排除檔案後再轉", "取消勾選一張再轉 PNG", not any(f.startswith(excluded.rsplit('.', 1)[0] + ".png") for f in made) and len([f for f in made if f.endswith('.png')]) >= 2, f"排除 {excluded}；資料夾內 {made}")
    record(area, "A 資料夾沒有被處理", "檢查 A 資料夾", sorted(os.listdir(d1)) == ["photo.jpg", "pic.webp"], str(sorted(os.listdir(d1))))
    # cancel quickly on a larger batch
    big = fresh_dir("bc-big", [])
    for i in range(40):
        fixtures.photo(1600, 1200).save(f"{big}/p{i:02}.png") if i < 2 else Image.open(f"{big}/p00.png").save(f"{big}/p{i:02}.png")
    batch_load(s, root, big)
    s.click(f"{root} .format-grid .fmt:nth-child({FMT_INDEX['webp']})")
    s.click(f"{root} .controls-foot .btn-hero")
    time.sleep(1.5)
    s.click(f"{root} .progress-panel .btn-danger")
    title = batch_wait_done(s, root, 60)
    n_out = len(glob.glob(f"{big}/*.webp"))
    partial = [p for p in glob.glob(f"{big}/*") if os.path.basename(p).startswith(".") or p.endswith(".tmp")]
    record(area, "批次轉檔中按取消", "40 張轉到一半按取消", title and "取消" in title and n_out < 40 and not partial, f"「{title}」；已完成 {n_out} 張；殘留暫存檔 {partial}")


# ---------------------------------------------------------------- 設定
def sc_settings(s):
    area = "設定"
    go(s, "settings")
    out = "/tmp/e2e/st-out"
    os.makedirs(out, exist_ok=True)
    pick("output_folder", out)
    s.click("#stOutMode .radio-card[data-mode=folder]")
    time.sleep(0.8)
    record(area, "放大結果存到指定資料夾", "點指定資料夾卡片", s.js("return document.getElementById('stFolderText').textContent") == out, s.js("return document.getElementById('stFolderText').textContent"))
    s.type_into("#stTemplate", "{name}-{size}-test.{ext}")
    s.click("#page-settings .page-head h1")  # blur → change
    time.sleep(0.5)
    record(area, "檔名樣板", "輸入樣板", "test" in s.js("return document.getElementById('stTplPreview').textContent"), s.js("return document.getElementById('stTplPreview').textContent"))
    go(s, "upscale")
    d = fresh_dir("st", ["photo.jpg"])
    up_load(s, f"{d}/photo.jpg")
    set_size(s, "#page-upscale", "scale", 2)
    s.select("#upFormat", "same")
    text, path, _ = up_run(s)
    record(area, "設定套用到放大", "放大一張看存到哪、檔名", path == f"{out}/photo-2x-test.jpg" and os.path.exists(path), path)
    go(s, "settings")
    s.click("#stOutMode .radio-card[data-mode=source]")
    s.type_into("#stTemplate", "{name}_upscaled_{size}.{ext}")
    s.click("#page-settings .page-head h1")
    time.sleep(0.5)
    rec = s.js("return [...document.querySelectorAll('#stRecent .recent-item')].map(e=>e.title)")
    record(area, "最近使用清單", "看清單", len(rec) > 0, f"{len(rec)} 筆，第一筆 {os.path.basename(rec[0]) if rec else '-'}")
    if rec:
        s.click("#stRecent .recent-item:nth-child(1)")
        time.sleep(1.5)
        page = s.js("return document.querySelector('.page.active').id")
        stale = s.js("return !document.getElementById('upFocus').classList.contains('hidden') || !document.getElementById('upCompare').classList.contains('hidden')")
        record(area, "點最近使用的檔案", "真的點第一筆", page in ("page-upscale", "page-convert") and not stale, f"跳到 {page}；舊的比較方框{'還在' if stale else '已清掉'}")
        time.sleep(2)
        shot(s, "recent-opened")
    shot(s, "settings")


SCENARIOS = {
    "upscale": sc_upscale,
    "convert": sc_convert,
    "batch_upscale": sc_batch_upscale,
    "batch_convert": sc_batch_convert,
    "settings": sc_settings,
}
