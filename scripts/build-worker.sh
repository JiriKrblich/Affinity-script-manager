set -euo pipefail
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir"
tar -xf -
host=$(rustc -vV | sed -n "s/^host: //p")
case "$1:$host" in
  macOS:*-apple-darwin) platform=apple-darwin; pattern="dmg/*.dmg" ;;
  Windows:*-pc-windows-msvc) platform=pc-windows-msvc; pattern="nsis/*.exe" ;;
  Linux:*-unknown-linux-gnu) platform=unknown-linux-gnu; pattern="appimage/*.AppImage" ;;
  *) echo "Unexpected host $host for $1" >&2; exit 1 ;;
esac
case "$2" in
  arm64) cpu=aarch64 ;;
  x64) cpu=x86_64 ;;
  universal) cpu=universal ;;
esac
unset CARGO_TARGET_DIR
bash build.sh "$2" >&2
shopt -s nullglob
files=(target/"$cpu-$platform"/release/bundle/$pattern)
[[ ${#files[@]} == 1 && -s "${files[0]}" ]] || { echo "Expected one $pattern" >&2; exit 1; }
cat "${files[0]}"
