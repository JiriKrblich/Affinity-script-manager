"""Exercise the native or packaged WebKit view inside a private Xvfb and D-Bus session."""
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
    finally:
        try:
            os.killpg(app.pid, signal.SIGTERM)
        except ProcessLookupError:
            pass
        app.wait(timeout=10)
