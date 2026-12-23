# launch.py [flags]: (run.py does this out of sight) start dota2.exe directly (Steam must run), detached, its pid kept for win.py. E.g.
#   python launch.py -tools -vconsole -novid -nosound -condebug -windowed -noborder -w 960 -h 540 -insecure
# -tools -vconsole opens VConsole2 on TCP 127.0.0.1:29000 (vc.py). -insecure turns VAC off: tests only.
import os, subprocess, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from common import GAME, DOTA_DIR
exe = GAME / "bin" / "win64" / "dota2.exe"
env = dict(os.environ, SteamAppId="570", SteamGameId="570")
p = subprocess.Popen([str(exe), *sys.argv[1:]], cwd=exe.parent, env=env, creationflags=0x00000008 | 0x00000200,
                     stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
(DOTA_DIR / "pid").write_text(str(p.pid))
print(p.pid)
