"""Exercise the native or packaged WebKit view inside a private Xvfb and D-Bus session."""
from contextlib import contextmanager
import json
import socket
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


def wait_for(app, label, *roles, contains=False):
    deadline = time.monotonic() + 45
    desktop = pyatspi.Registry.getDesktop(0)
    while time.monotonic() < deadline:
        if app.poll() is not None:
            raise RuntimeError(f"Script Manager exited early ({app.returncode})")
        try:
            node = pyatspi.findDescendant(
                desktop, lambda n: n.getRole() in roles
                and (label in (n.name or "") if contains else n.name == label)
            )
            if node and node.getState().contains(pyatspi.STATE_ENABLED):
                return node
        except (RuntimeError, LookupError):
            # The accessibility tree is replaced during WebKit startup.
            pass
        time.sleep(0.25)
    raise TimeoutError(f"Missing enabled control {label!r}")


class AffinityStub(BaseHTTPRequestHandler):
    def hold(self, stage):
        if self.server.delay == stage:
            self.server.waiting.set()
            self.server.resume.wait()

    def do_GET(self):
        assert self.path == "/sse"
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.end_headers()
        responses = queue.Queue()
        endpoint = f"/rpc/{id(responses)}"
        self.server.sessions[endpoint] = responses
        self.wfile.write(f"event: endpoint\ndata: {endpoint}\n\n".encode())
        while (item := responses.get()) is not None:
            self.wfile.write(b"event: message\ndata: " + json.dumps(item).encode() + b"\n\n")

    def do_POST(self):
        responses = self.server.sessions[self.path]
        request = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        self.send_response(202)
        self.end_headers()
        if request["method"] == "notifications/initialized":
            return
        if request["method"] == "initialize":
            result = {"serverInfo": {"version": "test-3.1"}}
        else:
            tool = request["params"]["name"]
            self.server.tools.put(tool)
            if tool == "execute_script":
                if "Document.current" in request["params"]["arguments"]["script"]:
                    # Hold the first preview until a second request has reached
                    # Affinity. A stale read must not occupy the bridge lock.
                    if not self.server.preview_started.is_set():
                        self.server.preview_started.set()
                        self.server.release.wait()
                    else:
                        self.server.retry.set()
                    text = ""
                elif "Application.shortVersion" in request["params"]["arguments"]["script"]:
                    self.hold("version")
                    text = "3.1"
                else:
                    self.hold("health")
                    text = json.dumps({
                        "permissions": {"fileSystem": True, "network": False, "genAI": True},
                        "desktopPath": "/fixture/Desktop",
                        "roots": ["/fixture"],
                    })
            elif tool == "read_library_script":
                self.hold("metadata")
                title = request["params"]["arguments"]["title"]
                self.server.reads.put(title)
                if self.server.miss_once:
                    self.server.miss_once = False
                    responses.put({"jsonrpc": "2.0", "id": request["id"], "result": {
                        "isError": True, "content": [{"type": "text", "text": "Script not found"}]}})
                    return
                text = f"// {title}"
            elif tool == "list_sdk_documentation":
                self.hold("index")
                text = "preamble, nodes.js"
            elif tool == "read_sdk_documentation_topic":
                if request["params"]["arguments"]["filename"] == "nodes.js":
                    self.hold("article")
                    text = "# Test SDK topic"
                else:
                    text = ""
            else:
                text = {"list_library_scripts": self.server.library}[tool]
            result = {"content": [{"type": "text", "text": text}]}
        responses.put({"jsonrpc": "2.0", "id": request["id"], "result": result})


class IPv6Server(ThreadingHTTPServer):
    address_family = socket.AF_INET6


@contextmanager
def bridge(host, library):
    server_class = IPv6Server if host == "::1" else ThreadingHTTPServer
    with server_class((host, 6767), AffinityStub) as server:
        server.library = library
        server.miss_once = False
        server.reads = queue.Queue()
        server.tools = queue.Queue()
        server.sessions = {}
        server.delay = None
        server.resume = threading.Event()
        server.waiting = threading.Event()
        server.preview_started = threading.Event()
        server.retry = threading.Event()
        server.release = threading.Event()
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            yield server
        finally:
            server.resume.set()
            server.release.set()
            server.shutdown()
            for responses in list(server.sessions.values()):
                responses.put(None)


def check_disk_comparisons(server, folder):
    script = folder / "Grid.js"
    other = folder / "Unrelated.js"
    if script.exists() or other.exists():
        raise RuntimeError("Watcher test requires unused filenames")

    def quiet():
        try:
            title = server.reads.get(timeout=2)
        except queue.Empty:
            return
        raise RuntimeError(f"Unnecessary comparison for {title}")

    try:
        script.write_text("// first")
        original = script.stat()
        quiet()
        for content in ("// other", "// third"):
            script.write_text(content)
            os.utime(script, ns=(original.st_atime_ns, original.st_mtime_ns))
            if server.reads.get(timeout=8) != "Grid":
                raise RuntimeError("Wrong script compared")
            script.touch()
            other.write_text(content)
            quiet()
        while not server.tools.empty():
            if server.tools.get_nowait() == "save_script_to_library":
                raise RuntimeError("Watcher installed a script without confirmation")
        print("Verified same-stamp edits, no duplicate comparisons and no automatic install")
    finally:
        script.unlink(missing_ok=True)
        other.unlink(missing_ok=True)


def check_hidden_title(app, server):
    library = wait_for(app, "My Scripts", pyatspi.ROLE_PUSH_BUTTON, contains=True)
    if not library.queryAction().doAction(0):
        raise RuntimeError("Cannot open the local library")
    wait_for(app, "Check in Affinity", pyatspi.ROLE_PUSH_BUTTON)
    server.miss_once = True
    click(app, "Check in Affinity")
    title = server.reads.get(timeout=5)
    alternate = server.reads.get(timeout=5)
    if alternate != (title[:-3] if title.lower().endswith(".js") else title + ".js"):
        raise RuntimeError(f"Incorrect alternate title: {title} and {alternate}")
    wait_for(app, "Affinity · Scripts (2)", pyatspi.ROLE_PUSH_BUTTON)
    if pyatspi.findDescendant(pyatspi.Registry.getDesktop(0),
                             lambda n: n.name == "Check in Affinity"):
        raise RuntimeError("Verified title still offered for lookup")
    while not server.tools.empty():
        if server.tools.get_nowait() == "save_script_to_library":
            raise RuntimeError("Lookup wrote to the library")
    print("Verified a hidden title through a read-only extension fallback")


def reconnect(app, draft):
    with bridge("127.0.0.1", "Grid") as server:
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
        if draft:
            check_disk_comparisons(server, draft[0].parent)
            check_hidden_title(app, server)
        check_preview_cancel(app, server)
        check_panel_cancel(app, server)

    # Drop every SSE session, then return on the other loopback address with
    # a different library. Keep the same WebView and its unsaved buffer.
    click(app, "Affinity Status")
    wait_for(app, "Affinity · Disconnected", pyatspi.ROLE_PUSH_BUTTON)
    wait_for(app, "Check again", pyatspi.ROLE_PUSH_BUTTON)
    with bridge("::1", "Restored One, Restored Two.js") as restored:
        click(app, "Check again")
        wait_for(app, "Affinity · Scripts (2)", pyatspi.ROLE_PUSH_BUTTON)
        library = wait_for(app, "My Scripts", pyatspi.ROLE_PUSH_BUTTON, contains=True)
        if not library.queryAction().doAction(0):
            raise RuntimeError("Cannot reopen the library after reconnecting")
        click(app, "Just in Affinity 2")
        pending = {"Restored One", "Restored Two.js"}
        deadline = time.monotonic() + 10
        while pending:
            try:
                title = restored.reads.get(timeout=max(0, deadline - time.monotonic()))
            except queue.Empty:
                raise TimeoutError(f"Missing library metadata after reconnecting: {pending}")
            if title == "Grid":
                raise RuntimeError("Stale script requested after reconnecting")
            pending.discard(title)
        check_inspector(app)
        click(app, "Code Editor")
        if draft:
            first, original, text = draft
            expect_buffer(app, first.name, text)
            if first.read_text() != original:
                raise RuntimeError("Reconnecting saved an uncommitted draft")
        else:
            for title in ("Restored One", "Restored Two.js"):
                click(app, title)
                expect_buffer(app, title.removesuffix(".js") + ".js", f"// {title}")
            print("Remote scripts with and without extensions opened with one .js suffix")
        print("Recovered the changed library over IPv6 after losing the IPv4 session")


def click(app, label):
    if not wait_for(app, label, pyatspi.ROLE_PUSH_BUTTON).queryAction().doAction(0):
        raise RuntimeError(f"Cannot activate {label!r}")


def check_inspector(app):
    def back_to_library():
        click(app, "Useful links")
        wait_for(app, "Useful links", pyatspi.ROLE_HEADING)
        button = wait_for(app, "My Scripts", pyatspi.ROLE_PUSH_BUTTON, contains=True)
        if not button.queryAction().doAction(0):
            raise RuntimeError("Cannot return to the library")
        wait_for(app, "Just in Affinity 2", pyatspi.ROLE_PUSH_BUTTON)

    def expect_selection():
        deadline = time.monotonic() + 6
        while time.monotonic() < deadline:
            if pyatspi.findDescendant(pyatspi.Registry.getDesktop(0),
                    lambda n: n.getRole() == pyatspi.ROLE_HEADING
                    and n.queryText().getText(0, -1) == "Restored Two.js"):
                return
            time.sleep(0.1)
        raise RuntimeError("Inspector did not show the second remote script")

    wait_for(app, "Restored One", pyatspi.ROLE_HEADING)
    click(app, "Run")
    wait_for(app, "Run without install", pyatspi.ROLE_DIALOG, contains=True)
    wait_for(app, "Cancel", pyatspi.ROLE_PUSH_BUTTON)
    desktop = pyatspi.Registry.getDesktop(0)
    if pyatspi.findDescendant(desktop, lambda n: n.name == "Useful links"):
        raise RuntimeError("Sidebar is still accessible behind the run dialog")
    press_key(0xff1b)
    wait_for(app, "Restored One", pyatspi.ROLE_HEADING)
    print("Dismissed run preview with Escape without executing the script")
    buttons = pyatspi.findAllDescendants(pyatspi.Registry.getDesktop(0),
        lambda n: n.getRole() == pyatspi.ROLE_PUSH_BUTTON and n.name == "Download to Library")
    rows = [n.parent for n in buttons if n.parent.getRole() == pyatspi.ROLE_SECTION]
    if len(rows) != 2 or not rows[1].queryComponent().grabFocus():
        raise RuntimeError("Cannot focus the second remote script")
    press_key(0xff0d)
    expect_selection()
    back_to_library()
    expect_selection()
    click(app, "Done")
    time.sleep(0.2)
    press_key(0xff0d)  # Enter on the row focused by the close action.
    expect_selection()
    click(app, "Done")
    back_to_library()
    wait_for(app, "Download to Library", pyatspi.ROLE_PUSH_BUTTON)
    if pyatspi.findDescendant(pyatspi.Registry.getDesktop(0),
            lambda n: n.getRole() == pyatspi.ROLE_PUSH_BUTTON and n.name == "Done"):
        raise RuntimeError("Closed inspector reopened after navigation")
    print("Restored script details, keyboard focus and the closed inspector")


def check_panel_cancel(app, server):
    def open_article():
        card = wait_for(app, "nodes.js", pyatspi.ROLE_PUSH_BUTTON, contains=True)
        if not card.queryAction().doAction(0):
            raise RuntimeError("Cannot open the SDK article")

    for stage in ("health", "metadata", "index", "version", "article"):
        server.delay = stage
        server.resume = threading.Event()
        server.waiting.clear()
        server.retry.clear()
        if stage == "metadata":
            # Leave the editor first, as its source selector has the same
            # name as the sidebar item without the library count.
            click(app, "Useful links")
            wait_for(app, "Useful links", pyatspi.ROLE_HEADING)
            library = wait_for(app, "My Scripts", pyatspi.ROLE_PUSH_BUTTON, contains=True)
            if not library.queryAction().doAction(0):
                raise RuntimeError("Cannot open the local library")
            remote = wait_for(app, "Just in Affinity", pyatspi.ROLE_PUSH_BUTTON, contains=True)
            if not remote.queryAction().doAction(0):
                raise RuntimeError("Cannot open the remote library")
        else:
            click(app, "Affinity Status" if stage == "health" else "Documentation")
        if stage == "article":
            open_article()
        if not server.waiting.wait(5):
            raise TimeoutError(f"Missing {stage} request")
        click(app, "Code Editor")
        click(app, "Preview")
        if not server.retry.wait(5):
            raise TimeoutError(f"Preview blocked by stale {stage} request")
        server.delay = None
        server.resume.set()
        wait_for(app, "Preview", pyatspi.ROLE_PUSH_BUTTON)
        print(f"Preview reached the bridge while {stage} was delayed", flush=True)

    click(app, "Documentation")
    open_article()
    wait_for(app, "nodes.js", pyatspi.ROLE_HEADING)
    wait_for(app, "Test SDK topic", pyatspi.ROLE_HEADING)
    click(app, "← Back to Documentation")
    wait_for(app, "nodes.js", pyatspi.ROLE_PUSH_BUTTON, contains=True)
    print("Reopened the SDK article after cancellation and returned to the index")


def check_preview_cancel(app, server):
    click(app, "Code Editor")
    click(app, "Preview")
    if not server.preview_started.wait(5):
        raise TimeoutError("Preview never reached Affinity")
    start = time.monotonic()
    click(app, "Affinity Status")
    wait_for(app, "MCP connection", pyatspi.ROLE_HEADING)
    click(app, "Code Editor")
    click(app, "Preview")
    if not server.retry.wait(5):
        raise TimeoutError("New preview stalled behind the previous document request")
    server.release.set()
    wait_for(app, "Preview", pyatspi.ROLE_PUSH_BUTTON)
    print(f"Preview retried across two page switches in {time.monotonic() - start:.2f}s including AT-SPI polling")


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
    library, = Path(env["XDG_DATA_HOME"]).glob("*/MyScripts")
    initial = library / "000-start.js"
    initial.write_text("// restored editor")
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
            if route == "develop":
                expect_buffer(app, initial.name, initial.read_text())
            print(f"Restored {label} and collapsed sidebar")
        finally:
            stop(app)


def drag_files(paths):
    """Send actual file URIs from a GTK drag source on the private Xvfb display."""
    import ctypes as c
    import gi
    gi.require_version("Gdk", "3.0")
    gi.require_version("Gtk", "3.0")
    from gi.repository import Gdk, Gtk

    uris = [p.resolve().as_uri() for p in paths]
    source = Gtk.Window()
    source.set_decorated(False)
    source.set_accept_focus(False)
    source.set_default_size(120, 70)
    source.move(20, 200)
    pad = Gtk.EventBox()
    source.add(pad)
    pad.add(Gtk.Label(label="Drag scripts"))
    pad.drag_source_set(Gdk.ModifierType.BUTTON1_MASK, [], Gdk.DragAction.COPY)
    pad.drag_source_add_uri_targets()
    pad.connect("drag-data-get", lambda widget, ctx, data, info, stamp: data.set_uris(uris))

    def pump(seconds):
        deadline = time.monotonic() + seconds
        while time.monotonic() < deadline:
            while Gtk.events_pending():
                Gtk.main_iteration_do(False)
            time.sleep(0.01)

    x11 = c.CDLL("libX11.so.6")
    xt = c.CDLL("libXtst.so.6")
    x11.XOpenDisplay.restype = c.c_void_p
    display = c.c_void_p(x11.XOpenDisplay(None))
    if not display:
        raise RuntimeError("The drag test requires an isolated Xvfb display")

    def mouse(x, event="abs"):
        if event == "abs":
            xt.XTestFakeMotionEvent(display, -1, x, 230, c.c_ulong(0))
        else:
            xt.XTestFakeButtonEvent(display, 1, int(event == "b1p"), c.c_ulong(0))
        x11.XFlush(display)
        pump(0.08)

    try:
        source.show_all()
        pump(0.3)
        mouse(80)
        mouse(80, "b1p")
        try:
            for x in range(90, 660, 20):
                mouse(x)
        finally:
            mouse(650, "b1r")
        pump(0.6)
    finally:
        x11.XCloseDisplay(display)
        source.destroy()


def finish_import(app, count, skipped):
    # The details panel behind the modal also has a button named Done.
    dialog = wait_for(app, "Add Script", pyatspi.ROLE_DIALOG)
    deadline = time.monotonic() + 10
    while time.monotonic() < deadline:
        done = pyatspi.findDescendant(
            dialog, lambda n: n.getRole() == pyatspi.ROLE_PUSH_BUTTON and n.name == "Done"
        )
        if done:
            rows = pyatspi.findAllDescendants(
                dialog, lambda n: n.getRole() in (pyatspi.ROLE_STATUS_BAR, pyatspi.ROLE_PARAGRAPH)
            )
            texts = [n.queryText().getText(0, -1) for n in rows]
            if (f"My Scripts · {count}" in texts
                    and sum(t.endswith("Already exists. Skipped.") for t in texts) == skipped):
                if not done.queryAction().doAction(0):
                    raise RuntimeError("Cannot dismiss the import summary")
                return
        time.sleep(0.1)
    raise RuntimeError(f"Incorrect import summary, expected {count} and {skipped} duplicates")


def check_live_catalog(app):
    """Optional online test with the public catalog, outside the offline CI namespace."""
    click(app, "Community")
    wait_for(app, "Next", pyatspi.ROLE_PUSH_BUTTON)
    search = "Search scripts by name, author, description…"
    entry = wait_for(app, search, pyatspi.ROLE_ENTRY, pyatspi.ROLE_TEXT)
    bounds = entry.queryComponent().getExtents(pyatspi.DESKTOP_COORDS)
    for label in ("List", "Compact", "Grid"):
        control = wait_for(app, label, pyatspi.ROLE_TOGGLE_BUTTON)
        rect = control.queryComponent().getExtents(pyatspi.DESKTOP_COORDS)
        if rect.x < bounds.x + bounds.width or not rect.y <= bounds.y + bounds.height / 2 <= rect.y + rect.height:
            raise RuntimeError(f"{label} is outside the search toolbar")
        if not control.queryAction().doAction(0):
            raise RuntimeError(f"Cannot switch to {label}")

    click(app, "Details")
    click(app, "Version history")
    wait_for(app, "Version history", pyatspi.ROLE_HEADING)
    click(app, "Back")
    wait_for(app, "Version history", pyatspi.ROLE_PUSH_BUTTON)
    desktop = pyatspi.Registry.getDesktop(0)
    if pyatspi.findDescendant(desktop, lambda n: n.name == search):
        raise RuntimeError("Search is still accessible behind the community dialog")
    press_key(0xff1b)
    entry = wait_for(app, search, pyatspi.ROLE_ENTRY, pyatspi.ROLE_TEXT)
    if not entry.queryComponent().grabFocus():
        raise RuntimeError("Cannot focus search after dismissing the community dialog")
    for letter in "zznomatchzz":
        press_key(ord(letter))
    def no_matches(node):
        try:
            return node.queryText().getText(0, -1) == "No scripts match your selection."
        except (NotImplementedError, RuntimeError):
            return False

    deadline = time.monotonic() + 8
    while not pyatspi.findDescendant(desktop, no_matches):
        if time.monotonic() > deadline:
            raise TimeoutError("Missing message for an empty Community search")
        time.sleep(0.1)
    if pyatspi.findDescendant(desktop, lambda n: n.name == "Next"):
        raise RuntimeError("Featured carousel still visible during search")
    print("Verified Community views, history navigation, Escape and empty search")


def check_offline_filters(app):
    title = "Status · Sort by"
    click(app, title)
    order = wait_for(app, "Sort by Favorites", pyatspi.ROLE_COMBO_BOX)
    status = pyatspi.findDescendant(
        pyatspi.Registry.getDesktop(0),
        lambda n: n.getRole() == pyatspi.ROLE_COMBO_BOX and n.name == "Status All"
    )
    if not status or status.getState().contains(pyatspi.STATE_ENABLED):
        raise RuntimeError("Offline status selector should be disabled and show all scripts")
    trigger = wait_for(app, title, pyatspi.ROLE_PUSH_BUTTON)
    button, first, last = [
        n.queryComponent().getExtents(pyatspi.DESKTOP_COORDS) for n in (trigger, status, order)
    ]
    if not (button.y + button.height < first.y < last.y < button.y + 200
            and first.x == last.x and first.width == last.width
            and 8 <= button.x + button.width - first.x - first.width <= 24):
        raise RuntimeError(f"Incorrect filter geometry {button}, {first}, {last}")
    click(app, title)
    print("Verified offline filters and compact popover placement")


def check_file_drop(app, home, env):
    fixtures = Path("core/tests/fixtures")
    raw = Path(home) / "Local č.js"
    raw.write_bytes("// license\r\n// č\r\n".encode())
    paths = [raw, fixtures / "single.afscript", fixtures / "collection.afscripts"]
    originals = [p.read_bytes() for p in paths]
    drag_files(paths)
    wait_for(app, "Just save to My Scripts (4)", pyatspi.ROLE_PUSH_BUTTON)
    hello = wait_for(app, "Ukázky · Hello", pyatspi.ROLE_CHECK_BOX)
    if not hello.queryAction().doAction(0):
        raise RuntimeError("Cannot deselect the second collection script")
    save = wait_for(app, "Just save to My Scripts (3)", pyatspi.ROLE_PUSH_BUTTON)
    if not save.queryAction().doAction(0):
        raise RuntimeError("Cannot save the dropped scripts")
    finish_import(app, "2/3", 1)
    library, = Path(env["XDG_DATA_HOME"]).glob("*/MyScripts")
    saved = list(library.glob("*.js"))
    if len(saved) != 2 or (library / "hello.js").exists():
        raise RuntimeError(f"Incorrect drop selection: {saved}")
    if (library / raw.name).read_bytes() != originals[0]:
        raise RuntimeError("Raw JavaScript bytes changed")
    archive, = [p for p in saved if p.name != raw.name]
    if 'throw Error("+ltit +gfnC");' not in archive.read_text():
        raise RuntimeError("Missing Affinity script source")
    time.sleep(0.3)
    # A second drop must leave even locally edited copies alone.
    (library / raw.name).write_text("// local edit")
    drag_files(paths)
    save = wait_for(app, "Just save to My Scripts (4)", pyatspi.ROLE_PUSH_BUTTON)
    if not save.queryAction().doAction(0):
        raise RuntimeError("Cannot repeat the import")
    finish_import(app, "1/4", 3)
    if (library / raw.name).read_text() != "// local edit":
        raise RuntimeError("Reimport overwrote an edited script")
    if "// 🍎" not in (library / "hello.js").read_text():
        raise RuntimeError("Collection-only script was not saved")
    # Escape cancels the last drop without reading or writing any selection.
    time.sleep(0.3)
    drag_files(paths)
    wait_for(app, "Just save to My Scripts (4)", pyatspi.ROLE_PUSH_BUTTON)
    desktop = pyatspi.Registry.getDesktop(0)
    background = pyatspi.findDescendant(
        desktop, lambda n: n.getRole() == pyatspi.ROLE_PUSH_BUTTON and n.name == "Toggle sidebar"
    )
    if background:
        raise RuntimeError("The import modal exposes background controls")
    press_key(0xff1b)  # Escape
    wait_for(app, "Toggle sidebar", pyatspi.ROLE_PUSH_BUTTON)
    if originals != [p.read_bytes() for p in paths]:
        raise RuntimeError("Changed original files during drag and drop")
    print("Imported JS and both Affinity archive types offline, skipping the duplicate")


def press_key(keysym):
    import ctypes as c
    x11 = c.CDLL("libX11.so.6")
    xt = c.CDLL("libXtst.so.6")
    x11.XOpenDisplay.restype = c.c_void_p
    display = c.c_void_p(x11.XOpenDisplay(None))
    if not display:
        raise RuntimeError("Missing Xvfb display")
    try:
        key = x11.XKeysymToKeycode(display, keysym)
        for pressed in (1, 0):
            xt.XTestFakeKeyEvent(display, key, pressed, c.c_ulong(0))
        x11.XFlush(display)
    finally:
        x11.XCloseDisplay(display)


def expect_buffer(app, filename, text):
    deadline = time.monotonic() + 8
    while time.monotonic() < deadline:
        area = wait_for(app, "JavaScript", pyatspi.ROLE_ENTRY, pyatspi.ROLE_TEXT)
        name = wait_for(app, "File name", pyatspi.ROLE_ENTRY, pyatspi.ROLE_TEXT)
        if (area.getState().contains(pyatspi.STATE_EDITABLE)
                and name.queryText().getText(0, -1) == filename
                and area.queryText().getText(0, -1) == text):
            return area
        time.sleep(0.1)
    raise RuntimeError(f"Incorrect editor buffer for {filename}")


def check_editor_buffer(app, env):
    library, = Path(env["XDG_DATA_HOME"]).glob("*/MyScripts")
    first = min(library.glob("*.js"), key=lambda path: path.name.lower())
    original = first.read_text()

    area = expect_buffer(app, first.name, original)
    deadline = time.monotonic() + 5
    while not area.getState().contains(pyatspi.STATE_FOCUSED):
        if time.monotonic() > deadline:
            raise TimeoutError("Loaded script never received keyboard focus")
        time.sleep(0.05)
    draft = "x" + original
    press_key(ord("x"))
    expect_buffer(app, first.name, draft)
    click(app, "Useful links")
    wait_for(app, "Useful links", pyatspi.ROLE_HEADING)
    click(app, "Code Editor")
    expect_buffer(app, first.name, draft)
    if first.read_text() != original:
        raise RuntimeError("Returning to the editor wrote an unsaved change")
    print("Opened the first local script and preserved the unsaved buffer across navigation")
    return first, original, draft


def select_with_arrow(app, label, key):
    node = wait_for(app, label, pyatspi.ROLE_COMBO_BOX)
    if not node.queryComponent().grabFocus():
        raise RuntimeError(f"Cannot focus {label}")
    # WebKit may acknowledge grabFocus before the X11 key target changes.
    deadline = time.monotonic() + 5
    while not node.getState().contains(pyatspi.STATE_FOCUSED):
        if time.monotonic() > deadline:
            raise TimeoutError(f"Focus did not reach {label}")
        time.sleep(0.05)
    press_key(key)


def check_appearance(app, env):
    click(app, "App Settings")
    wait_for(app, "Appearance Dark", pyatspi.ROLE_COMBO_BOX)
    prefs, = Path(env["XDG_DATA_HOME"]).glob("*/preferences.json")

    def expect(appearance, tone, glass):
        deadline = time.monotonic() + 5
        while time.monotonic() < deadline:
            saved = json.loads(prefs.read_text())
            if (saved["appearance"], saved["tone"], saved["glass"]) == (appearance, tone, glass):
                return
            time.sleep(0.1)
        actual = (saved["appearance"], saved["tone"], saved["glass"])
        raise TimeoutError(f"Expected {(appearance, tone, glass)}, saved {actual}")

    expect("dark", "Midnight", False)
    select_with_arrow(app, "Workspace tone Midnight", 0xff54)
    expect("dark", "Ink", False)
    glass = wait_for(app, "Liquid Glass", pyatspi.ROLE_TOGGLE_BUTTON)
    if not glass.queryAction().doAction(0):
        raise RuntimeError("Cannot enable Liquid Glass")
    expect("dark", "Ink", True)
    select_with_arrow(app, "Appearance Dark", 0xff54)
    expect("light", "Ink", True)
    wait_for(app, "Appearance Light", pyatspi.ROLE_COMBO_BOX)
    if pyatspi.findDescendant(pyatspi.Registry.getDesktop(0),
                              lambda n: (n.name or "").startswith("Workspace tone")):
        raise RuntimeError("Dark tone is still selectable in the light theme")
    select_with_arrow(app, "Appearance Light", 0xff52)
    wait_for(app, "Workspace tone Ink", pyatspi.ROLE_COMBO_BOX)
    expect("dark", "Ink", True)
    print("Verified Linux defaults, Liquid Glass and dark tone retention across theme changes")


def check_profile_import(args, env):
    """Import an Electron profile, restart on the copy, then switch back."""
    name = "affinity-script-manager"
    source = Path(env["XDG_CONFIG_HOME"]) / name
    (source / "MyScripts").mkdir(parents=True)
    config = {
        "language": "en", "editorIndentStyle": "tabs", "editorTabSize": 4,
        "sidebarCollapsed": True, "favoriteLocalScripts": ["Migrated.js"],
        "favoriteCommunityScripts": ["Remote"], "watchedFolders": [str(source / "Offline")],
        "repositories": [
            "https://raw.githubusercontent.com/JiriKrblich/Affinity-Community-Scripts/refs/heads/main/registry.json",
            "https://example.invalid/registry.json",
        ],
    }
    original = json.dumps(config).encode()
    (source / "config.json").write_bytes(original)
    script = source / "MyScripts/Migrated.js"
    script.write_bytes(b"// original\r\n")
    (source / "docs_versions").mkdir(exist_ok=True)
    (source / "docs_versions/1.json").write_bytes(b"{}")
    (source / "sdk_docs_snapshot.json").write_bytes(b'{"topics":[]}')

    # A fresh upgrade must discover this library without opening Settings.
    # Keep the existing native workspace below for the manual switch test.
    fresh = Path(env["XDG_DATA_HOME"]) / "first-upgrade"
    upgrade = dict(env, XDG_DATA_HOME=str(fresh))
    for launch in range(2):
        app = subprocess.Popen(args, env=upgrade, start_new_session=True)
        try:
            wait_for(app, "Migrated", pyatspi.ROLE_HEADING)
            pointer, = fresh.glob("*/active-profile.json")
            if json.loads(pointer.read_text()) != name:
                raise RuntimeError("Wrong automatic upgrade profile")
            copy, = pointer.parent.glob("import-*/MyScripts/Migrated.js")
            settings = json.loads((copy.parents[1] / "config.json").read_text())
            if settings["watchedFolders"] != config["watchedFolders"]:
                raise RuntimeError("Automatic upgrade lost a watched folder")
            if copy.read_bytes() != (b"// updated" if launch else script.read_bytes()):
                raise RuntimeError("Unexpected automatic import content")
        finally:
            stop(app)
        if not launch:
            copy.write_bytes(b"// updated")
    if script.read_bytes() != b"// original\r\n" or (source / "Offline").exists():
        raise RuntimeError("Automatic import changed the original library")
    print("Automatic upgrade restored scripts and folders, keeping edits across restart")

    def switch_to(app, target, key):
        click(app, "App Settings")
        click(app, "Script folders")
        select_with_arrow(app, "Profiles", key)
        click(app, "Switch")
        click(app, "OK")
        deadline = time.monotonic() + 10
        while time.monotonic() < deadline:
            if pointer.exists() and json.loads(pointer.read_text()) == target:
                wait_for(app, "Affinity · Disconnected", pyatspi.ROLE_PUSH_BUTTON)
                return
            time.sleep(0.1)
        raise TimeoutError(f"Failed to activate {target}")

    app = subprocess.Popen(args, env=env, start_new_session=True)
    try:
        wait_for(app, "Affinity · Disconnected", pyatspi.ROLE_PUSH_BUTTON)
        prefs, = Path(env["XDG_DATA_HOME"]).glob("*/preferences.json")
        native = prefs.read_bytes()
        pointer = prefs.parent / "active-profile.json"
        switch_to(app, name, 0xff54)
        wait_for(app, "Migrated", pyatspi.ROLE_HEADING)
        copy, = prefs.parent.glob("import-*/migration-v1.json")
        imported = copy.parent
        settings = json.loads((imported / "preferences.json").read_text())
        data = json.loads((imported / "config.json").read_text())
        if not (settings["tabs"] and settings["tabSize"] == 4 and settings["collapsed"]
                and set(data["favoriteScripts"]) == {"migrated", "remote"}
                and data["watchedFolders"] == config["watchedFolders"]
                and data["repositories"] == config["repositories"]):
            raise RuntimeError("Missing imported settings")
        for path in ["MyScripts/Migrated.js", "docs_versions/1.json", "sdk_docs_snapshot.json"]:
            if (source / path).read_bytes() != (imported / path).read_bytes():
                raise RuntimeError(f"Changed bytes in {path}")
        if (imported / "config.electron.json").read_bytes() != original:
            raise RuntimeError("Incorrect configuration backup")
    finally:
        stop(app)
    script.write_bytes(b"// changed after migration")
    app = subprocess.Popen(args, env=env, start_new_session=True)
    try:
        wait_for(app, "Migrated", pyatspi.ROLE_HEADING)
        # Simulate another instance choosing the next startup profile. The
        # active window must still load and edit the imported workspace.
        pointer.write_text(json.dumps("Tauri"))
        click(app, "Toggle sidebar")
        deadline = time.monotonic() + 5
        while json.loads((imported / "preferences.json").read_text())["collapsed"]:
            if time.monotonic() > deadline:
                raise TimeoutError("Running instance lost its selected profile")
            time.sleep(0.1)
        if prefs.read_bytes() != native or json.loads(pointer.read_text()) != "Tauri":
            raise RuntimeError("Running instance modified the other profile or startup choice")
        click(app, "Code Editor")
        expect_buffer(app, "Migrated.js", "// original\n")
        print("Kept editor and settings on the open profile after another startup choice")
        pointer.write_text(json.dumps(name))
        switch_to(app, "Tauri", 0xff52)
        wait_for(app, "000-start", pyatspi.ROLE_HEADING)
        if (prefs.read_bytes() != native or (source / "config.json").read_bytes() != original
                or (imported / "MyScripts/Migrated.js").read_bytes() != b"// original\r\n"
                or (source / "Offline").exists()):
            raise RuntimeError("Switching profiles changed an existing workspace")
        print("Imported Electron preferences, library and documentation, restarted and returned to Tauri")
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
        toggle = wait_for(app, "Toggle sidebar", pyatspi.ROLE_PUSH_BUTTON)
        first = wait_for(app, "My Scripts", pyatspi.ROLE_PUSH_BUTTON, contains=True)
        header = toggle.queryComponent().getExtents(pyatspi.DESKTOP_COORDS)
        row = first.queryComponent().getExtents(pyatspi.DESKTOP_COORDS)
        gap = row.y - (header.y + header.height)
        if not 0 <= gap <= header.height:
            raise RuntimeError(f"Unexpected gap below the sidebar toggle: {gap}px")
        print(f"First navigation item follows the library header by {gap}px")
        if os.environ.get("ASM_TEST_CATALOG") == "1":
            check_live_catalog(app)
        if mount:
            mounts = Path("/proc/self/mountinfo").read_text().splitlines()
            if not any(".mount_" in row and " - fuse" in row and binary.name.replace(" ", r"\040") in row
                       for row in mounts):
                raise RuntimeError("Expected an active FUSE mount for the AppImage")
        if os.environ.get("ASM_TEST_DROP") == "1":
            check_file_drop(app, home, env)
            check_offline_filters(app)
            click(app, "Affinity isn't connected — open Affinity Status to check the connection.")
            wait_for(app, "MCP connection", pyatspi.ROLE_HEADING)
            print("Opened Affinity Status from the offline library warning")
        editor = wait_for(app, "Code Editor", pyatspi.ROLE_PUSH_BUTTON)
        if not editor.queryAction().doAction(0):
            raise RuntimeError("Could not activate Code Editor")
        draft = check_editor_buffer(app, env) if os.environ.get("ASM_TEST_DROP") == "1" else None
        area = wait_for(app, "JavaScript", pyatspi.ROLE_ENTRY, pyatspi.ROLE_TEXT)
        if not area.getState().contains(pyatspi.STATE_EDITABLE):
            raise RuntimeError("Editor is not editable")
        print(f"{binary.name} reported disconnected and opened an editable WebKit code editor")
        if os.environ.get("ASM_TEST_RECONNECT") == "1":
            status = wait_for(app, "Affinity Status", pyatspi.ROLE_PUSH_BUTTON)
            if not status.queryAction().doAction(0):
                raise RuntimeError("Cannot open Affinity Status")
            wait_for(app, "MCP connection", pyatspi.ROLE_HEADING)
            reconnect(app, draft)
            print("Reconnected to the private MCP fixture and verified permission scope")
        if os.environ.get("ASM_TEST_DROP") == "1":
            check_appearance(app, env)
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
        check_profile_import(args, env)
