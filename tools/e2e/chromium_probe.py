"""Real-pointer check in Chromium (the engine of Windows WebView2), against the
mock-IPC build served on :8792 from src-tauri/gen/dist.

Chromium binary: npm i @sparticuz/chromium, then node -e "require('@sparticuz/chromium').default.executablePath().then(console.log)"
(writes /tmp/chromium). Needs pip install playwright (driver only).
Checks the compare click and drag and picking PNG on batch convert at four sizes.
"""
import asyncio, json, sys
from playwright.async_api import async_playwright
ARGS=["--disable-features=AudioServiceOutOfProcess","--in-process-gpu","--use-gl=angle","--use-angle=swiftshader","--enable-unsafe-swiftshader","--no-sandbox","--no-zygote","--disable-setuid-sandbox"]
async def run(p, W, H):
        print("==", W, H)
        b = await p.chromium.launch(executable_path="/tmp/chromium", args=ARGS, headless=True)
        pg = await b.new_page(viewport={"width":W,"height":H})
        pg.on("console", lambda m: print("console:", m.text) if m.type in ("error","warning") else None)
        pg.on("pageerror", lambda e: print("pageerror:", e))
        await pg.goto("http://127.0.0.1:8792/index.html"); await pg.wait_for_timeout(1200)
        await pg.click("#upDrop"); await pg.wait_for_timeout(2000)
        await pg.click("#upStart"); await pg.wait_for_timeout(2600)
        info = lambda: pg.eval_on_selector("#upCompareInfo","e=>e.textContent")
        print("info0", await info())
        await pg.locator("#upPreview").scroll_into_view_if_needed()
        bb = await pg.locator("#upPreview").bounding_box()
        await pg.mouse.click(bb["x"]+bb["width"]*0.15, bb["y"]+bb["height"]*0.2); await pg.wait_for_timeout(800)
        print("info after click", await info())
        await pg.locator("#upCompareFrame").scroll_into_view_if_needed()
        fb = await pg.locator("#upCompareFrame").bounding_box()
        y = fb["y"]+fb["height"]/2
        await pg.mouse.move(fb["x"]+fb["width"]*0.5, y); await pg.mouse.down()
        for k in range(1,15): await pg.mouse.move(fb["x"]+fb["width"]*(0.5-0.35*k/14), y); await pg.wait_for_timeout(20)
        await pg.mouse.up(); await pg.wait_for_timeout(300)
        print("handle after drag to 15%", await pg.eval_on_selector("#upHandle","e=>e.style.left"))
        await pg.screenshot(path=f"/home/user/review/chr/drag-{W}.png")
        # batch convert
        await pg.click("[data-page=batch-convert]"); await pg.wait_for_timeout(900)
        await pg.click("#bc .folder-pick .btn"); await pg.wait_for_timeout(900)
        await pg.click("#bc .fmt:nth-child(2)"); await pg.wait_for_timeout(400)
        print("picked", await pg.eval_on_selector("#bc .fmt.on b","e=>e.textContent"))
        await pg.click("#bc .controls-foot .btn-hero"); await pg.wait_for_timeout(2600)
        print("log", await pg.eval_on_selector_all("#bc .log-item .t","l=>l.map(e=>e.textContent)"))
        for frac in (0.5, 0.15, 0.85):
            pass
        await b.close()
async def main():
    async with async_playwright() as p:
        for W, H in [(960,600),(1024,680),(1280,720),(1360,880)]:
            await run(p, W, H)
asyncio.run(main())
