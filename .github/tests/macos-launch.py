"""Launch a temporary installed copy and check writes from the mounted WebView."""
import fcntl
import json
import os
from pathlib import Path
import subprocess
import sys
import time


def launch(command, home, ready):
    env = dict(os.environ, HOME=str(home), CFFIXED_USER_HOME=str(home))
    process = subprocess.Popen(command, env=env, cwd=home, start_new_session=True)
    try:
        until = time.monotonic() + 45
        while time.monotonic() < until:
            if process.poll() is not None:
                raise RuntimeError(f"Exited before startup ({process.returncode})")
            if ready():
                return
            time.sleep(0.1)
        raise TimeoutError(f"Startup did not initialize the temporary profile for {command[0]}")
    finally:
        if process.poll() is None:
            process.terminate()
            try:
                process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait(timeout=5)


def locked(path):
    if not path.is_file():
        return False
    with path.open("rb") as handle:
        try:
            fcntl.lockf(handle, fcntl.LOCK_SH | fcntl.LOCK_NB)
        except BlockingIOError:
            return True
    return False


def main():
    app, home = [Path(arg).resolve(strict=True) for arg in sys.argv[1:3]]
    if sys.platform != "darwin" or home.parent != app.parent or not home.name.startswith("launch."):
        raise RuntimeError("Expected a disposable home beside the temporary app")
    stage = sys.argv[3]
    support = home / "Library/Application Support"
    old = support / "affinity-script-manager"
    native = support / "com.example.affinityscriptmanager"
    sample = old / "MyScripts/Example.js"
    original = b"// isolated migration fixture\r\n"
    if stage in ("before", "after"):
        lock = old / "Local Storage/leveldb/LOCK"
        command = [str(app / "Contents/MacOS/Script Manager for Affinity"), f"--user-data-dir={old}"]
        launch(command, home, lambda: (old / "config.json").is_file()
               and sample.parent.is_dir() and locked(lock))
        if stage == "before":
            with sample.open("xb") as file:
                file.write(original)
        deadline = time.monotonic() + 5
        while locked(lock) and time.monotonic() < deadline:
            time.sleep(0.1)
        if sample.read_bytes() != original or locked(lock):
            raise RuntimeError("Legacy script changed or Chromium still holds the profile")
        print(f"Verified Electron startup {stage} replacement")
        return

    if stage not in ("arm64", "x86_64"):
        raise RuntimeError("Unexpected architecture")
    command = ["/usr/bin/arch", "-" + stage, str(app / "Contents/MacOS/affinity-script-manager")]
    prefs = native / "preferences.json"
    library = native / "MyScripts"
    if native.exists():
        raise RuntimeError("Expected an unused Tauri profile")
    launch(command, home, lambda: prefs.is_file() and library.is_dir())
    values = json.loads(prefs.read_text())
    if values["appearance"] != "dark" or values["glass"] is not True:
        raise RuntimeError("Incorrect macOS defaults")
    if old.exists() and sample.read_bytes() != original:
        raise RuntimeError("Preview changed the Electron library")
    print(f"Verified installed {stage} WebView settings and library initialization")


if __name__ == "__main__":
    main()
