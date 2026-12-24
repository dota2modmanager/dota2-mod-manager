# ui.py: the live work on the interface (README.md, ui/). The window is a copy of the build, so the next
# build goes on while it is open, and `go` puts the new one in its place on the same page.
#   ui.py open            open the last build (or put it in the open window's place)
#   ui.py go              build, then open; a build that fails leaves the window as it was
#   ui.py text "a" "b"    show the text "b" for the code's "a" at once, no build
#   ui.py show [name]     put up a window of the app (WINDOWS in ui_live.rs) with made-up contents; the next one without a name
#   ui.py pick [n]        the newest pick (or the n-th) with its code, and a picture of it
#   ui.py snap [name]     a picture of the window now
#   ui.py steps < steps   Python steps: click(x, y), move(x, y), hold(True) for Ctrl, wheel(x, y, n), snap(name)
#                         size(w, h), sheet([grab(), ...], cols, name) for one picture of many, load(secs)
#                         right(x, y), key("esc"), typed("text")
#                         sheet(film(x, y, box, [0, .1, .2]), cols, name): a press at x, y by its moments
#   ui.py lang ru|en|zh-CN    the window in another language (closes and opens it)
#   ui.py words < lines   new texts of the code into i18n-own.json: "Russian<tab>English<tab>Chinese"
#   ui.py load [secs]     what the window costs now: processor, frames a second, milliseconds a frame
#   ui.py close
import ctypes as C, ctypes.wintypes as W, json, os, shutil, subprocess, sys, time
from pathlib import Path
from PIL import Image, ImageDraw
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from common import GPUI, SANDBOX

DIR = Path(os.environ.get("MM_UI_LIVE", GPUI / "target" / "live-ui")); DIR.mkdir(parents=True, exist_ok=True)
BUILT = GPUI / "target" / "live" / "mm-gpui.exe"
u = C.windll.user32; g = C.windll.gdi32
u.SetProcessDpiAwarenessContext(C.c_void_p(-4))
sys.stdout.reconfigure(encoding="utf-8")

class WP(C.Structure): _fields_ = [("length", W.UINT), ("flags", W.UINT), ("showCmd", W.UINT), ("min", W.POINT), ("max", W.POINT), ("rc", W.RECT)]

def read(name, default):
    try: return json.loads((DIR / name).read_text(encoding="utf-8"))
    except (OSError, ValueError): return default

def window(pid):
    r = []
    @C.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)
    def cb(h, _):
        q = W.DWORD(); u.GetWindowThreadProcessId(h, C.byref(q)); rc = W.RECT(); u.GetWindowRect(h, C.byref(rc))
        if q.value == pid and u.IsWindowVisible(h) and rc.right - rc.left > 300: r.append(h)
        return True
    u.EnumWindows(cb, 0); return r[0] if r else None

def ours():
    now = read("window.json", {})
    return (now.get("pid"), window(now["pid"])) if now.get("pid") else (None, None)

def wait_gone(hw, pid, secs):
    h = C.windll.kernel32.OpenProcess(0x100001, False, pid)      # SYNCHRONIZE | TERMINATE
    if not h: return
    if C.windll.kernel32.WaitForSingleObject(h, int(secs * 1000)): C.windll.kernel32.TerminateProcess(h, 0); C.windll.kernel32.WaitForSingleObject(h, 3000)
    C.windll.kernel32.CloseHandle(h)

def close():
    pid, hw = ours()
    if hw: u.PostMessageW(hw, 0x10, 0, 0); wait_gone(hw, pid, 1.5)
    (DIR / "window.json").unlink(missing_ok=True)

def open_():
    t0 = time.time(); pid, hw = ours(); at = None
    if hw:
        at = WP(); at.length = C.sizeof(at); u.GetWindowPlacement(hw, C.byref(at))
    state = read("state.json", {}); n = read("n.json", 0) + 1; (DIR / "n.json").write_text(str(n))
    for old in DIR.glob("mm-gpui-*.exe"):
        try: old.unlink()
        except OSError: pass                                     # the one still open
    exe = DIR / f"mm-gpui-{n}.exe"; shutil.copy2(BUILT, exe)
    env = dict(os.environ, MM_GPUI_USER_DATA=str(SANDBOX / "userdata"), MM_TELEMETRY_URL="http://127.0.0.1:9", MM_REPORT_URL=os.environ.get("MM_UI_REPORT", "http://127.0.0.1:9"),   # a stand-in server to try sending
              
               RUST_LOG="warn,mm_gpui=info", MM_UI_LIVE=str(DIR), MM_UI_THEMES=str(GPUI / "app" / "assets" / "themes.css"),
               MM_GPUI_PAGE=state.get("page", "home"), MM_UI_SCROLL=str(state.get("scroll", 0)))
    (DIR / "show").write_text(state.get("show") or "")           # the window that was up comes back
    close()
    with open(DIR / "app.log", "ab") as log:
        p = subprocess.Popen([str(exe), f"--write-jail={SANDBOX}"], env=env, stdin=subprocess.DEVNULL, stdout=log, stderr=log, cwd=SANDBOX,
                             creationflags=subprocess.DETACHED_PROCESS | subprocess.CREATE_NEW_PROCESS_GROUP)
    while not (hw := window(p.pid)):
        if p.poll() is not None or time.time() - t0 > 30: sys.exit(f"the window did not open, see {DIR / 'app.log'}")
        time.sleep(.02)
    if at: at.showCmd = at.showCmd if at.showCmd == 3 else 4; u.SetWindowPlacement(hw, C.byref(at))
    (DIR / "window.json").write_text(json.dumps({"pid": p.pid}))
    print("open in %.1f s, pid %d" % (time.time() - t0, p.pid))

class BI(C.Structure): _fields_ = [("s", W.DWORD), ("w", W.LONG), ("h", W.LONG), ("p", W.WORD), ("b", W.WORD), ("c", W.DWORD), ("r", W.DWORD * 5), ("q", W.DWORD * 3)]
u.GetWindowDC.restype = g.CreateCompatibleDC.restype = g.CreateCompatibleBitmap.restype = C.c_void_p
def grab():
    _, hw = ours()
    if not hw: sys.exit("no window: ui.py open")
    rc = W.RECT(); u.GetWindowRect(hw, C.byref(rc)); w, h = rc.right - rc.left, rc.bottom - rc.top
    dc = C.c_void_p(u.GetWindowDC(hw)); md = C.c_void_p(g.CreateCompatibleDC(dc)); bm = C.c_void_p(g.CreateCompatibleBitmap(dc, w, h)); g.SelectObject(md, bm)
    u.PrintWindow(hw, md, 2); bi = BI(40, w, -h, 1, 32, 0); b = C.create_string_buffer(w * h * 4); g.GetDIBits(md, bm, 0, h, b, C.byref(bi), 0)
    g.DeleteObject(bm); g.DeleteDC(md); u.ReleaseDC(hw, dc)
    im = Image.frombuffer("RGB", (w, h), b, "raw", "BGRX", 0, 1).copy()
    at = W.POINT(); u.GetCursorPos(C.byref(at)); x, y = at.x - rc.left, at.y - rc.top    # where the mouse points
    if 0 <= x < w and 0 <= y < h: d = ImageDraw.Draw(im); d.ellipse((x - 9, y - 9, x + 9, y + 9), outline=(255, 60, 60), width=3)
    return im
def snap(name="now"): out = DIR / f"{name}.png"; grab().save(out); print(out)

def pick(n=None):
    lines = (DIR / "picks.jsonl").read_text(encoding="utf-8").splitlines() if (DIR / "picks.jsonl").exists() else []
    if not lines: sys.exit("no picks yet")
    p = json.loads(lines[int(n) - 1 if n else -1]); print(json.dumps({k: v for k, v in p.items() if k != "within"}, ensure_ascii=False))
    for i, at in enumerate(dict.fromkeys([p["at"], *p["within"]])):
        file, line = at.rsplit(":", 1); src = GPUI / file
        if not src.exists(): print("  ^", at); continue
        code = src.read_text(encoding="utf-8").splitlines(); line = int(line)
        if i > 1: print("  ^", at, code[line - 1].strip()[:90]); continue
        print("--", at)
        for k in range(max(1, line - 6), min(len(code), line + 22) + 1): print(f"{k}{'>' if k == line else ' '} {code[k - 1]}")
    snap("pick")

def text(old, new):
    now = read("live.json", {}); now.setdefault("text", {})[old] = new
    tmp = DIR / "live.tmp"; tmp.write_text(json.dumps(now, ensure_ascii=False, indent=1), encoding="utf-8"); os.replace(tmp, DIR / "live.json")

def show(name=None):
    code = (GPUI / "app" / "src" / "ui_live.rs").read_text(encoding="utf-8"); code = code[code.index("const WINDOWS"):]
    names = [w.strip(' \n"') for w in code[code.index("= [") + 3:code.index("];")].split(",") if w.strip()]
    if not name: last = read("shown.json", None); name = names[(names.index(last) + 1) % len(names)] if last in names else names[0]
    if name not in names: sys.exit("windows: " + ", ".join(names))
    (DIR / "shown.json").write_text(json.dumps(name)); (DIR / "show").write_text(name); time.sleep(.7); print(name); snap("show")

def build():
    t0 = time.time(); cargo = os.environ.get("CARGO", "cargo").split()
    r = subprocess.run([*cargo, "build", "--profile", "live", "-p", "mm-gpui", "--features", "ui-live",
                        "--config", "profile.live.package.mm-gpui.opt-level=0"]    # the window's own code: 5-8 s a change, not 22
                      , cwd=GPUI, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding="utf-8", errors="replace")
    if r.returncode: at = r.stdout.find("error"); print(r.stdout[max(at, 0):][:6000]); sys.exit(1)
    print("built in %.1f s" % (time.time() - t0))

def lp(x, y): return W.LPARAM((int(y) << 16) | (int(x) & 0xffff))
def post(m, w, l): u.PostMessageW(ours()[1], m, W.WPARAM(w), l)
def hold(on): (DIR / "hold").touch() if on else (DIR / "hold").unlink(missing_ok=True); time.sleep(.15)    # Ctrl, which cannot be posted
def move(x, y): post(0x200, 0, lp(x, y)); time.sleep(.1)
def click(x, y): move(x, y); post(0x201, 1, lp(x, y)); time.sleep(.05); post(0x202, 0, lp(x, y)); time.sleep(.1)
def film(x, y, box, moments):
    # the pointer is put back on the control all along: a release tells the window where the real mouse is
    move(x, y); time.sleep(.5); p = lp(x, y); shots = []; t0 = time.time(); down = up = False
    while (now := time.time() - t0) < max(moments) + .1:
        if not down: post(0x201, 1, p); down = True
        elif not up and now > .05: post(0x202, 0, p); up = True
        elif up: post(0x200, 0, p)
        shots.append((now, grab().convert("RGB").crop(box)))
    return [min(shots, key=lambda s: abs(s[0] - m))[1] for m in moments]
def right(x, y): move(x, y); post(0x204, 2, lp(x, y)); time.sleep(.05); post(0x205, 0, lp(x, y)); time.sleep(.4)
KEYS = dict(esc=0x1b, enter=0x0d, tab=9, back=8, up=0x26, down=0x28, left=0x25, right=0x27)
def key(name): post(0x100, KEYS[name], 0); post(0x101, KEYS[name], 0); time.sleep(.4)
def typed(text):
    for c in text: post(0x102, ord(c), 0); time.sleep(.02)
def wheel(x, y, n):
    rc = W.RECT(); u.GetWindowRect(ours()[1], C.byref(rc))
    for _ in range(abs(n)): post(0x20A, ((-120 if n > 0 else 120) & 0xffff) << 16, lp(rc.left + x, rc.top + y)); time.sleep(.05)

def size(w, h): u.SetWindowPos(ours()[1], 0, 0, 0, w, h, 0x16); time.sleep(.6)
def sheet(ims, cols, name="sheet", w=640):
    ims = [i.resize((w, i.height * w // i.width)) for i in ims]; h = max(i.height for i in ims); rows = -(-len(ims) // cols)
    s = Image.new("RGB", ((w + 4) * cols, (h + 4) * rows), (90, 90, 90))
    for k, i in enumerate(ims): s.paste(i, ((w + 4) * (k % cols), (h + 4) * (k // cols)))
    out = DIR / f"{name}.png"; s.save(out); print(out)

def lang(code):
    f = SANDBOX / "userdata" / "settings.json"; close()          # the app writes its settings on the way out
    d = json.loads(f.read_text(encoding="utf-8")); d["uiLang"] = code
    f.write_text(json.dumps(d, ensure_ascii=False, indent=2), encoding="utf-8"); open_()

def words():
    sys.stdin.reconfigure(encoding="utf-8"); at = GPUI / "app" / "assets"; own = at / "i18n-own.json"; n = 0
    known, mine = (json.loads((at / f).read_text(encoding="utf-8")) for f in ("i18n.json", "i18n-own.json"))
    for line in filter(str.strip, sys.stdin.read().splitlines()):
        ru, en, zh = line.split("\t")
        for to, said in (("en", en), ("zh", zh)):
            if ru not in known[to]: mine[to][ru] = said; n += 1
    own.write_text(json.dumps(mine, indent=2, ensure_ascii=False) + "\n", encoding="utf-8", newline="\n"); print("added", n)

def load(secs=3):
    """Run it while something moves (from a thread in `steps`) to know what that costs."""
    secs = float(secs); f = DIR / "meter"; f.touch(); time.sleep(.3); k = C.windll.kernel32; k.OpenProcess.restype = C.c_void_p
    p = C.c_void_p(k.OpenProcess(0x1000, False, ours()[0]))
    def now():
        t = [C.c_ulonglong() for _ in range(4)]; k.GetProcessTimes(p, *map(C.byref, t))
        return time.time(), (t[2].value + t[3].value) / 1e7, *map(float, f.read_text().split())
    a = now(); time.sleep(secs); b = now(); k.CloseHandle(p); f.unlink(missing_ok=True)
    took, cpu, n, built = (y - x for x, y in zip(a, b))
    print(f"processor {cpu / took * 100:.0f}% of a core, {n / took:.0f} frames a second, {built / max(n, 1):.1f} ms to build a frame, {cpu * 1000 / max(n, 1):.1f} ms in all")

if __name__ == "__main__":
    what, rest = (sys.argv[1] if len(sys.argv) > 1 else "open"), sys.argv[2:]
    if what == "go": build(); open_()
    elif what == "steps": exec(sys.stdin.read())
    else: {"open": open_, "text": text, "pick": pick, "snap": snap, "show": show, "close": close, "build": build, "load": load, "lang": lang, "words": words}[what](*rest)
