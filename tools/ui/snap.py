#!/usr/bin/env python3
"""Drive the built UI in a WebKitGTK view and save screenshots.

Runs under Xvfb in the verification image. Outside Tauri the frontend uses its
mock IPC (src/lib/mock.js), so this checks layout, styling and page flows,
not the Rust commands (those have their own tests).

Usage: snap.py <url> <steps.json> <out_dir> [width height]
steps.json: [{"js": "...", "wait": 600, "shot": "name.png"}, ...]
JS errors are collected and printed; exit code 1 when any occurred.
"""
import json
import sys

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("WebKit2", "4.1")
import cairo  # noqa: E402,F401  (registers the cairo struct converter)
from gi.repository import GLib, Gtk, WebKit2  # noqa: E402

url, steps_path, out_dir = sys.argv[1:4]
width, height = (int(sys.argv[4]), int(sys.argv[5])) if len(sys.argv) > 5 else (1440, 900)
steps = json.load(open(steps_path, encoding="utf-8"))
errors = []

win = Gtk.Window()
win.set_default_size(width, height)
view = WebKit2.WebView()
settings = view.get_settings()
settings.set_enable_developer_extras(True)
win.add(view)
win.show_all()

ucm = view.get_user_content_manager()
ucm.register_script_message_handler("err")
ucm.connect("script-message-received::err", lambda _m, r: errors.append(r.get_js_value().to_string()))
ucm.add_script(
    WebKit2.UserScript.new(
        "window.addEventListener('error',e=>webkit.messageHandlers.err.postMessage(String(e.message)+' @'+e.filename+':'+e.lineno));"
        "window.addEventListener('unhandledrejection',e=>webkit.messageHandlers.err.postMessage('rejection: '+String(e.reason)));",
        WebKit2.UserContentInjectedFrames.TOP_FRAME,
        WebKit2.UserScriptInjectionTime.START,
        None,
        None,
    )
)

state = {"i": 0}


def snapshot(name, done):
    def cb(v, res):
        surf = v.get_snapshot_finish(res)
        surf.write_to_png(f"{out_dir}/{name}")
        print("shot", name, flush=True)
        done()

    view.get_snapshot(WebKit2.SnapshotRegion.VISIBLE, WebKit2.SnapshotOptions.NONE, None, cb)


def run_step():
    if state["i"] >= len(steps):
        Gtk.main_quit()
        return False
    step = steps[state["i"]]
    state["i"] += 1
    if step.get("js"):
        view.evaluate_javascript(step["js"], -1, None, None, None, None, None)

    def after():
        if step.get("shot"):
            snapshot(step["shot"], lambda: GLib.idle_add(run_step))
        else:
            GLib.idle_add(run_step)
        return False

    GLib.timeout_add(step.get("wait", 400), after)
    return False


def on_load(v, event):
    if event == WebKit2.LoadEvent.FINISHED and state["i"] == 0:
        GLib.timeout_add(900, run_step)


view.connect("load-changed", on_load)
view.load_uri(url)
GLib.timeout_add_seconds(120, Gtk.main_quit)
Gtk.main()
for e in errors:
    print("JS ERROR:", e)
sys.exit(1 if errors else 0)
