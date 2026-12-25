# Prefer the project's isolated environment, then check the active Python.
dmg_python() {
  local python
  for python in "${CARGO_TARGET_DIR:-target}/dmg-env/bin/python" python3; do
    if "$python" -c 'import sys; from dmgbuild import build_dmg; sys.exit(sys.version_info < (3, 11))' 2>/dev/null; then
      printf '%s\n' "$python"
      return 0
    fi
  done
  return 1
}
