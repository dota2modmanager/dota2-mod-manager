# look.py <out.png> <game_x> <game_y> [distance=1200]: a clean reference shot of one map point.
# No fog of war darkening, no HUD/health bars/cursor, creeps stopped. Atmospheric fog stays (ours draws it too).
import sys, subprocess, os
out, gx, gy = sys.argv[1], sys.argv[2], sys.argv[3]
dist = sys.argv[4] if len(sys.argv) > 4 else "1200"
here = os.path.dirname(os.path.abspath(__file__))
# day held, everyone's vision: the frame must match ours (light 1), not the game's hour
clean = ["dota_all_vision 1", "dota_daynightcycle_pause 1", "fow_client_visibility 1", "dota_hud_hide_mainhud 1", "dota_hud_hide_minimap 1", "dota_hud_hide_topbar 1",
         "dota_hud_healthbars 0", "dota_hide_cursor 1", "dota_creeps_no_spawning 1", "dota_camera_lock 0",
         f"dota_camera_distance {dist}", f"dota_camera_set_lookatpos {gx} {gy}"]
shoot = lambda *more: subprocess.run([sys.executable, os.path.join(here, "shot.py"), out, *clean, *more]).returncode
code = shoot()
# a game just started is at night: blue well over red (day ~0.95, night ~1.7). Turn the day on once.
from PIL import Image, ImageStat
r, g, b = ImageStat.Stat(Image.open(out).convert("RGB")).mean
if code == 0 and b > 1.3 * r:
    subprocess.run([sys.executable, os.path.join(here, "vc.py"), "--wait", "4", "dota_daynightcycle_toggle"], stdout=subprocess.DEVNULL)
    code = shoot()
sys.exit(code)
