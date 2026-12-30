"""One Dota out of sight that stays up and shows what you ask, cut off from your Steam account.

  python tools/live/dota/lab.py stand juggernaut axe      the hero from four sides
  python tools/live/dota/lab.py walk juggernaut           he runs in a circle, the camera stays on him
  python tools/live/dota/lab.py attack juggernaut         he hits a target nobody sees
  python tools/live/dota/lab.py --apart rejoin axe        he stands, seen by a player who left the match and came back
  python tools/live/dota/lab.py cast lina 0               he casts that ability, 0 is the first
  python tools/live/dota/lab.py loadout juggernaut axe    his page under Heroes in the menu, at its best quality
  python tools/live/dota/lab.py spot 0 0                  that point of the map by day, no fog of war
  python tools/live/dota/lab.py fps                       the game's own frame rate over seven places of the map
  python tools/live/dota/lab.py say "sv_cheats 1" ...     console commands, and what the game printed
  python tools/live/dota/lab.py log [word]                the console since the start, repeats counted
  python tools/live/dota/lab.py steps < steps.py          Python with all of the above and of class Lab
  python tools/live/dota/lab.py compare stand,walk axe    those scenes without the mod (above) and with it (below)
  python tools/live/dota/lab.py down                      closes it; ten idle minutes do too

A scene answers one picture in target/live-dota/shots and what is known about it. Its `new errors` are
those a game without mods does not have: run the scene once without --mod first.

  --mod my.vpk   the game with that mod and no other; repeat it for more
  --item "Blade of X@2+unusual-7"   the hero in that item or set: its style 2 with an effect, as the
                 app builds it (`mm-ci dress` lists the effects); repeat it for more
                 a persona is an item too, and its pieces need it: --item "The Toy Butcher" --item 13788
  --table        those items through the game's own item table: how Valve means them to look
  --without word the mods and items without the files that have the word in their path (an effect, a texture, a model)
  --mods         the game with the mods the app installed
  --sound        films get the sound (film(3, sound="name") in steps), the speakers do not
  --apart        the match on a server of its own that has no mods, as on Valve's; the mods are in the one
                 that joins it. `rejoin()` in steps leaves the match and comes back
  --account      signed in to Steam as you, for Valve's servers; your settings are put back

Other options start another Dota (9 s), the same ones use the one that is up. MM_TEST_GAME names the game
folder: give it a sandbox copy. The first start needs a C compiler, in CC or as clang or gcc."""
import contextlib, ctypes, hashlib, io, json, os, re, shutil, socket, statistics, struct, subprocess, sys, threading, time, traceback, wave, winreg
from multiprocessing import AuthenticationError
from multiprocessing.connection import Client, Listener
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
from common import DOTA_DIR, GAME
from hidden import Hidden
from mute import mute

STATE, SHOTS, KNOWN, IDLE = DOTA_DIR / "lab.json", DOTA_DIR / "shots", DOTA_DIR / "known-errors.json", 600
W_, H_ = 1920, 1080
# The mods under test and nothing else lie in the folder of a language this copy does not have; Dota takes
# no language it does not know. Such a folder with our mark is one that a killed run left.
OWN = next(f for l in ("thai", "czech", "hungarian", "danish") if not (f := GAME / f"dota_{l}").exists() or (f / "mmlab").exists())
# A hidden desktop shows no window, so the engine takes its own for covered and stops drawing at the
# first frame it presents. It draws on when it presents none, and `screenshot` reads the frame anyway.
FLAGS = """-vconsole -novid -condebug -insecure -windowed -noborder +engine_no_focus_sleep 0
+r_always_render_all_windows 1 +r_force_no_present 1""".split() + ["-w", str(W_), "-h", str(H_)]
# --apart: a server without a picture holds the match, as Valve's do. It takes 0.6 GB, a second whole Dota 5
SERVER = "-dedicated -vconsole -condebug -insecure +sv_hibernate_when_empty 0".split()
# the same picture on every start: no player's settings are read without the account
LOOK = """dota_help_tips_enabled 0;dota_all_vision 1;dota_hud_healthbars 0;dota_hide_cursor 1;r_drawpanorama 0;dota_daynightcycle_pause 1;dota_ambient_creatures 0
r_grass_quality 0;cl_disable_ragdolls 1;r_draw_selected_ring 0;dota_camera_hero_inspector_bob_amount 0;dota_camera_hero_inspector_speed_const 1000;dota_camera_hero_inspector_duration 0.05
r_deferred_specular 1;r_deferred_specular_bloom 1;r_dota_normal_maps 1;r_deferred_additive_pass 1;r_deferred_simple_light 1;r_ssao 1
r_deferred_height_fog 1;cl_globallight_shadow_mode 2;dota_ambient_cloth 1;mat_viewportscale 1;r_dota_fsr_upsample 0;r_dashboard_render_quality 1;mat_set_shader_quality 1""".replace("\n", ";").split(";")
# the empty map has a black floor: fog behind the hero makes it an even grey
EMPTY = ["r_drawworld 0", "dota_height_fog_scale 0", "fog_enable 1", "fog_override 1", "fog_color 1.2 1.25 1.3", "fog_hdrcolorscale 1"]
WORLD = ["r_drawworld 1", "dota_height_fog_scale 1", "fog_override 0"]
OWN_INFO = ('"GameInfo" { LayeredOnMod dota FileSystem { SearchPaths { Game OWN Game dota Game core '
            'Mod OWN Mod dota AddonRoot dota_addons PublicContent core } } }').replace(" {", "\n{").replace(" Game ", "\nGame ").replace("OWN", OWN.name)
# ent_fire wants the player who typed it, and a server has none: the same as a command of our own, in the entity's scope
SERVER_LUA = """Convars:RegisterCommand('mm_lua', function(_, who, code)
  local run, wrong = loadstring(code)
  if not run then return print('Script load error', wrong) end
  for _, e in pairs(Entities:FindAllByClassname(who)) do
    local scope = e:GetOrCreatePrivateScriptScope()
    scope.thisEntity = e
    setfenv(run, scope)()
  end
end, 'Lua on the entities of a class', 0)
GameRules:SetStrategyTime(0) GameRules:SetShowcaseTime(0)"""
HIDE = """thisEntity:FX(32) local c=thisEntity:FirstMoveChild() while c do if c.FX then c:FX(32) end c=c:NextMovePeer() end"""


class Dota:
    """The game on the hidden desktop and the one connection its console takes."""

    def __init__(self, mode):
        self.mode, self.text, self.began, self.guest, self.said = mode, "", time.time(), None, set()
        self.closed, self.host, self.game, self.con, self.port = False, None, None, None, mode.get("port", 29000)
        paks = [Path(f).read_bytes() for f in mode["mod"]] + ([dress(mode["item"], mode["table"])] if mode["item"] else [])
        if mode.get("apart"):
            self.host = Dota({**mode, "apart": False, "port": 29100, "sound": False, "mod": [], "item": [], "mods": False, "table": False})
        exe, flags = GAME / "bin/win64/dota2.exe", FLAGS + (["+volume", "0"] if mode["sound"] else ["-nosound"])
        self.kept = Kept() if mode["account"] else None
        if mode["account"]:
            os.environ.update(SteamAppId="570", SteamGameId="570")
        else:
            exe = self.guest = GAME / f"bin/win64/mm_lab{'_host' if self.port != 29000 else ''}.exe"  # the engine finds its files from where the program lies
            shutil.copyfile(build(), exe)
            exe.with_name("mm_lab.lua").write_text(SERVER_LUA)
        os.environ.pop("MM_LAB_GAME", None)
        os.environ["MM_LAB_PORT"] = str(self.port)
        language = ["-language", "russian" if mode["mods"] else "english"]
        if self.port == 29000:
            shutil.rmtree(OWN, ignore_errors=True)
        if paks:
            OWN.mkdir()
            (OWN / "mmlab").touch()
            if mode["table"]:  # the game reads its item table from its first folder alone, never from a language's
                for f in ("gameinfo.gi", "gameinfo_branchspecific.gi"):
                    text = (GAME / "dota" / f).read_text("latin1")
                    (OWN / f).write_text(re.sub(r"(?m)^(\s*(?:Game|Mod)\s+)dota[ \t]*$", rf"\1{OWN.name}\n\1dota", text), "latin1")
                shutil.copyfile(GAME / "dota/steam.inf", OWN / "steam.inf")
                os.environ["MM_LAB_GAME"] = OWN.name
            else:
                (OWN / "gameinfo.gi").write_text(OWN_INFO)
                language[1] = OWN.name[5:]
            for n, pak in enumerate(paks, 1 if mode["table"] else 2):
                (OWN / f"pak{n:02}_dir.vpk").write_bytes(without(pak, mode["without"]))
        self.line = [exe, *(flags if self.port == 29000 else SERVER), *language]
        try:
            self.start()
            if self.guest and not self.host:  # one that joins a match needs nothing of Steam
                k = ctypes.WinDLL("kernel32")
                k.OpenEventA.restype = ctypes.c_void_p
                done = ctypes.c_void_p(k.OpenEventA(0x100000, 0, b"mm_lab_done_%d" % self.game.p.pid))
                k.SetEvent(ctypes.c_void_p(k.OpenEventA(2, 0, b"mm_lab_menu_%d" % self.game.p.pid)))
                if k.WaitForSingleObject(done, 3000):
                    raise RuntimeError("lab.c does not answer")
            if mode["sound"] and not mute(self.game.p.pid, True):
                raise RuntimeError("Dota is not in the volume mixer, so it cannot be muted")
        except Exception:
            self.close()  # left up, it would take the memory of the next one
            raise

    def start(self):
        since = len(self.text)
        self.game = Hidden(self.line, GAME / "bin/win64")
        threading.Thread(target=self.answer, args=[self.game], daemon=True).start()
        self.con = self.connect()
        threading.Thread(target=self.read, daemon=True).start()
        self.until("-> DOTA_GAME_UI_STATE_DASHBOARD" if self.port == 29000 else "Host activate: Idle", 60, since)

    def answer(self, game):
        """Dota warns of little memory in a message box, and waits for an OK nobody can give on a hidden desktop."""
        while game.wait(1) is None:
            if words := game.answer():
                self.text += f"\nDota showed a message box: {words}\n"

    def alive(self):
        return self.game.wait(0) is None

    def connect(self):
        end = time.time() + 40
        while time.time() < end and self.alive():
            try:
                con = socket.create_connection(("127.0.0.1", self.port), 1)
                con.settimeout(None)
                return con
            except OSError:
                time.sleep(0.1)
        raise RuntimeError("Dota's console did not open")

    def read(self):
        data = b""
        while True:
            try:
                got = self.con.recv(1 << 18)
            except OSError:
                return
            if not got:
                return
            data += got
            while len(data) >= 12:
                size = struct.unpack(">HIH", data[4:12])[1]
                if len(data) < size or size < 12:
                    break
                if data[:4] == b"PRNT":
                    said = data[40:size].split(b"\0")[0].decode("utf8", "replace")
                    if not said.startswith((">>> ", "CTextConsoleWin::")):  # a server repeats each command, and has no window
                        self.text += said
                data = data[size:]

    def say(self, *commands):
        self.said.update(re.findall(r"\w+", " ".join(commands)))
        for c in commands:
            body = c.encode() + b"\0"
            self.con.sendall(b"CMND" + struct.pack(">HIH", 0xD4, 12 + len(body), 0) + body)

    def until(self, text, seconds, since=None):
        since, end = len(self.text) if since is None else since, time.time() + seconds
        while time.time() < end:
            if text in self.text[since:]:
                return self.text[since:]
            self.check()
            time.sleep(0.01)
        raise TimeoutError(f"not in the console after {seconds} s: {text}")

    def check(self):
        if not self.alive():
            dumps = [str(f) for f in GAME.glob("**/*.mdmp") if f.stat().st_mtime > self.began]
            raise RuntimeError("Dota closed by itself. Its last words:\n" + "\n".join(self.text.splitlines()[-15:] + dumps))

    def ask(self, *commands, wait=5):
        """Sends commands, answers what the game printed until it was through with them."""
        mark, since = f"mm_done_{time.time_ns()}", len(self.text)
        self.say(*commands, f"echo {mark}")
        said = self.until(mark, wait, since)
        return "\n".join(l for l in said.splitlines() if mark not in l)

    def close(self):
        if self.closed:
            return
        self.closed = True
        try:
            if self.con and self.alive():
                if self.mode["sound"]:  # Windows remembers a muted program for its next start
                    self.say("volume 0")
                    time.sleep(0.3)
                    mute(self.game.p.pid, False)
                if self.kept:
                    self.ask(*self.kept.told(self.said))
                self.say("quit")
        except (OSError, TimeoutError, RuntimeError):
            pass
        if self.game and self.game.wait(8 if self.con else 0) is None:
            self.game.kill()
            self.game.wait(5)
        if self.kept:
            self.kept.put_back()
        if self.guest:
            self.guest.unlink(missing_ok=True)
            self.guest.with_name("mm_lab.lua").unlink(missing_ok=True)
        if self.host:
            self.host.close()
        if self.port == 29000 and (OWN / "mmlab").exists():
            shutil.rmtree(OWN, ignore_errors=True)


class Kept:
    """The player's own settings, as they were before a Dota that is signed in to the same account."""

    def __init__(self):
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, r"Software\Valve\Steam") as k:
            users = Path(winreg.QueryValueEx(k, "SteamPath")[0]) / "userdata"
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, r"Software\Valve\Steam\ActiveProcess") as k:
            self.cfg = users / str(winreg.QueryValueEx(k, "ActiveUser")[0]) / "570/local/cfg"
        names = ("machine_convars.vcfg", "video.txt", "video_tools.txt")
        self.files = {f: f.read_bytes() for n in names for f in users.glob("*/570/local/cfg/" + n)}
        self.own = [self.pairs(n) for n in ("user_convars_0_slot0.vcfg", "user_keys_0_slot0.vcfg")]
        self.copies = DOTA_DIR / f"profile-{int(time.time())}"  # a run that was killed leaves them there
        for f, data in self.files.items():
            copy = self.copies / f.parts[-5] / f.name
            copy.parent.mkdir(parents=True, exist_ok=True)
            copy.write_bytes(data)

    def pairs(self, name):
        f = self.cfg / name
        return re.findall(r'^\s*"(.+?)"\s+"(.*)"\s*$', f.read_text("utf8", "replace"), re.M) if f.exists() else []

    def told(self, said):
        """Steam's cloud keeps these, where a file put back is not enough: the game has to be told."""
        back = [f'{k} "{v}"' for k, v in self.own[0] if k in said]
        if said & {"bind", "unbind", "unbindall"}:
            back += ["unbindall"] + [f'bind "{k}" "{v}"' for k, v in self.own[1]]
        return back

    def put_back(self):
        for f, data in self.files.items():
            if f.read_bytes() != data:
                f.write_bytes(data)
        shutil.rmtree(self.copies)


def game_file(folder, name):
    """A text file out of the game's own archive."""
    index = (GAME / "dota/pak01_dir.vpk").read_bytes()
    at = index.find(name.encode() + b"\0", index.index(b"\0" + folder.encode() + b"\0")) + len(name) + 1
    _, _, part, offset, size, _ = struct.unpack("<IHHIIH", index[at:at + 18])
    with (GAME / f"dota/pak01_{part:03}.vpk").open("rb") as f:
        f.seek(offset)
        return f.read(size).decode("utf8", "replace")


def mm_ci_exe():
    built = [f for k in ("live", "release") if (f := HERE.parents[2] / f"target/{k}/mm-ci.exe").exists()]
    if not (exe := os.environ.get("MM_CI") or max(built, key=lambda f: f.stat().st_mtime, default=None)):
        sys.exit("mm-ci is not built: cargo build --release -p mm-ci in gpui/, or name it in MM_CI")
    return Path(exe)


def mm_ci(*args):
    exe = mm_ci_exe()
    return subprocess.run([str(exe), *map(str, args)], capture_output=True, text=True, encoding="utf8", creationflags=0x08000000)


def dress(items, table):
    """The items as the app builds them, from this copy of the game."""
    out = DOTA_DIR / "dress.vpk"
    r = mm_ci("dress", out, *items, "--game", GAME, *(["--table"] if table else []))
    if r.returncode:
        raise RuntimeError(r.stdout + r.stderr)
    return out.read_bytes()


def without(pak, words):
    """The archive less the files whose path has one of the words; the game shows its own in their place."""
    if not words:
        return pak
    version, size = struct.unpack("<II", pak[4:12])
    at, head, tree, left = 12 if version == 1 else 28, 12 if version == 1 else 28, b"", []
    data = struct.unpack("<I", pak[12:16])[0] if version == 2 else len(pak) - 12 - size

    def word():
        nonlocal at
        end = pak.index(b"\0", at)
        at, got = end + 1, pak[at:end]
        return got
    while ext := word():
        folders = b""
        while folder := word():
            files = b""
            while name := word():
                end = at + 18 + struct.unpack("<H", pak[at + 4:at + 6])[0]
                path = f"{folder.decode()}/{name.decode()}.{ext.decode()}"
                if any(w.lower() in path.lower() for w in words):
                    left.append(path)
                else:
                    files += name + b"\0" + pak[at:end]
                at = end
            folders += folder + b"\0" + files + b"\0" if files else b""
        tree += ext + b"\0" + folders + b"\0" if folders else b""
    tree += b"\0"
    print("\n".join(left), file=(DOTA_DIR / "without.txt").open("w", encoding="utf8"))
    return struct.pack("<III", 0x55AA1234, 1, len(tree)) + tree + pak[head + size:head + size + data]


def build():
    exe, src = DOTA_DIR / "lab.exe", HERE / "lab.c"
    if not exe.exists() or exe.stat().st_mtime < src.stat().st_mtime:
        cc = os.environ.get("CC") or shutil.which("clang") or shutil.which("gcc")
        if not cc:
            sys.exit("no C compiler: name one in CC (clang or gcc for Windows)")
        subprocess.run([cc, "-O1", str(src), "-o", str(exe), "-Wl,--stack,4194304"], check=True)
    return exe


# ---- what a step can use -------------------------------------------------------------------------

class Lab:
    def __init__(self, dota):
        self.s = dota.host or dota  # the one that holds the match: Lua runs there
        self.d, self.me, self.map, self.watching, self.told, self.menu = dota, None, None, False, 0, False

    @property
    def fire(self):
        return f"ent_fire {self.me} RunScriptCode" if self.s is self.d else f"mm_lua {self.me}"

    def lua(self, code, wait=5):
        """Lua on the hero, `thisEntity` (single quotes only); what it printed."""
        mark, since = f"mm_{time.time_ns()}", len(self.s.text)
        self.s.say(f"{self.fire} \"local ok,e=pcall(function() {code} end) print('{mark}',ok,e)\"")
        end = time.time() + wait
        while not re.search(mark + r".*\n", self.s.text[since:]):
            if "Script load error" in self.s.text[since:]:
                time.sleep(0.05)
                raise RuntimeError("Lua: " + self.s.text[since:].split("Script load error")[1][:300])
            self.s.check()
            if time.time() > end:
                raise TimeoutError(f"no answer from Lua: {code[:80]}")
            time.sleep(0.005)
        said = self.s.text[since:]
        before, _, after = said.partition(mark)
        if not after.split("\n")[0].split("\t")[1:2] == ["true"]:
            raise RuntimeError("Lua: " + after.split("\n")[0].strip())
        return before.strip()

    def value(self, code):
        """What a Lua expression is worth, as text."""
        return self.lua(f"print('mm_value',{code})").split("mm_value")[-1].split("\n")[0].strip()

    def hero(self, name, where="blackmap"):
        """Plays as this hero. On the empty map nothing but him is drawn, and the next hero takes his place at once."""
        name = full(name)
        if self.map:  # what the last step put on the last hero
            self.lua("for _,e in pairs(Entities:FindAllByName('mm_put')) do UTIL_Remove(e) end thisEntity:Stop()")
        if (name, where) == (self.me, self.map):
            return
        self.watch(False)
        home = None
        # Monkey King's hidden soldiers stay in the match and stand there in the next hero's items
        if self.map == where and short(self.me) != "monkey_king":  # out of sight: the old hero falls dead there and leaves his stones, ice or cart
            home = re.search(r"\[(\S+) (\S+) (\S+)\]", self.value("thisEntity:GetAbsOrigin()")).groups()
            self.lua(HIDE.replace("FX", "AddEffects") + " thisEntity:SetAbsOrigin(thisEntity:GetAbsOrigin()+Vector(5000,0,0))")
            since = len(self.s.text)
            self.s.say(f"{self.fire} \"PrecacheUnitByNameAsync('{name}',function() "
                       f"print('mm_swap',PlayerResource:ReplaceHeroWith(thisEntity:GetPlayerID(),'{name}',0,0)~=nil) end,0)\"")
            if "true" not in self.s.until("\n", 20, self.s.until("mm_swap", 20, since) and self.s.text.index("mm_swap", since)):
                raise RuntimeError(f"no hero {name}")
        else:
            self.match(name, where)
        self.me = name
        for _ in range(20):
            try:
                self.lua("thisEntity:SetIdleAcquire(false)", wait=0.4)
                break
            except TimeoutError:
                pass
        else:
            raise RuntimeError(f"no {name} in the match")
        if home:
            self.lua(f"thisEntity:SetAbsOrigin(Vector({','.join(home)}))")
        # ReplaceHeroWith leaves the old hero dead in the match, and ent_fire would speak to him too
        self.lua("for _,h in pairs(HeroList:GetAllHeroes()) do if h~=thisEntity and not h:IsAlive() then UTIL_Remove(h) end end")
        if where == "blackmap":  # a courier taken away comes back with a bang, a hidden one does not
            self.lua("for _,e in pairs(Entities:FindAllByClassname('npc_dota_courier')) do e:AddEffects(32) end "
                     "for _,c in pairs({'npc_dota_tower','trigger_shop'}) do for _,e in pairs(Entities:FindAllByClassname(c)) do UTIL_Remove(e) end end")

    def match(self, name, where):
        d, host, state = self.d, self.s, "Gamerules: entering state 'DOTA_GAMERULES_STATE_"
        d.ask("disconnect", wait=10)
        if host is not d:
            host.ask("sv_lan 1", wait=10)  # no disconnect: it puts a server to sleep, and the new map with it
        since, self.map = len(host.text), None
        host.say("sv_cheats 1", "dota_creeps_no_spawning 1")
        for _ in range(20):  # a game still busy with the last map forgets the command
            host.say(f"map {where}")
            try:
                host.until(f"Loading ({where})", 1.5 if host is d else 10, since)  # a server takes each repeat for a new start
                break
            except TimeoutError:
                pass
        side = "C:" if host is d else "S:"
        if host is not d:  # its match waits for a player
            host.until("Host activate: Loading", 40, since)
            host.say("script_reload_code ../../../bin/win64/mm_lab.lua")
            self.join()
        host.until(side + state + "HERO_SELECTION'", 40, since)
        since, mine = len(host.text), len(d.text)
        d.say("jointeam good", f"dota_select_hero {name}")
        if host is d:  # a server drops a player who loads for a second: on a fast clock that is a long silence
            host.say("host_timescale 12")
        host.until(side + state + "PRE_GAME'", 30, since)
        if host is not d:
            d.until("C:" + state + "PRE_GAME'", 30, mine)
            time.sleep(1)
        host.ask("host_timescale 1", *LOOK)
        d.ask(*LOOK, *(EMPTY if where == "blackmap" else WORLD))
        self.map = where

    def join(self):
        since, mine = len(self.s.text), len(self.d.text)
        self.d.say("connect 127.0.0.1:27015")
        self.s.until("-> SIGNONSTATE_FULL", 60, since)
        self.d.until("Host activate: Remote Connect", 60, mine)  # the server has him before he has the map
        time.sleep(1)  # the first frames of the match are still black

    def rejoin(self, anew=False):
        """Leaves the match and comes back to it (--apart); `anew` closes that Dota in between."""
        self.watch(False)
        since = len(self.d.text)
        if anew:
            self.d.game.kill()
            self.d.game.wait(5)
            self.d.start()
        else:
            self.d.ask("disconnect", wait=10)
            self.d.until("-> DOTA_GAME_UI_STATE_DASHBOARD", 20, since)
        self.join()
        self.d.ask(*LOOK, *(EMPTY if self.map == "blackmap" else WORLD))

    def watch(self, on=True, distance=400):
        """The camera beside the hero, held on him wherever he goes; False goes back to the player's."""
        if on != self.watching:  # the command turns the view on and off
            self.d.say("inspectheroinworld")
            self.watching = on
        if on:
            self.d.say(f"dota_camera_hero_inspector_dist_min {distance:.0f}",  # equal, they give a black screen
                       f"dota_camera_hero_inspector_dist_max {distance + 1:.0f}",
                       f"fog_start {distance + 500:.0f}", f"fog_end {distance + 700:.0f}")
        time.sleep(0.35)

    def turn(self, yaw):
        """The hero's face, degrees from the camera."""
        want = f"RotatePosition(Vector(0,0,0),QAngle(0,{yaw},0),Vector(0,-1,0))"
        for _ in range(6):  # an order he had before, to stop too, turns him back a moment later; ent_setang does not hold at all
            self.lua(f"thisEntity:SetForwardVector({want})")
            time.sleep(0.25)
            if float(self.value(f"thisEntity:GetForwardVector():Dot({want})")) > 0.99:
                time.sleep(0.15)
                return
        raise RuntimeError(f"{self.me} does not turn")

    def fit(self, room=1.0, distance=500):
        """The camera as near as shows the whole hero, `room` times farther for what moves; how far that is."""
        for i in range(4):
            self.watch(True, distance)
            try:
                self.box = x0, y0, x1, y1 = self.place()
            except LookupError:
                if i == 3:
                    raise
                self.watching = False  # a Dota still loading misses the command, and the view is the other way round
                continue
            cut = x0 <= 2 or y0 <= 2 or x1 >= W_ - 2 or y1 >= H_ - 2
            fill = max(y1 - H_ / 2, H_ / 2 - y0, x1 - W_ / 2, W_ / 2 - x0) / (H_ / 2) * room
            if not cut and 0.68 < fill < 0.88:
                break
            distance = max(130, distance * (1.6 if cut else fill / 0.78))
        time.sleep(0.15)  # he is back a moment after he was hidden
        return distance

    def place(self):
        """Where the hero is in the picture: what changes when he is hidden."""
        from PIL import ImageChops
        self.d.say("r_drawparticles 0")
        with_him = self.shot()
        self.lua(HIDE.replace("FX", "AddEffects"))
        time.sleep(0.1)
        changed = ImageChops.difference(with_him, self.shot())
        self.lua(HIDE.replace("FX", "RemoveEffects"))
        self.d.say("r_drawparticles 1")
        box = changed.convert("L").point(lambda v: 255 * (v > 24)).getbbox()
        if not box:
            raise LookupError(f"{self.me} is not in the picture")
        return box

    def crop(self, frame, margin=0.15):
        """The square of a frame that holds the hero."""
        x0, y0, x1, y1 = self.box
        side = min(H_, max(x1 - x0, y1 - y0) * (1 + 2 * margin))
        left = min(max(0, (x0 + x1 - side) / 2), W_ - side)
        top = min(max(0, (y0 + y1 - side) / 2), H_ - side)
        return frame.crop([round(v) for v in (left, top, left + side, top + side)])

    def shot(self, name=None):
        """The frame as a picture, and as a file when it has a name."""
        from PIL import Image
        folder = GAME / "dota/screenshots"
        old, end = set(folder.glob("*.tga")), time.time() + 8
        self.d.say("screenshot")
        while time.time() < end:
            for f in set(folder.glob("*.tga")) - old:
                try:
                    with Image.open(f) as im:
                        im = im.convert("RGB")
                    f.unlink()
                except OSError:
                    break  # still being written
                if name:
                    im.save(SHOTS / f"{name}.png", compress_level=1)
                return im
            time.sleep(0.02)
        raise RuntimeError("Dota took no screenshot")

    def film(self, seconds, *commands, fps=25, sound=None):
        """Pictures of the game's next seconds, `fps` to a second of the game, and its sound under that name."""
        from PIL import Image
        tag, folder = f"mmfilm{time.time_ns()}", GAME / "dota"
        if sound and not self.d.mode["sound"]:
            raise RuntimeError("no sound without --sound")
        if sound:
            self.d.say("volume 1")
        if self.s is not self.d:
            self.s.say(*commands)  # orders to the hero are for the one that holds the match
            commands = ()
        self.d.say(*commands, f"startmovie {tag} jpg {'wav ' if sound else ''}jpeg_quality 90 framerate {fps} no_unique_dir")
        want, end = round(seconds * fps), time.time() + 60
        while len(files := sorted(folder.glob(tag + "*.jpg"))) < want + 1 and time.time() < end:
            self.d.check()
            time.sleep(0.02)
        self.d.ask("endmovie")
        if sound:
            time.sleep(0.5)  # the game is still writing its end
            for f in folder.glob(tag + "*.wav"):
                shutil.move(f, SHOTS / f"{sound}.wav")
        frames = []
        for i, f in enumerate(sorted(folder.glob(tag + "*.jpg"))):
            if i < want:
                with Image.open(f) as im:
                    frames.append(im.convert("RGB"))
            f.unlink()
        if len(frames) < want:
            raise RuntimeError(f"the game filmed {len(frames)} pictures of {want}")
        return frames

    # ---- the scenes: each answers one picture and what the console said that a clean game does not

    def stand(self, name, again=False):
        """The hero standing, from four sides; `again`: after the player left the match and came back (--apart)."""
        self.hero(name)
        if again:
            self.rejoin()
        far, views, boxes = [], [], []
        for side in (-35, 55):  # Techies are three times as long as wide; the view opens where he first looks
            self.turn(side)
            far.append(self.fit(1, *far))
        self.watch(True, max(far))
        for side in (-35, 55, 145, 235):
            self.turn(side)
            views.append((self.shot(), f"{side + 35} deg"))
            boxes.append(self.place())
            time.sleep(0.1)
        self.box = [f(b[i] for b in boxes) for i, f in enumerate((min, min, max, max))]
        return self.sheet("rejoin" if again else "stand", [(self.crop(im), words) for im, words in views], 4, 480, **self.made_of())

    def walk(self, name):
        """The hero running in a circle, so that every side of him comes by; the camera stays on him."""
        self.hero(name)
        self.turn(-35)
        self.fit(1.35)
        self.lua("MMC=thisEntity:GetAbsOrigin() MMA=0 thisEntity:SetContextThink('mm',function() MMA=MMA+0.12 "
                 "thisEntity:MoveToPosition(MMC+Vector(math.cos(MMA)*300,math.sin(MMA)*300,0)) return 0.1 end,0)")
        time.sleep(1)
        frames = self.film(5.4)
        self.stop()
        return self.sheet("walk", self.pick(frames, 0, 2, 5) + self.pick(frames, 10, 12, 10), 5, 300, moves=frames)

    def attack(self, name):
        """The hero hitting a target nobody sees, one swing after another."""
        self.hero(name)
        self.turn(-35)
        self.fit(1.35)
        still = self.film(1)
        self.dummy()
        self.lua("thisEntity:MoveToTargetToAttack(MMD)")
        time.sleep(1)
        frames = self.film(2.4)
        self.stop()
        return self.sheet("attack", self.pick(frames, 0, 4, 15), 5, 300, moves=frames, still=still)

    def cast(self, name, slot=0):
        """The hero casting that ability (0 is the first), on a target nobody sees when it needs one."""
        self.hero(name)
        self.turn(-35)
        self.fit(1.8)
        self.dummy()
        what = self.value(f"thisEntity:GetAbilityByIndex({slot}):GetAbilityName()")
        self.lua(f"local a=thisEntity:GetAbilityByIndex({slot}) a:SetLevel(1) thisEntity:SetMana(9999) a:EndCooldown()")
        frames = self.film(3, f'{self.fire} "local a=thisEntity:GetAbilityByIndex({slot}) local b=a:GetBehaviorInt() '
                           "if bit.band(b,8)~=0 then thisEntity:CastAbilityOnTarget(MMD,a,0) elseif bit.band(b,16)~=0 then "
                           'thisEntity:CastAbilityOnPosition(MMD:GetAbsOrigin(),a,0) else thisEntity:CastAbilityNoTarget(a,0) end"')
        self.stop()
        return self.sheet(f"cast{slot}", self.pick(frames, 0, 5, 15), 5, 300, room=1, moves=frames, ability=what)

    def loadout(self, *names, at=(2, 5)):
        """The heroes' pages in the menu, so many seconds after each opens: one full picture a time, and a sheet."""
        if self.map or not self.menu:
            self.d.ask("disconnect", wait=10)
            self.map, self.me, self.watching = None, None, False
            self.d.say(*LOOK, *WORLD, "r_drawpanorama 1", "dota_hide_cursor 1", "dota_ambient_creatures 1", "r_grass_quality 1")
        for name in names:
            hero_id = re.search(r'"HeroID"\s+"(\d+)"', game_file("scripts/npc/heroes", full(name)))[1]
            opened = f'panorama_dispatch_event "DOTAShowHeroPageV2Loadout({hero_id})"'
            self.d.say(opened)
            if not self.menu:  # the first page of a session is under a welcome
                time.sleep(2)
                self.d.say('panorama_dispatch_event "UIPopupButtonClicked()"')
                time.sleep(0.5)
                self.d.say(opened)
                self.menu = True
            start, views = time.time(), []
            for t in at:
                time.sleep(max(0, start + t - time.time()))
                views.append((self.shot(f"{short(name)}-loadout-{t}s"), f"{t} s"))
            self.me = full(name)
            self.sheet("loadout", views, len(views), 600, whole=True, full_size=[str(SHOTS / f"{short(name)}-loadout-{t}s.png") for t in at])
        self.me = None

    def spot(self, x, y, distance=1200):
        """That point of the map by day, with nothing of the player's screen."""
        from PIL import ImageStat
        if self.map != "dota":
            self.hero("axe", "dota")
        self.d.ask("fow_client_visibility 1", "dota_camera_lock 0", f"dota_camera_distance {distance}", f"dota_camera_set_lookatpos {x} {y}")
        time.sleep(1.5)
        name = f"spot-{x}-{y}"
        r, _, b = ImageStat.Stat(self.shot(name)).mean
        if b > 1.3 * r:  # a game just started is at night: blue well over red (day ~0.95, night ~1.7)
            self.d.say("dota_daynightcycle_toggle")
            time.sleep(4)
            self.shot(name)
        return self.report(f"spot {x} {y}", picture=str(SHOTS / f"{name}.png"))

    def fps(self):
        """The game's own frame rate over seven places of the map, paused."""
        if self.map != "dota":
            self.hero("axe", "dota")
        self.d.ask("fps_max 999", "cl_showfps 2", "dota_pause")
        rates = {}
        for spot, (x, y) in SPOTS.items():
            self.d.say(f"dota_camera_set_lookatpos {x} {y}")
            time.sleep(2)
            self.d.say("cl_resetfps")
            time.sleep(5)
            found = re.findall(r"([\d.]+) fps", self.d.ask("cl_printfps"))
            rates[spot] = float(found[-1]) if found else None
        self.d.ask("cl_showfps 0", "dota_pause")
        return self.report("fps", **rates)

    def effect(self, path):
        """Puts a particle effect of the game or of the mod on the hero."""
        since = len(self.s.text)
        self.lua(f"SpawnEntityFromTableAsynchronous('info_particle_system',{{effect_name='{path}',start_active='1',targetname='mm_put',origin=thisEntity:GetAbsOrigin()}},"
                 "function(e) e:SetParent(thisEntity,'') print('mm_put') end,nil)")
        self.s.until("mm_put", 5, since)
        time.sleep(0.6)

    def wear(self, model):
        """Puts a model on the hero's bones."""
        since = len(self.s.text)
        self.lua(f"SpawnEntityFromTableAsynchronous('prop_dynamic',{{model='{model}',targetname='mm_put'}},"
                 "function(e) e:FollowEntity(thisEntity,true) print('mm_put') end,nil)")
        self.s.until("mm_put", 5, since)
        time.sleep(0.3)

    def made_of(self):
        """The hero's model and what it plays. What he wears only the client knows, and it does not tell."""
        said = self.lua("print('mm_is',thisEntity:GetModelName(),thisEntity:GetSequence())")
        return dict(zip(("model", "sequence"), re.search(r"mm_is\t(.*)\t(.*)", said).groups()))

    def hear(self, sound, name):
        """Whether that .wav is in the sound of the film of that name (needs `mm-ci`)."""
        with wave.open(str(SHOTS / f"{name}.wav")) as w:
            if not any(w.readframes(w.getnframes())):
                raise RuntimeError(f"{name}: the film has no sound at all, so it proves nothing")
        tool = os.environ.get("MM_CI") or HERE.parents[2] / "target/release/mm-ci"
        r = subprocess.run([str(tool), "hear", str(sound), str(SHOTS / f"{name}.wav")], capture_output=True, text=True, encoding="utf8")
        print((r.stdout or r.stderr).strip())
        return r.returncode == 0

    def log(self, word=""):
        """The console since the start, only lines with that word, each kind once with its count."""
        kinds = {}
        for line in self.d.text.splitlines():
            if line.strip() and word.lower() in line.lower():
                first, n = kinds.get(kind(line), (line.strip(), 0))
                kinds[kind(line)] = first, n + 1
        for line, n in kinds.values():
            print(f"{n:5}x {line[:300]}")

    def dummy(self):
        """Something to hit, unseen and unarmed, in front of the hero."""
        self.lua("MMD=CreateUnitByName('npc_dota_creep_badguys_melee',thisEntity:GetAbsOrigin()+thisEntity:GetForwardVector()*130,false,nil,nil,"
                 "DOTA_TEAM_BADGUYS) MMD:AddEffects(32) MMD:SetAttackCapability(0) MMD:SetMoveCapability(0) MMD:SetBaseMaxHealth(90000) "
                 "MMD:SetMaxHealth(90000) MMD:SetHealth(90000) thisEntity:SetBaseAttackTime(0.8)")

    def stop(self):
        self.lua("thisEntity:SetContextThink('mm',nil,0) thisEntity:Stop() if MMD and not MMD:IsNull() then UTIL_Remove(MMD) end MMD=nil")

    def pick(self, frames, first, step, count):
        return [(f, f"{(first + i * step) / 25:.2f} s") for i, f in enumerate(frames[first::step][:count])]

    def sheet(self, scene, tiles, cols, size, moves=None, still=None, whole=False, room=0.5, **more):
        """One picture of the tiles, each with its words, and what is known about the scene."""
        from PIL import Image, ImageDraw
        done = []
        for im, words in tiles:
            if im.size == (W_, H_):
                im = im.crop(((W_ - H_) // 2, 0, (W_ + H_) // 2, H_)) if whole else self.crop(im, room)
            im = im.resize((size, size), Image.LANCZOS)
            ImageDraw.Draw(im).text((8, 6), words, fill="white", stroke_width=2, stroke_fill="black", font_size=18)
            done.append(im)
        out = Image.new("RGB", (cols * size, -(-len(done) // cols) * size))
        for i, im in enumerate(done):
            out.paste(im, (i % cols * size, i // cols * size))
        path = SHOTS / f"{short(self.me)}-{scene}.png"
        out.save(path, compress_level=1)
        for label, frames in (("moves", moves), ("still", still)):
            if frames:
                more[label] = self.motion(frames)
        return self.report(f"{scene} {short(self.me)}", picture=str(path), **more)

    def motion(self, frames):
        """How much each 80 ms changes the picture of the hero: near nothing is a frozen pose."""
        from PIL import ImageChops, ImageStat
        small = [self.crop(f, 0.3).convert("L").resize((200, 200)) for f in frames[::2]]
        return round(statistics.median(ImageStat.Stat(ImageChops.difference(a, b)).mean[0] for a, b in zip(small, small[1:])), 1)

    def report(self, scene, **facts):
        """The facts, and the complaints of the console that a game without mods does not have."""
        self.d.ask()
        told, self.told, kinds = self.d.text[self.told:], len(self.d.text), {}
        for line in told.splitlines():
            if COMPLAINT.search(line) and f"_{OWN.name[5:]}.txt" not in line:  # that language has no texts of its own
                kinds.setdefault(kind(line), line.strip()[:300])
        clean = json.loads(KNOWN.read_text("utf8")) if KNOWN.exists() else {"scenes": [], "errors": []}
        if self.d.mode["mod"] or self.d.mode["item"] or self.d.mode["mods"]:
            facts["new errors"] = [v for k, v in kinds.items() if k not in clean["errors"]]
            if scene not in clean["scenes"]:
                facts["careful"] = "this scene was never run without mods, so Valve's own errors are among the new ones"
        else:
            KNOWN.write_text(json.dumps({"scenes": sorted({scene, *clean["scenes"]}), "errors": sorted({*kinds, *clean["errors"]})}, indent=0), "utf8")
            facts["errors of the game itself"] = f"{len(kinds)} kinds, see log"
        print(f"== {scene}")
        for k, v in facts.items():
            print(f"{k}: " + ("".join("\n  " + x for x in v) or "none" if isinstance(v, list) else str(v)))


COMPLAINT = re.compile(r"fail|error|missing|unable|invalid|assert|not found|no such|can't|cannot|couldn't", re.I)
SPOTS = dict(mid=(0, 0), rad_jungle=(-1500, -4000), rad_forest=(-4500, -1500), dire_jungle=(2500, 3500),
             river_top=(-3000, 3000), river_bot=(3500, -3500), rad_base=(-6500, -6000))


def kind(line):
    return re.sub(r"0x[0-9a-fA-F]+|\d+", "#", line.strip())


def short(name):
    return name.replace("npc_dota_hero_", "")


def full(name):
    heroes = re.findall(r"npc_dota_hero_\w+", game_file("scripts/npc", "npc_heroes"))
    if (hero := "npc_dota_hero_" + short(name)) not in heroes:
        raise ValueError(f"no hero {name}. There are: " + " ".join(sorted(short(h) for h in heroes if h != "npc_dota_hero_base")))
    return hero


def serve(mode):
    """Holds Dota and answers one request at a time, until it is told to stop or nobody asks for a while."""
    dota = None
    try:
        dota = Dota(mode)
        lab = Lab(dota)
        scope = {k: getattr(lab, k) for k in dir(Lab) if not k.startswith("_")} | {
            "lab": lab, "dota": dota, "say": dota.say, "ask": dota.ask, "until": dota.until, "time": time, "re": re, "SHOTS": SHOTS}
        key = os.urandom(16)
        with Listener(("127.0.0.1", 0), authkey=key) as door:
            STATE.write_text(json.dumps({"port": door.address[1], "key": key.hex(), "pid": os.getpid(), "mode": mode}))
            last = [time.time()]

            def idle():
                while dota.alive() and time.time() - last[0] < IDLE:
                    time.sleep(2)
                if dota.closed:
                    return  # the main thread is closing it and still has to answer
                dota.close()
                STATE.unlink(missing_ok=True)
                os._exit(0)
            threading.Thread(target=idle, daemon=True).start()
            while True:
                try:
                    c = door.accept()
                except (OSError, EOFError, AuthenticationError):
                    continue  # somebody only looked whether the door is there
                with c:
                    code = c.recv()
                    if code is None:
                        dota.close()
                        c.send((True, ""))
                        return
                    last[0] = time.time() + 600  # a long step is not idleness
                    out = io.StringIO()
                    try:
                        with contextlib.redirect_stdout(out):
                            exec(compile(code, "<step>", "exec"), scope)
                        ok = True
                    except Exception as e:
                        ok = False
                        at = [f"line {f.lineno}" for f in traceback.extract_tb(e.__traceback__) if f.filename == "<step>"]
                        out.write(f"{type(e).__name__}: {e} {' '.join(at)}\n")
                    c.send((ok, out.getvalue()))
                    last[0] = time.time()
    except Exception:
        STATE.with_suffix(".err").write_text(traceback.format_exc(), "utf8")
        raise
    finally:
        if dota:
            dota.close()
        STATE.unlink(missing_ok=True)


def running():
    try:
        s = json.loads(STATE.read_text())
        socket.create_connection(("127.0.0.1", s["port"]), 1).close()
        return s
    except (OSError, ValueError):
        return None


def request(code):
    s = json.loads(STATE.read_text())
    with Client(("127.0.0.1", s["port"]), authkey=bytes.fromhex(s["key"])) as c:
        c.send(code)
        return c.recv()


# Longer than the lab's own waits, of two Dotas on a slow disk: it closes what did not start, and only then answers.
START = 300


def up(mode):
    s = running()
    if s and s["mode"] == mode:
        return
    if s:
        request(None)
    err = STATE.with_suffix(".err")
    err.unlink(missing_ok=True)
    STATE.unlink(missing_ok=True)  # one that was killed left it, and it would pass for the new one's
    subprocess.Popen([sys.executable, str(HERE / "lab.py"), "serve", json.dumps(mode)], creationflags=0x08000000 | 0x200,
                     stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, close_fds=True)
    end = time.time() + START
    while not STATE.exists():
        if err.exists() or time.time() > end:
            sys.exit(err.read_text("utf8") if err.exists() else f"Dota did not start in {START} s")
        time.sleep(0.05)


def compare(mode, steps):
    """The scenes twice, one above the other. A mod is held to the plain game, --item to the same items read by
    the game itself. The first half is kept until the game is updated, so a new build of the mod costs one start."""
    from PIL import Image, ImageDraw
    items = mode["item"] and not mode["mod"] and not mode["table"]
    held_to = {**mode, "mod": [], "mods": False, "without": [], "table": bool(items), "item": mode["item"] if items else [],
               "built": []}
    if held_to == mode:
        sys.exit("nothing to compare: name a --mod, --mods or --item")
    stamp = (GAME / "dota/pak01_dir.vpk").stat().st_mtime_ns, HERE.joinpath("lab.py").stat().st_mtime_ns
    halves = {n: [] for n in steps}
    for label, m in (("the game's own table" if items else "without the mod", held_to), ("as the app builds it" if items else "with the mod", mode)):
        for name, code in steps.items():
            key = hashlib.sha1(json.dumps([m, code, stamp]).encode()).hexdigest()[:12]
            kept = DOTA_DIR / "kept" / f"{key}.png"
            if m is not held_to or not kept.exists():
                up(m)
                ok, out = request(code)
                print(f"-- {label}\n{out}", end="")
                if not ok:
                    return 1
                kept.parent.mkdir(exist_ok=True)
                shutil.copyfile(re.search(r"(?m)^picture: (.*)", out)[1].strip(), kept)
            halves[name].append((label, Image.open(kept)))
    for name, both in halves.items():
        whole, y = Image.new("RGB", (max(p.width for _, p in both), sum(p.height for _, p in both))), 0
        for label, p in both:
            whole.paste(p, (0, y))
            ImageDraw.Draw(whole).text((8, y + p.height - 30), label, fill="yellow", stroke_width=2, stroke_fill="black", font_size=20)
            y += p.height
        path = SHOTS / f"compare-{name}.png"
        whole.save(path, compress_level=1)
        print(f"compared: {path}")
    return 0


def main(args):
    if args[:1] == ["serve"]:
        return serve(json.loads(args[1]))
    mode, rest = dict(account=False, apart=False, sound=False, mods=False, table=False, mod=[], item=[], without=[]), []
    while args:
        a = args.pop(0)
        if a == "--mod":
            if not args or not Path(args[0]).is_file():
                sys.exit("--mod needs a mod file")
            mode["mod"].append(str(Path(args.pop(0)).resolve()))
        elif a in ("--item", "--without") and args:
            mode[a[2:]].append(args.pop(0))
        elif a in ("--mods", "--apart", "--sound", "--account", "--table"):
            mode[a[2:]] = True
        else:
            rest.append(a)
    # a mod built again is another mod: Dota starts anew with it
    mode["built"] = [Path(f).stat().st_mtime_ns for f in mode["mod"] + ([mm_ci_exe()] if mode["item"] else [])]
    what, *rest = rest or [""]
    against = what == "compare" and rest and rest.pop(0).split(",")
    if against:
        what = against[0]
    if mode["apart"] and mode["account"]:
        sys.exit("--apart is a match of this machine alone, without an account")
    if "rejoin" in (what, *(against or [])) and not mode["apart"]:
        sys.exit("rejoin wants --apart: a match ends when the Dota that holds it leaves")
    if what == "down":
        return running() and request(None) and None
    scenes = dict(stand="for h in {0}: stand(h)", rejoin="for h in {0}: stand(h, True)", walk="for h in {0}: walk(h)", attack="for h in {0}: attack(h)", loadout="loadout(*{0})",
                  cast="cast({0}[0], *map(int, {0}[1:]))", spot="spot(*map(int, {0}))", fps="fps()", say="print(ask(*{0}))", log="log(*{0})")
    if what != "steps" and (what not in scenes or not rest and what not in ("fps", "log")):
        sys.exit(__doc__)
    if what in ("log", "say") and (up_now := running()):
        mode = up_now["mode"]  # they ask about the Dota that is up, whatever it was started with
    if against:
        each = [[x] for x in rest] if not {"cast", "spot"} & {*against} else [rest]
        return compare(mode, {f"{'-'.join(r)}-{s}": scenes[s].format(r) for r in each for s in against})
    up(mode)
    ok, out = request(sys.stdin.read() if what == "steps" else scenes[what].format(rest))
    print(out, end="")
    return int(not ok)


if __name__ == "__main__":
    SHOTS.mkdir(parents=True, exist_ok=True)
    sys.exit(main(sys.argv[1:]))
