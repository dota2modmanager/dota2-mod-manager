#!/bin/bash
# ours.sh <name> <game_x> <game_y> [zoom] [mm-render flags...]: our CLI's frame of the same game point
# as look.py, into $MM_DOTA_LIVE/ours/<name>.png (default target/live-dota). It draws the newest
# world-*.glb of the sandbox's cache (the window's map export); SH=<dir> takes the shaders from there.
# Flags go on to `mm-render map`: --hide <word>, --pick x,y, --light, ...
cd "$(dirname "$0")/../../.."
SANDBOX="${MM_SANDBOX:-../sandbox/gpuigame}"
GAME="${MM_TEST_GAME:-C:/Program Files (x86)/Steam/steamapps/common/dota 2 beta/game}"
OUT="${MM_DOTA_LIVE:-target/live-dota}/ours"; mkdir -p "$OUT"
G=$(ls -t "$SANDBOX"/userdata/models3d/*/map/world-*.glb | head -1)
N=$(awk "BEGIN{print $3*0.0254}"); E=$(awk "BEGIN{print $2*0.0254}")
MM_MAP_SHADERS=${SH:-crates/mm-render/src/shaders} ./target/live/mm-render map "$G" "$OUT/$1.png" --game "$GAME" \
  --at "$N,$E" --size 960x540 --zoom "${4:-0.3}" "${@:5}" 2>&1 | grep -v "^opened\|^a frame"
