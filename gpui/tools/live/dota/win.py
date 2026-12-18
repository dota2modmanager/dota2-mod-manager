# Move/resize the Dota window without touching focus.  python win.py <x> <y> [w h]   (e.g. -3000 0 = off screen)
import ctypes, os, sys
from ctypes import wintypes
u = ctypes.windll.user32
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from common import DOTA_DIR
pid = int((DOTA_DIR / "pid").read_text())
found = []
@ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
def cb(h, _):
    p = wintypes.DWORD(); u.GetWindowThreadProcessId(h, ctypes.byref(p))
    if p.value == pid and u.IsWindowVisible(h):
        r = wintypes.RECT(); u.GetWindowRect(h, ctypes.byref(r)); found.append((h, r.right - r.left, r.bottom - r.top))
    return True
u.EnumWindows(cb, 0)
x, y = int(sys.argv[1]), int(sys.argv[2])
for h, w, hh in found:
    if w < 200: continue
    W, H = (int(sys.argv[3]), int(sys.argv[4])) if len(sys.argv) > 4 else (w, hh)
    u.SetWindowPos(h, 0, x, y, W, H, 0x0010 | 0x0004 | (0x0001 if len(sys.argv) <= 4 else 0))  # NOACTIVATE|NOZORDER[|NOSIZE]
    print(hex(h), w, hh, "->", x, y)
