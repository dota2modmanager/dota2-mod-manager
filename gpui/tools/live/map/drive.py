# drive.py <prefix> < steps: post input to the live window start.py opened and grab it (Windows).
# Steps are Python: click(x, y[, mk]), key(vk), wheel(x, y, n), snap(name) -> <prefix>-<name>.png. Never closes it.
import ctypes as C, ctypes.wintypes as W, sys, os, time
from PIL import Image
C.windll.user32.SetProcessDpiAwarenessContext(C.c_void_p(-4))
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from common import MAP_DIR
prefix = sys.argv[1]
pid = int((MAP_DIR / "pid").read_text()); u = C.windll.user32
def find():
    r = []
    @C.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)
    def cb(h, _):
        q = W.DWORD(); u.GetWindowThreadProcessId(h, C.byref(q)); rc = W.RECT(); u.GetWindowRect(h, C.byref(rc))
        if q.value == pid and u.IsWindowVisible(h) and rc.right - rc.left > 300: r.append(h)
        return True
    u.EnumWindows(cb, 0); return r[0] if r else None
t0 = time.time()
while not (hw := find()):
    if time.time() - t0 > 30: sys.exit("no window")
    time.sleep(.1)
g = C.windll.gdi32; u.GetWindowDC.restype = g.CreateCompatibleDC.restype = g.CreateCompatibleBitmap.restype = C.c_void_p
class BI(C.Structure): _fields_ = [("s", W.DWORD), ("w", W.LONG), ("h", W.LONG), ("p", W.WORD), ("b", W.WORD), ("c", W.DWORD), ("r", W.DWORD * 5), ("q", W.DWORD * 3)]
def grab():
    rc = W.RECT(); u.GetWindowRect(hw, C.byref(rc)); w, h = rc.right - rc.left, rc.bottom - rc.top
    dc = C.c_void_p(u.GetWindowDC(hw)); md = C.c_void_p(g.CreateCompatibleDC(dc)); bm = C.c_void_p(g.CreateCompatibleBitmap(dc, w, h)); g.SelectObject(md, bm)
    u.PrintWindow(hw, md, 2); bi = BI(40, w, -h, 1, 32, 0); b = C.create_string_buffer(w * h * 4); g.GetDIBits(md, bm, 0, h, b, C.byref(bi), 0)
    g.DeleteObject(bm); g.DeleteDC(md); u.ReleaseDC(hw, dc)
    return Image.frombuffer("RGB", (w, h), b, "raw", "BGRX", 0, 1)
lp = lambda x, y: W.LPARAM((int(y) << 16) | (int(x) & 0xffff))
def post(m, w, l): u.PostMessageW(hw, m, W.WPARAM(w), l)
def click(x, y, mk=0): post(0x200, mk, lp(x, y)); time.sleep(.05); post(0x201, 1 | mk, lp(x, y)); time.sleep(.05); post(0x202, mk, lp(x, y))
def key(vk, held=0.05):
    sc = u.MapVirtualKeyW(vk, 0); post(0x100, vk, W.LPARAM(1 | sc << 16)); time.sleep(held); post(0x101, vk, W.LPARAM(1 | sc << 16 | 3 << 30))
def wheel(x, y, n):
    rc = W.RECT(); u.GetWindowRect(hw, C.byref(rc))
    for _ in range(abs(n)): post(0x20A, ((-120 if n > 0 else 120) & 0xffff) << 16, lp(rc.left + x, rc.top + y)); time.sleep(.05)
def snap(n): grab().save("%s-%s.png" % (prefix, n)); print(n, flush=True)
exec(sys.stdin.read())
