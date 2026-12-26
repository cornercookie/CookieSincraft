"""Minimal W3C WebDriver client for driving the real app through tauri-driver.

Clicks and drags go through the WebDriver Actions API, which WebKit turns into
real input events (hit testing, pointer capture, default actions such as an
image starting a native drag). Scripts are only used to *read* state.
"""
import base64
import json
import time
import urllib.request

import os
TRACE = bool(os.environ.get("CS_E2E_TRACE"))
ELEM = "element-6066-11e4-a52e-4f735466cecf"


class WebDriverError(Exception):
    pass


class Session:
    def __init__(self, app, url="http://127.0.0.1:4444"):
        self.url = url
        caps = {"capabilities": {"alwaysMatch": {"tauri:options": {"application": app}}}}
        r = self._req("POST", "/session", caps)
        self.sid = r["sessionId"]

    def _req(self, method, path, body=None):
        if TRACE:
            print("  wd", method, path.split("/")[-1], json.dumps(body, ensure_ascii=False)[:160] if body else "", flush=True)
        data = json.dumps(body).encode() if body is not None else None
        req = urllib.request.Request(self.url + path, data=data, method=method, headers={"Content-Type": "application/json"})
        try:
            with urllib.request.urlopen(req, timeout=300) as resp:
                out = json.loads(resp.read() or b"{}")
        except urllib.error.HTTPError as e:
            raise WebDriverError(e.read().decode(errors="replace")[:600]) from None
        return out.get("value", out)

    def s(self, method, path, body=None):
        return self._req(method, f"/session/{self.sid}{path}", body)

    def quit(self):
        try:
            self._req("DELETE", f"/session/{self.sid}")
        except Exception:  # noqa: BLE001
            pass

    # ---- reading ----
    def js(self, script, *args):
        return self.s("POST", "/execute/sync", {"script": script, "args": list(args)})

    def find(self, css):
        try:
            return self.s("POST", "/element", {"using": "css selector", "value": css})[ELEM]
        except WebDriverError:
            return None

    def wait_for(self, expr, timeout=20.0, step=0.2):
        end = time.time() + timeout
        last = None
        while time.time() < end:
            last = self.js("return (" + expr + ")")
            if last:
                return last
            time.sleep(step)
        return last

    def shot(self, path):
        png = self.s("GET", "/screenshot")
        open(path, "wb").write(base64.b64decode(png))

    def set_window(self, w, h):
        self.s("POST", "/window/rect", {"width": w, "height": h, "x": 0, "y": 0})

    # ---- real input ----
    FIND = (
        "const q=arguments[0]; const m=q.match(/^(.*)::text\\((.*)\\)$/);"
        "const e=m ? [...document.querySelectorAll(m[1])].find(x=>x.textContent.trim()===m[2]) : document.querySelector(q);"
    )

    def _rect(self, css):
        """css may end with ::text(label) to pick the element whose text is exactly label."""
        r = self.js(self.FIND + "if(!e) return null; e.scrollIntoView({block:'center',inline:'nearest'}); return 1", css)
        if not r:
            raise WebDriverError(f"element not found: {css}")
        time.sleep(0.25)
        return self.js(self.FIND + "const r=e.getBoundingClientRect(); return [r.left,r.top,r.width,r.height]", css)

    def _act(self, seq):
        self.s("POST", "/actions", {"actions": [{"type": "pointer", "id": "mouse", "parameters": {"pointerType": "mouse"}, "actions": seq}]})
        self.s("DELETE", "/actions")

    def click(self, css, at=(0.5, 0.5)):
        x, y, w, h = self._rect(css)
        px, py = int(x + w * at[0]), int(y + h * at[1])
        self._act([
            {"type": "pointerMove", "duration": 0, "x": px, "y": py, "origin": "viewport"},
            {"type": "pointerDown", "button": 0},
            {"type": "pause", "duration": 60},
            {"type": "pointerUp", "button": 0},
        ])

    def drag(self, css, frm, to, steps=12):
        x, y, w, h = self._rect(css)
        sx, sy = x + w * frm[0], y + h * frm[1]
        ex, ey = x + w * to[0], y + h * to[1]
        seq = [{"type": "pointerMove", "duration": 0, "x": int(sx), "y": int(sy), "origin": "viewport"}, {"type": "pointerDown", "button": 0}]
        for k in range(1, steps + 1):
            seq.append({"type": "pointerMove", "duration": 25, "x": int(sx + (ex - sx) * k / steps), "y": int(sy + (ey - sy) * k / steps), "origin": "viewport"})
        seq.append({"type": "pointerUp", "button": 0})
        self._act(seq)

    def keys(self, seq):
        self.s("POST", "/actions", {"actions": [{"type": "key", "id": "kbd", "actions": seq}]})
        self.s("DELETE", "/actions")

    def type_into(self, css, text):
        """Click into the field, select what is there and type, like a person."""
        self.click(css, at=(0.3, 0.5))
        CTRL = "\ue009"
        seq = [{"type": "keyDown", "value": CTRL}, {"type": "keyDown", "value": "a"}, {"type": "keyUp", "value": "a"}, {"type": "keyUp", "value": CTRL}]
        seq.append({"type": "keyDown", "value": "\ue017"})  # Delete
        seq.append({"type": "keyUp", "value": "\ue017"})
        for ch in text:
            seq += [{"type": "keyDown", "value": ch}, {"type": "keyUp", "value": ch}]
        self.keys(seq)
        time.sleep(0.15)

    def select(self, css, value):
        """Choose an <option> the way WebDriver does for a person (element click on the option)."""
        ref = self.js("return document.querySelector(arguments[0] + ' option[value=\"' + arguments[1] + '\"]')", css, value)
        if not ref or ELEM not in ref:
            raise WebDriverError(f"no option {value} in {css}")
        self.s("POST", f"/element/{ref[ELEM]}/click", {})
        time.sleep(0.2)
        got = self.js("return document.querySelector(arguments[0]).value", css)
        if got != value:
            raise WebDriverError(f"{css} shows {got}, wanted {value}")
