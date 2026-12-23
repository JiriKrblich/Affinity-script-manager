"""Exercise the native or packaged WebKit view inside a private Xvfb and D-Bus session."""
import json
import queue
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import os
import signal
import subprocess
import sys
import time
from pathlib import Path
from tempfile import TemporaryDirectory

import pyatspi


def wait_for(app, label, *roles):
    deadline = time.monotonic() + 45
    desktop = pyatspi.Registry.getDesktop(0)
    while time.monotonic() < deadline:
        if app.poll() is not None:
            raise RuntimeError(f"Script Manager exited early ({app.returncode})")
        try:
            node = pyatspi.findDescendant(
                desktop, lambda n: n.getRole() in roles and n.name == label
            )
            if node and node.getState().contains(pyatspi.STATE_ENABLED):
                return node
        except (RuntimeError, LookupError):
            # The accessibility tree is replaced during WebKit startup.
            pass
        time.sleep(0.25)
    raise TimeoutError(f"Missing enabled control {label!r}")


class AffinityStub(BaseHTTPRequestHandler):
    def do_GET(self):
        assert self.path == "/sse"
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.end_headers()
        self.wfile.write(b"event: endpoint\ndata: /rpc\n\n")
        while (item := self.server.responses.get()) is not None:
            self.wfile.write(b"event: message\ndata: " + json.dumps(item).encode() + b"\n\n")

    def do_POST(self):
        assert self.path == "/rpc"
        request = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        self.send_response(202)
        self.end_headers()
        if request["method"] == "notifications/initialized":
            return
        if request["method"] == "initialize":
            result = {"serverInfo": {"version": "test-3.1"}}
        else:
            tool = request["params"]["name"]
            if tool == "execute_script":
                text = json.dumps({
                    "permissions": {"fileSystem": True, "network": False, "genAI": True},
                    "desktopPath": "/fixture/Desktop",
                    "roots": ["/fixture"],
                })
            else:
                text = {"read_sdk_documentation_topic": "", "list_library_scripts": "Grid"}[tool]
            result = {"content": [{"type": "text", "text": text}]}
        self.server.responses.put({"jsonrpc": "2.0", "id": request["id"], "result": result})


def reconnect(app):
    with ThreadingHTTPServer(("127.0.0.1", 6767), AffinityStub) as server:
        server.responses = queue.Queue()
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            button = wait_for(app, "Check again", pyatspi.ROLE_PUSH_BUTTON)
            if not button.queryAction().doAction(0):
                raise RuntimeError("Cannot refresh Affinity Status")
            wait_for(app, "Allowed folders", pyatspi.ROLE_HEADING)
            wait_for(app, "Affinity · Scripts (1)", pyatspi.ROLE_PUSH_BUTTON)
            heading = wait_for(app, "MCP connection", pyatspi.ROLE_HEADING)
            text = heading.parent.queryText().getText(0, -1)
            for value in ("Server version\ntest-3.1", "Latency\n", " ms\nStatus\nConnected",
                          "File system\nAllowed", "Desktop access\nAllowed", "Network\nNot allowed",
                          "Canva AI\nAllowed", "Desktop: /fixture/Desktop", "Saved scripts can have different permissions"):
                if value not in text:
                    raise RuntimeError(f"Missing status value {value!r} in {text!r}")
            wait_for(app, "/fixture", pyatspi.ROLE_LIST_ITEM)
        finally:
            server.responses.put(None)
            server.shutdown()


def stop(app):
    try:
        os.killpg(app.pid, signal.SIGTERM)
    except ProcessLookupError:
        pass
    app.wait(timeout=10)


def check_start_pages(args, env, preferences):
    settings = json.loads(preferences.read_text())
    if not settings["collapsed"]:
        raise RuntimeError("Sidebar toggle was not persisted")
    for route, label in [("favorites", "Favorites"), ("updates", "Updates"),
                         ("community", "Community"), ("develop", "Code Editor"),
                         ("local", "My Scripts")]:
        settings["start"] = route
        preferences.write_text(json.dumps(settings))
        app = subprocess.Popen(args, env=env, start_new_session=True)
        try:
            wait_for(app, "Affinity · Disconnected", pyatspi.ROLE_PUSH_BUTTON)
            # WebKit reuses the initial heading when preferences arrive. Read
            # its live text instead of the cached initial accessible name.
            deadline = time.monotonic() + 10
            while time.monotonic() < deadline:
                heading = pyatspi.findDescendant(
                    pyatspi.Registry.getDesktop(0),
                    lambda n: n.getRole() == pyatspi.ROLE_HEADING
                    and n.queryText().getText(0, -1) == label,
                )
                nav = wait_for(app, "Code Editor", pyatspi.ROLE_PUSH_BUTTON)
                if heading and 0 < nav.queryComponent().getSize()[0] < 100:
                    break
                time.sleep(0.1)
            else:
                raise RuntimeError(f"Did not restore {route} with a collapsed sidebar")
            print(f"Restored {label} and collapsed sidebar")
        finally:
            stop(app)


def check_profile_recovery(args, env, preferences):
    pointer = preferences.parent / "active-profile.json"
    original = preferences.read_bytes()
    pointer.write_text("{")
    app = subprocess.Popen(args, env=env, start_new_session=True)
    try:
        button = wait_for(app, "Switch", pyatspi.ROLE_PUSH_BUTTON)
        if pointer.read_text() != "{":
            raise RuntimeError("Profile changed before confirmation")
        if not button.queryAction().doAction(0):
            raise RuntimeError("Cannot switch to the original profile")
        confirm = wait_for(app, "OK", pyatspi.ROLE_PUSH_BUTTON)
        if not confirm.queryAction().doAction(0):
            raise RuntimeError("Cannot confirm profile change")
        deadline = time.monotonic() + 10
        while pointer.read_text() == "{":
            if time.monotonic() > deadline:
                raise TimeoutError("Profile switch was not persisted")
            time.sleep(0.1)
        if json.loads(pointer.read_text()) != "Tauri" or preferences.read_bytes() != original:
            raise RuntimeError("Unexpected change to the original profile")
        wait_for(app, "My Scripts", pyatspi.ROLE_HEADING)
        print("Recovered the original profile after a damaged profile selection")
    finally:
        stop(app)


with TemporaryDirectory() as home:
    env = dict(os.environ, HOME=home, LANG="C.UTF-8", LC_ALL="C.UTF-8",
               GTK_MODULES="atk-bridge", WEBKIT_DISABLE_DMABUF_RENDERER="1")
    for key in ("CONFIG", "CACHE", "DATA", "STATE"):
        env[f"XDG_{key}_HOME"] = str(Path(home) / key.lower())
    binary = Path(sys.argv[1]).resolve(strict=True)
    args = [binary]
    mount = os.environ.get("ASM_TEST_FUSE") == "1"
    if binary.suffix.lower() == ".appimage" and not mount:
        args.append("--appimage-extract-and-run")
    app = subprocess.Popen(args, env=env, start_new_session=True)
    try:
        wait_for(app, "Affinity · Disconnected", pyatspi.ROLE_PUSH_BUTTON)
        if mount:
            mounts = Path("/proc/self/mountinfo").read_text().splitlines()
            if not any(".mount_" in row and " - fuse" in row and binary.name.replace(" ", r"\040") in row
                       for row in mounts):
                raise RuntimeError("Expected an active FUSE mount for the AppImage")
        editor = wait_for(app, "Code Editor", pyatspi.ROLE_PUSH_BUTTON)
        if not editor.queryAction().doAction(0):
            raise RuntimeError("Could not activate Code Editor")
        area = wait_for(app, "JavaScript", pyatspi.ROLE_ENTRY, pyatspi.ROLE_TEXT)
        if not area.getState().contains(pyatspi.STATE_EDITABLE):
            raise RuntimeError("Editor is not editable")
        print(f"{binary.name} reported disconnected and opened an editable WebKit code editor")
        if os.environ.get("ASM_TEST_RECONNECT") == "1":
            status = wait_for(app, "Affinity Status", pyatspi.ROLE_PUSH_BUTTON)
            if not status.queryAction().doAction(0):
                raise RuntimeError("Cannot open Affinity Status")
            wait_for(app, "MCP connection", pyatspi.ROLE_HEADING)
            reconnect(app)
            print("Reconnected to the private MCP fixture and verified permission scope")
        if os.environ.get("ASM_TEST_RESTART") == "1":
            toggle = wait_for(app, "Toggle sidebar", pyatspi.ROLE_PUSH_BUTTON)
            if not toggle.queryAction().doAction(0):
                raise RuntimeError("Cannot collapse sidebar")
            preferences, = Path(env["XDG_DATA_HOME"]).glob("*/preferences.json")
            deadline = time.monotonic() + 5
            while not json.loads(preferences.read_text())["collapsed"]:
                if time.monotonic() > deadline:
                    raise TimeoutError("Sidebar preference missing")
                time.sleep(0.1)
    finally:
        stop(app)
    if os.environ.get("ASM_TEST_RESTART") == "1":
        check_start_pages(args, env, preferences)
        check_profile_recovery(args, env, preferences)
