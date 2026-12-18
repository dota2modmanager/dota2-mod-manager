#!/bin/bash
# restart.sh: after a Rust change. Close the live window, build, open it again on the map.
here="$(cd "$(dirname "$0")" && pwd)"
dir="${MM_MAP_LIVE:-$here/../../../target/live-map}"
[ -f "$dir/pid" ] && { taskkill //PID "$(cat "$dir/pid")" //F >/dev/null 2>&1 || kill "$(cat "$dir/pid")" 2>/dev/null; }
bash "$here/build.sh" || exit 1
python "$here/start.py" && python "$here/drive.py" "$dir/restart" <<'STEPS'
time.sleep(3); click(447,23); time.sleep(1.5); wheel(700,500,12); time.sleep(1); click(540,200); time.sleep(8); snap("map")
STEPS
