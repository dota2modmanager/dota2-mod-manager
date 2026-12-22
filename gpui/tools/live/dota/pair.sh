#!/bin/bash
# pair.sh <name> <game_x> <game_y> [mm-render flags...]: the game and ours of one point with the same
# camera, side by side in $MM_DOTA_LIVE/pair/<name>.png (game left).
# The one camera both share: the player's, distance 1200 at the game's fov, which is our zoom 0.5.
# Nearer or farther does not match: our other zooms change the fov too (map.rs fov_at), the game's
# dota_camera_distance does not. The game must be in the day (look.py holds it there).
here="$(cd "$(dirname "$0")" && pwd)"
LIVE="${MM_DOTA_LIVE:-$here/../../../target/live-dota}"; mkdir -p "$LIVE/ref" "$LIVE/pair"
python "$here/look.py" "$LIVE/ref/$1.png" "$2" "$3" 1200 >/dev/null || exit 1
MM_DOTA_LIVE="$LIVE" bash "$here/ours.sh" "$1" "$2" "$3" 0.5 --light 1 "${@:4}" >/dev/null || exit 1
python "$here/../sheet.py" "$LIVE/pair/$1.png" "$LIVE/ref/$1.png" "$LIVE/ours/$1.png" --cols 2 --w 960
