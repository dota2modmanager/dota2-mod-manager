# Take a game screenshot by console command and convert the newest .tga to png.
#   python shot.py <out.png> [cmds before the shot...]
import sys, os, glob, time, subprocess
from PIL import Image
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from common import GAME
G = str(GAME / "dota" / "screenshots")
out, pre = sys.argv[1], sys.argv[2:]
before = set(glob.glob(os.path.join(G, "*.tga")))
here = os.path.dirname(os.path.abspath(__file__))
subprocess.run([sys.executable, os.path.join(here, "vc.py"), "--wait", "1.5", *pre], check=False)
subprocess.run([sys.executable, os.path.join(here, "vc.py"), "--wait", "1.5", "screenshot"], check=False, stdout=subprocess.DEVNULL)
end = time.time() + 10
while time.time() < end:
    new = set(glob.glob(os.path.join(G, "*.tga"))) - before
    if new:
        f = max(new, key=os.path.getmtime); time.sleep(0.4)
        Image.open(f).convert("RGB").save(out); os.remove(f); print(out); break
    time.sleep(0.2)
else:
    print("no screenshot"); sys.exit(1)
