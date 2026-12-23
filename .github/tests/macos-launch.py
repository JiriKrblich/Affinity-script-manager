"""Launch a temporary installed copy and check writes from the mounted WebView."""
import fcntl
import json
import os
from pathlib import Path
import subprocess
import sys
import time
import tempfile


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
        if stage == "before":
            config = old / "config.json"
            values = json.loads(config.read_text())
            values["watchedFolders"] = [str(home / "Offline")]
            config.write_text(json.dumps(values))
        print(f"Verified Electron startup {stage} replacement")
        return

    if stage not in ("arm64", "x86_64"):
        raise RuntimeError("Unexpected architecture")
    command = ["/usr/bin/arch", "-" + stage, str(app / "Contents/MacOS/affinity-script-manager")]
    if native.exists():
        raise RuntimeError("Expected an unused Tauri profile")
    if not old.exists():
        prefs = native / "preferences.json"
        library = native / "MyScripts"
        launch(command, home, lambda: prefs.is_file() and library.is_dir())
        values = json.loads(prefs.read_text())
        if values["appearance"] != "dark" or values["glass"] is not True:
            raise RuntimeError("Incorrect macOS defaults")
        print(f"Verified installed {stage} WebView settings and library initialization")

        # Also exercise a first upgrade on CI without a previous .app.
        # Keep the new profile separate from the clean-install check.
        home = Path(tempfile.mkdtemp(prefix="launch.", dir=app.parent))
        support = home / "Library/Application Support"
        old = support / old.name
        native = support / native.name
        sample = old / "MyScripts/Example.js"
        sample.parent.mkdir(parents=True)
        sample.write_bytes(original)
        (old / "config.json").write_text(json.dumps({"watchedFolders": [str(home / "Offline")]}))

    config = (old / "config.json").read_bytes()
    pointer = native / "active-profile.json"
    launch(command, home, pointer.is_file)
    if json.loads(pointer.read_text()) != old.name:
        raise RuntimeError("Electron profile not selected on upgrade")
    imported = native / "import-1"
    if ((imported / "MyScripts/Example.js").read_bytes() != original
            or (imported / "config.electron.json").read_bytes() != config
            or sample.read_bytes() != original
            or (old / "config.json").read_bytes() != config):
        raise RuntimeError("Upgrade changed the library or configuration")
    migrated = json.loads((imported / "config.json").read_text())
    if migrated["watchedFolders"] != [str(home / "Offline")] or (home / "Offline").exists():
        raise RuntimeError("Missing watched folder was lost or created")
    print(f"Verified automatic {stage} upgrade and preservation of the Electron profile")

    # A community-only user has preferences but no script directories.
    with tempfile.TemporaryDirectory(prefix="launch.", dir=app.parent) as temp:
        home = Path(temp)
        support = home / "Library/Application Support"
        old = support / old.name
        native = support / native.name
        old.mkdir(parents=True)
        packaged = support / "Script Manager for Affinity"
        packaged.mkdir()
        (packaged / "config.json").write_text('{"language":"de"}')
        fixture = Path(__file__).resolve().parents[2] / "core/tests/fixtures/profile.json"
        original_config = fixture.read_bytes()
        (old / "config.json").write_bytes(original_config)
        pointer = native / "active-profile.json"
        launch(command, home, pointer.is_file)
        if json.loads(pointer.read_text()) != old.name:
            raise RuntimeError("Default settings masked community favorites")
        imported = native / "import-1"
        config = json.loads((imported / "config.json").read_text())
        prefs = json.loads((imported / "preferences.json").read_text())
        expected = {"language": "cs", "tabs": True, "tabSize": 4, "collapsed": True}
        if (config["favoriteScripts"] != ["grid"]
                or "https://example.invalid/registry.json" not in config["repositories"]
                or any(prefs[key] != value for key, value in expected.items())
                or (old / "config.json").read_bytes() != original_config):
            raise RuntimeError("Community-only upgrade lost settings or changed its source")
        print(f"Verified {stage} favorites and settings without a local library")


if __name__ == "__main__":
    main()
