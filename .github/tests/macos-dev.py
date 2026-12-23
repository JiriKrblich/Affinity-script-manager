"""Verify the documented development launch reaches the Rust library commands."""
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import time
import uuid


def check_startup():
    if sys.platform != "darwin":
        raise RuntimeError("This test checks the macOS profile path and defaults")
    identifier = f"com.jirikrblich.affinityscriptmanager.launch{uuid.uuid4().hex}"
    profile = Path.home() / "Library/Application Support" / identifier
    if profile.exists():
        raise RuntimeError("Test requires a fresh profile")
    with tempfile.TemporaryDirectory() as temp:
        config = Path(temp) / "check.json"
        config.write_text(json.dumps({
            "identifier": identifier,
            "app": {"windows": [{"visible": False, "title": "ASM launch check"}]},
        }))
        process = subprocess.Popen(
            ["cargo", "tauri", "dev", "--no-watch", "--no-dev-server", "--config", str(config)],
            start_new_session=True,
        )
        try:
            # A running process alone can still be a blank WebView. Both files
            # depend on requests from the mounted Rust/WASM application.
            deadline = time.monotonic() + 600
            while time.monotonic() < deadline:
                if process.poll() is not None:
                    raise RuntimeError(f"Development app exited early ({process.returncode})")
                preferences = profile / "preferences.json"
                if preferences.is_file() and (profile / "MyScripts").is_dir():
                    values = json.loads(preferences.read_text())
                    if values["appearance"] != "dark" or values["glass"] is not True:
                        raise RuntimeError("Unexpected macOS appearance defaults")
                    print("Verified development WebView startup and profile initialization")
                    return
                time.sleep(0.5)
            raise TimeoutError("The development WebView did not initialize the library")
        finally:
            if process.poll() is None:
                os.killpg(process.pid, signal.SIGTERM)
                process.wait(timeout=10)


if __name__ == "__main__":
    check_startup()
