# look.py <out.png> <game_x> <game_y> [distance=1200]: a clean reference shot of one map point.
# No fog of war darkening, no HUD/health bars/cursor, creeps stopped. Atmospheric fog stays (ours draws it too).
import sys, subprocess, os
out, gx, gy = sys.argv[1], sys.argv[2], sys.argv[3]
dist = sys.argv[4] if len(sys.argv) > 4 else "1200"
here = os.path.dirname(os.path.abspath(__file__))
clean = ["fow_client_visibility 1", "dota_hud_hide_mainhud 1", "dota_hud_hide_minimap 1", "dota_hud_hide_topbar 1",
         "dota_hud_healthbars 0", "dota_hide_cursor 1", "dota_creeps_no_spawning 1", "dota_camera_lock 0",
         f"dota_camera_distance {dist}", f"dota_camera_set_lookatpos {gx} {gy}"]
sys.exit(subprocess.run([sys.executable, os.path.join(here, "shot.py"), out, *clean]).returncode)
