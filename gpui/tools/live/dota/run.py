"""One check in Dota out of sight: starts it on a hidden desktop, runs your steps, always closes it.

  python tools/live/dota/run.py <prefix> < steps.py

The steps are Python, run once the menu takes commands. They have:
  vc("cmd", ..., wait=1.5)    console commands; answers what the game printed
  match()                     a local match with cheats, the camera on the middle of the map
  unit("npc_dota_hero_axe")   that unit alone in the middle, the last one gone
  shot("name", "cmd", ...)    commands, then <prefix>-name.png
  until("text", seconds)      waits for the text in the game's log
Example:
  match()
  unit("npc_dota_hero_mars")
  shot("mars")

Steam must be running. MM_TEST_GAME names the game folder: give it a sandbox copy with your mods."""
import os, socket, subprocess, sys, time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
from common import GAME, DOTA_DIR
from hidden import Hidden

# A hidden desktop shows no window, so the engine takes its own for covered and stops drawing at the
# first frame it presents. It draws on when it presents none, and `screenshot` reads the frame anyway.
FLAGS = """-tools -vconsole -novid -nosound -condebug -insecure -windowed -noborder -w 1280 -h 720
+engine_no_focus_sleep 0 +r_always_render_all_windows 1 +r_force_no_present 1""".split()
if len(sys.argv) < 2:
    sys.exit(__doc__)
prefix, extra, began = os.path.abspath(sys.argv[1]), sys.argv[2:], time.time()
shown = None
steps, log = sys.stdin.read(), GAME / "dota" / "console.log"


def port_open():
    try:
        socket.create_connection(("127.0.0.1", 29000), 1).close()
        return True
    except OSError:
        return False


def tool(name, *args):
    return subprocess.run([sys.executable, str(HERE / name), *args], capture_output=True, text=True, encoding="utf8", errors="replace").stdout


def vc(*commands, wait=1.5):
    return tool("vc.py", "--wait", str(wait), *commands)


def until(text, seconds):
    end = time.time() + seconds
    while time.time() < end:
        if log.exists() and log.stat().st_mtime >= began and text in log.read_text("utf8", "replace"):
            return True
        if game.wait(0.3) is not None:
            raise SystemExit("Dota closed by itself")
    raise SystemExit(f"not in the log after {seconds} s: {text}")


def match():
    vc("sv_cheats 1", "map dota")
    until("GAMERULES_STATE_HERO_SELECTION", 60)
    vc("jointeam good", "dota_select_hero npc_dota_hero_axe", "dota_dev forcegamestart", wait=3)
    vc("dota_creeps_no_spawning 1", "dota_kill_creeps", "dota_all_vision 1", "dota_camera_distance 600")


def unit(name):
    global shown
    vc(*([f"ent_fire {shown} kill"] if shown else []), f"dota_create_unit {name}", wait=3)
    shown = name


def shot(name, *commands):
    out = Path(f"{prefix}-{name}.png")
    out.unlink(missing_ok=True)
    tool("shot.py", str(out), *commands)
    print(out if out.exists() else f"no screenshot: {name}", flush=True)


if port_open():
    sys.exit("Dota with -vconsole already runs: close it first")
os.environ.update(SteamAppId="570", SteamGameId="570")
exe = GAME / "bin" / "win64" / "dota2.exe"
game = Hidden([exe, *FLAGS, *extra], exe.parent)
(DOTA_DIR / "pid").write_text(str(game.p.pid))
try:
    until("Host activate: Idle", 90)  # commands sent before it are lost
    exec(steps)
finally:
    if game.wait(0) is None:
        vc("quit", wait=1)
        if game.wait(10) is None:
            game.kill()
    print("closed after %.0f s" % (time.time() - began))
