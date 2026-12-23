#!/usr/bin/env bash
# Renders UI scenes headless to ui-scenes/<scene>.png and .json (element tree).
# Usage: scripts/render-scenes.sh [scene...]   (default: every scene)
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --features ui-check --bin manox
manox=target/debug/manox
mkdir -p ui-scenes
if [ $# -eq 0 ]; then
  rm -f ui-scenes/*.png ui-scenes/*.json
  set -- $("$manox" --list-scenes | tr -d '\r')
fi
render() {
  "$manox" --scene "$1" --scale 2 --snap "ui-scenes/$1.png" --tree "ui-scenes/$1.json"
}
for scene in "$@"; do
  # On GitHub's Intel runners Rune's software renderer rarely crashes with an access violation
  # (docs/LOG.md, 2026-12-23). Only that gets a second try; any other error, or a second crash, fails.
  status=0
  render "$scene" || status=$?
  if [ "$status" -eq 139 ]; then
    echo "::warning::$scene crashed while rendering, trying once more"
    render "$scene"
  elif [ "$status" -ne 0 ]; then
    exit "$status"
  fi
  test -s "ui-scenes/$scene.png" && test -s "ui-scenes/$scene.json"
  echo "$scene"
done
