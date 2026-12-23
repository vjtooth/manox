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
for scene in "$@"; do
  "$manox" --scene "$scene" --scale 2 --snap "ui-scenes/$scene.png" --tree "ui-scenes/$scene.json"
  test -s "ui-scenes/$scene.png" && test -s "ui-scenes/$scene.json"
  echo "$scene"
done
