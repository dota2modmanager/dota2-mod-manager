"""Runs a program, and all it starts, on a Windows desktop of its own that no monitor shows.

  python tools/live/hidden.py <program> [args...]

Nothing there can take your focus or your mouse. Input, output and the exit code pass through.
Windows only. Post input to a window and grab it (PrintWindow) from a script that runs there too:
a window is out of reach from another desktop."""
import ctypes, os, shutil, subprocess, sys
from ctypes import wintypes as W

NAME = "mm_hidden"
GENERIC_ALL, USE_STD_HANDLES, INHERIT, FOREVER = 0x10000000, 0x100, 1, 0xFFFFFFFF


class StartupInfo(ctypes.Structure):
    _fields_ = [("cb", W.DWORD), ("_r", W.LPWSTR), ("desktop", W.LPWSTR), ("title", W.LPWSTR)]
    _fields_ += [(n, W.DWORD) for n in ("x", "y", "w", "h", "cols", "rows", "fill", "flags")]
    _fields_ += [("show", W.WORD), ("_r2", W.WORD), ("_r3", ctypes.c_void_p)]
    _fields_ += [("stdin", W.HANDLE), ("stdout", W.HANDLE), ("stderr", W.HANDLE)]


class ProcessInfo(ctypes.Structure):
    _fields_ = [("process", W.HANDLE), ("thread", W.HANDLE), ("pid", W.DWORD), ("tid", W.DWORD)]


class Hidden:
    """A program running out of sight. `wait` answers its exit code, None when it still runs."""

    def __init__(self, args, cwd=None, pipes=False):
        self.u = ctypes.WinDLL("user32", use_last_error=True)
        self.k = ctypes.WinDLL("kernel32", use_last_error=True)
        self.u.CreateDesktopW.restype = W.HANDLE
        self.desk = self.u.CreateDesktopW(NAME, None, None, 0, GENERIC_ALL, None)
        if not self.desk:
            raise ctypes.WinError(ctypes.get_last_error())
        si = StartupInfo(cb=ctypes.sizeof(StartupInfo), desktop="winsta0\\" + NAME)
        if pipes:
            import msvcrt
            si.flags = USE_STD_HANDLES
            si.stdin, si.stdout, si.stderr = (msvcrt.get_osfhandle(f.fileno()) for f in (sys.stdin, sys.stdout, sys.stderr))
            for h in (si.stdin, si.stdout, si.stderr):
                self.k.SetHandleInformation(W.HANDLE(h), INHERIT, INHERIT)
        self.p = ProcessInfo()
        line = ctypes.create_unicode_buffer(subprocess.list2cmdline([shutil.which(str(args[0])) or str(args[0]), *map(str, args[1:])]))
        if not self.k.CreateProcessW(None, line, None, None, pipes, 0, None, cwd and str(cwd), ctypes.byref(si), ctypes.byref(self.p)):
            raise ctypes.WinError(ctypes.get_last_error())

    def wait(self, seconds=None):
        if self.k.WaitForSingleObject(self.p.process, FOREVER if seconds is None else int(seconds * 1000)):
            return None
        code = W.DWORD()
        self.k.GetExitCodeProcess(self.p.process, ctypes.byref(code))
        return code.value

    def kill(self):
        self.k.TerminateProcess(self.p.process, 1)


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    sys.exit(Hidden(sys.argv[1:], os.getcwd(), pipes=True).wait())
