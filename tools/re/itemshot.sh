#!/usr/bin/env bash
# itemshot.sh <item def id> [name] [wait s]: the game's own item page (3D preview of the hero in that item,
# no ownership needed) opened by panorama_dispatch_event in a running Dota (probe.mjs start), saved as
# ref/item_<name>.png, then closed with Escape.
N=C:/Users/user/Tools/node-v24.22.3-win-x64/node.exe
cd /c/Users/user/Tools/re
id=$1; name=${2:-$1}; wait=${3:-9}
$N probe.mjs cmd "panorama_dispatch_event \"DOTAShowItemDefPage($id)\"" >/dev/null
sleep "$wait"
$N probe.mjs shot "ref/item_$name.png" >/dev/null
$N probe.mjs key esc >/dev/null; sleep 1.5
echo "ref/item_$name.png"
