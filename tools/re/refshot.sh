#!/usr/bin/env bash
# refshot.sh <search text> <name>: open that hero's loadout in a running Dota and save ref/<name>_loadout.png
N=C:/Users/user/Tools/node-v24.22.3-win-x64/node.exe; PY=C:/Users/user/AppData/Local/Programs/Python/Python312/python.exe
cd /c/Users/user/Tools/re; T=ref/_grid.png
$N probe.mjs click 470 30 >/dev/null; sleep 2.5
powershell -NoProfile -ExecutionPolicy Bypass -File type.ps1 -Text "$1" >/dev/null; sleep 1.2
$N probe.mjs shot $T >/dev/null
xy=$($PY findtile.py $T) || { echo "no tile for $1"; exit 1; }
$N probe.mjs click $xy >/dev/null; sleep 6
$N probe.mjs shot "ref/$2_loadout.png"; rm -f $T; echo "ref/$2_loadout.png"
