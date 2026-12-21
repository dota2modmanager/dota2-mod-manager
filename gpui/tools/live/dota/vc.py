# VConsole2 client: send console commands to Dota (-tools) over TCP 29000, print what the game prints.
#   python vc.py [--wait S] "cmd1" "cmd2" ...      no focus, no mouse, no keyboard
import socket, struct, sys, time, re
wait = 1.5
a = sys.argv[1:]
if a and a[0] == "--wait": wait = float(a[1]); a = a[2:]
s = socket.create_connection(("127.0.0.1", 29000), timeout=5)
def send(cmd):
    body = cmd.encode("utf-8") + b"\0"
    s.sendall(b"CMND" + struct.pack(">HIH", 0x00D4, 12 + len(body), 0) + body)
buf = b""
live = False
def pump(until):
    global buf, live
    s.settimeout(0.2)
    while time.time() < until:
        try:
            d = s.recv(65536)
            if not d: return
            buf += d
        except socket.timeout:
            pass
        while len(buf) >= 12:
            kind, (ver, ln, h) = buf[:4], struct.unpack(">HIH", buf[4:12])
            if ln < 12: buf = b""; break
            if len(buf) < ln: break
            body, buf = buf[12:ln], buf[ln:]
            if kind == b"PRNT":
                t = body[28:].split(b"\0")[0].decode("utf-8", "replace")
                if "End VConsole Buffered" in t: live = True; continue
                if live and t.strip() and not t.startswith("====") and "VConsole client" not in t: sys.stdout.write(t if t.endswith("\n") else t + "\n")
end = time.time() + 10
while not live and time.time() < end: pump(time.time() + 0.3)  # skip the backlog the game replays to every client
for c in a: send(c)
pump(time.time() + wait)
