"""Mutes one program in Windows' volume mixer. It still plays, so what it records keeps the sound."""
import ctypes
import uuid
from ctypes import POINTER, byref, c_int, c_uint32, c_void_p

ole = ctypes.OleDLL("ole32")


def guid(text):
    return (ctypes.c_ubyte * 16).from_buffer_copy(uuid.UUID(text).bytes_le)


ENUMERATOR = guid("BCDE0395-E52F-467C-8E3D-C4579291692E")
IENUMERATOR = guid("A95664D2-9614-4F35-A746-DE8DB63617E6")
IMANAGER = guid("77AA99A0-1BD6-484F-8BC7-2C654C9A9B6F")
ICONTROL = guid("BFB7FF88-7239-4FC9-8FA2-07C950BE9C6D")
IVOLUME = guid("87CE5498-68D6-44E5-9215-6DA47EF883D8")


def call(this, slot, *args):
    """A method of a COM object by its place in the table; answers the HRESULT, raises on a failure."""
    table = ctypes.cast(this, POINTER(POINTER(c_void_p))).contents
    kinds = [c_void_p if isinstance(a, c_void_p) or not isinstance(a, int) else c_uint32 for a in args]
    return ctypes.WINFUNCTYPE(ctypes.HRESULT, c_void_p, *kinds)(table[slot])(
        this, *(ctypes.cast(a, c_void_p) if k is c_void_p and a is not None else a for a, k in zip(args, kinds)))


def got(this, slot, *args):
    out = c_void_p()
    call(this, slot, *args, ctypes.pointer(out))
    return out


def count(this):
    n = c_int()
    call(this, 3, ctypes.pointer(n))
    return n.value


def mute(pid, on):
    """Answers how many sound sessions of that process it found, on every output that is in use."""
    ole.CoInitializeEx(None, 0)
    devices, found = c_void_p(), 0
    ole.CoCreateInstance(byref(ENUMERATOR), None, 23, byref(IENUMERATOR), byref(devices))
    outputs = got(devices, 3, 0, 1)
    for i in range(count(outputs)):
        manager = got(got(outputs, 4, i), 3, ctypes.pointer(IMANAGER), 23, None)
        sessions = got(manager, 5)
        for j in range(count(sessions)):
            session = got(sessions, 4, j)
            control, owner = got(session, 0, ctypes.pointer(ICONTROL)), c_uint32()
            call(control, 14, ctypes.pointer(owner))
            if owner.value == pid:
                call(got(session, 0, ctypes.pointer(IVOLUME)), 5, int(on), None)
                found += 1
    return found
