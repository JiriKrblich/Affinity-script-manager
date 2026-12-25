"""Package the signed Tauri app with a compact Finder icon layout."""
import json
import plistlib
import sys
from pathlib import Path

from dmgbuild import build_dmg

bundle = Path(sys.argv[1]).resolve()
arch = sys.argv[2]
tauri = Path(__file__).resolve().parents[1] / "src-tauri"
config = json.loads((tauri / "tauri.conf.json").read_text())
layout = config["bundle"]["macOS"]["dmg"]
size = layout["windowSize"]
app = bundle / "macos" / (config["productName"] + ".app")


def position(key):
    point = layout[key]
    return point["x"], point["y"]


with (app / "Contents/Info.plist").open("rb") as source:
    version = plistlib.load(source)["CFBundleShortVersionString"]
image = bundle / "dmg" / f"{app.stem}_{version}_{arch}.dmg"
image.parent.mkdir(exist_ok=True)
build_dmg(str(image), app.stem, settings={
    "format": "UDZO",
    "icon": str(app / "Contents/Resources/icon.icns"),
    "files": [str(app)],
    "symlinks": {"Applications": "/Applications"},
    "background": str((tauri / layout["background"]).resolve()),
    "window_rect": ((200, 150), (size["width"], size["height"])),
    "icon_size": 90,
    "icon_locations": {
        app.name: position("appPosition"),
        "Applications": position("applicationFolderPosition"),
    },
})
print(image)
