# start.py: open the jailed window (profile "live") in the 3D map's live mode and leave it open.
import os, subprocess, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from common import GPUI, SANDBOX, MAP_DIR, SHADERS

exe = GPUI / "target" / "live" / ("mm-gpui.exe" if os.name == "nt" else "mm-gpui")
env = dict(os.environ, MM_GPUI_USER_DATA=str(SANDBOX / "userdata"), MM_TELEMETRY_URL="http://127.0.0.1:9",
           MM_REPORT_URL="http://127.0.0.1:9", RUST_LOG="warn,mm_gpui=info", MM_MAP_LIVE=str(MAP_DIR),
           MM_MAP_SHADERS=str(SHADERS))
log = open(MAP_DIR / "app.log", "wb")
flags = subprocess.DETACHED_PROCESS | subprocess.CREATE_NEW_PROCESS_GROUP if os.name == "nt" else 0
p = subprocess.Popen([str(exe), f"--write-jail={SANDBOX}"], env=env, stdout=log, stderr=log, cwd=SANDBOX, creationflags=flags)
(MAP_DIR / "pid").write_text(str(p.pid))
print("pid", p.pid)
