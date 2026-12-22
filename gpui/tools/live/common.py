# Paths the live tools share. Override any of them with the environment variable named here.
import os
from pathlib import Path

GPUI = Path(__file__).resolve().parents[2]                     # the gpui folder (Cargo workspace)
GAME = Path(os.environ.get("MM_TEST_GAME", r"C:\Program Files (x86)\Steam\steamapps\common\dota 2 beta\game"))
SANDBOX = Path(os.environ.get("MM_SANDBOX", GPUI.parent / "sandbox" / "gpuigame"))  # userdata + jailed game copy
MAP_DIR = Path(os.environ.get("MM_MAP_LIVE", GPUI / "target" / "live-map"))         # picks, pid, log of the window
DOTA_DIR = Path(os.environ.get("MM_DOTA_LIVE", GPUI / "target" / "live-dota"))     # pid, ref/ and ours/ shots
SHADERS = GPUI / "crates" / "mm-render" / "src" / "shaders"
for d in (MAP_DIR, DOTA_DIR):
    d.mkdir(parents=True, exist_ok=True)
