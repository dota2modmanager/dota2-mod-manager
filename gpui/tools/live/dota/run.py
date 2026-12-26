"""One check in Dota out of sight: starts it on a hidden desktop, runs your steps, always closes it.

  python tools/live/dota/run.py <prefix> < steps.py

The steps are Python, run once the menu takes commands. They have:
  vc("cmd", ..., wait=1.5)    console commands; answers what the game printed
  match()                     a local match with cheats and no creeps, the camera on the middle of the map
  unit("npc_dota_hero_axe")   that unit alone in the middle, the last one gone
  hero("npc_dota_hero_axe")   a new match played as this hero, who stands at his base by day
  close(yaw=0, distance=300)  the camera beside your hero, as the game's Inspect Hero key puts it; `yaw`
                              turns the hero in degrees, close(None) goes back to the player's camera
  around("name", 4)           close shots of your hero from that many sides: <prefix>-name-0.png and on
  shot("name", "cmd", ...)    commands, then <prefix>-name.png
  until("text", seconds)      waits for the text in the game's log, from the last match on
  lua("code")                 Lua on your hero, `thisEntity` (single quotes only); answers what the game printed
  film("name", 3, "cmd", ...) that many seconds of the game after the commands: a list of pictures, 25 to a
                              second of the game, and with --sound also <prefix>-name.wav
  attack()                    whether your hero swings as he hits a dummy: <prefix>-attack.png and the verdict
  cast(0)                     levels that ability of your hero and casts it, on the dummy if it is aimed; give
                              it to film: film("q", 3, cast(0))
  hear("mod.wav", "name")     whether a sound is in the sound of that film (needs --sound and `mm-ci`)
  fps()                       the game's own frame rate over seven places of the map, in a paused match()
Example:
  hero("npc_dota_hero_mars")
  around("mars")

--vpk my_mod.vpk after the prefix puts that mod into a free slot of the game's language folder and takes
it out at the end. The app makes that folder when it installs its first mod.

--sound after the prefix gives the game its sound and mutes it in Windows' volume mixer: films get the
sound, the speakers do not.

Steam must be running. MM_TEST_GAME names the game folder: give it a sandbox copy with your mods."""
import json, os, re, shutil, socket, statistics, subprocess, sys, time, wave, winreg
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
from common import GAME, DOTA_DIR
from hidden import Hidden
from mute import mute

# A hidden desktop shows no window, so the engine takes its own for covered and stops drawing at the
# first frame it presents. It draws on when it presents none, and `screenshot` reads the frame anyway.
FLAGS = """-tools -vconsole -novid -nosound -condebug -insecure -windowed -noborder -w 1280 -h 720
+engine_no_focus_sleep 0 +r_always_render_all_windows 1 +r_force_no_present 1""".split()
if len(sys.argv) < 2:
    sys.exit(__doc__)
prefix, extra, began = os.path.abspath(sys.argv[1]), sys.argv[2:], time.time()
if "--online" in extra:  # Valve's servers take no game started with -tools
    extra.remove("--online")
    FLAGS = [f for f in FLAGS if f != "-tools"]
mod = None
if "--vpk" in extra:
    i = extra.index("--vpk")
    if len(extra) < i + 2 or not Path(extra[i + 1]).is_file():
        sys.exit("--vpk needs a mod file")
    mod = Path(extra[i + 1])
    del extra[i:i + 2]
    if "-language" not in extra:
        extra += ["-language", "russian"]
    folder = GAME / ("dota_" + extra[extra.index("-language") + 1])
    if not (folder / "gameinfo.gi").exists():
        sys.exit(f"no {folder}: install any mod with the app first")
    slot = next(p for n in range(2, 100) if not (p := folder / f"pak{n:02}_dir.vpk").exists())
SOUND = "--sound" in extra
if SOUND:
    extra.remove("--sound")
    # the tools' file system refuses to write a .wav
    FLAGS = [f for f in FLAGS if f not in ("-nosound", "-tools")] + ["+volume", "0"]
shown, me, near, turned, seen = None, None, False, 0, 0
steps, log = sys.stdin.read(), GAME / "dota" / "console.log"


def port_open():
    try:
        socket.create_connection(("127.0.0.1", 29000), 1).close()
        return True
    except OSError:
        return False


def tool(name, *args):
    return subprocess.run([sys.executable, str(HERE / name), *args], capture_output=True, text=True, encoding="utf8", errors="replace").stdout


def vc(*commands, wait=1.5):
    return tool("vc.py", "--wait", str(wait), *commands)


def until(text, seconds):
    end = time.time() + seconds
    while time.time() < end:
        if log.exists() and log.stat().st_mtime >= began:
            with log.open("rb") as f:
                f.seek(seen)
                if text in f.read().decode("utf8", "replace"):
                    return True
        if game.wait(0.3) is not None:
            raise SystemExit("Dota closed by itself")
    raise SystemExit(f"not in the log after {seconds} s: {text}")


def picking():
    """A new match, up to the point where the game takes a pick: sooner, it is lost."""
    global seen, shown, me, near, turned
    vc("disconnect", wait=1)
    seen, shown, me, near, turned = log.stat().st_size, None, None, False, 0
    vc("sv_cheats 1", "dota_creeps_no_spawning 1", "map dota", wait=0.5)
    until("C:Gamerules: entering state 'DOTA_GAMERULES_STATE_HERO_SELECTION'", 60)


def match():
    picking()
    vc("jointeam good", "dota_select_hero npc_dota_hero_axe", "dota_dev forcegamestart", wait=3)
    vc("dota_kill_creeps", "dota_all_vision 1", "dota_camera_distance 600")


def hero(name):
    # forcegamestart leaves the player with no hero, so the planning goes by at twelve times the speed
    global me
    picking()
    vc("jointeam good", f"dota_select_hero {name}", "host_timescale 12", wait=0.5)
    until("C:Gamerules: entering state 'DOTA_GAMERULES_STATE_PRE_GAME'", 30)
    time.sleep(1)
    vc("host_timescale 1", "dota_all_vision 1", "dota_hud_healthbars 0", "dota_hide_cursor 1", "dota_camera_center",
       "dota_hud_hide_mainhud 1", "dota_hud_hide_minimap 1", "dota_hud_hide_topbar 1", "dota_daynightcycle_pause 1",
       "dota_daynightcycle_toggle", "dota_ambient_creatures 0", "r_grass_quality 0")
    me = name


def close(yaw=0, distance=300):
    global near, turned
    if (yaw is not None) != near:  # the command turns the view on and off
        near = not near
        vc(f"dota_camera_hero_inspector_dist_max {distance}", "inspectheroinworld", wait=1.5)
    if near:
        # ent_setang does not hold: the hero turns back to where he was told to look
        turn, turned = yaw - turned, yaw
        vc(f"dota_camera_hero_inspector_dist_max {distance}",
           f'ent_fire {me} RunScriptCode "thisEntity:SetForwardVector(RotatePosition(Vector(0,0,0),'
           f'QAngle(0,{turn},0),thisEntity:GetForwardVector()))"', wait=1)


def around(name, sides=4, distance=300):
    for i in range(sides):
        close(i * 360 // sides, distance)
        shot(f"{name}-{i}")


def unit(name):
    global shown
    vc(*([f"ent_fire {shown} kill"] if shown else []), f"dota_create_unit {name}", wait=3)
    shown = name


def shot(name, *commands):
    out = Path(f"{prefix}-{name}.png")
    out.unlink(missing_ok=True)
    tool("shot.py", str(out), *commands)
    print(out if out.exists() else f"no screenshot: {name}", flush=True)


def lua(code, wait=0.5):
    return vc(f'ent_fire {me} RunScriptCode "{code}"', wait=wait)


def film(name, seconds, *commands):
    from PIL import Image
    tag = f"mmfilm_{name}"
    if SOUND:  # once the game lost it at the start, and its films were silent
        vc("volume 1", wait=0.3)
    vc(*commands, f"startmovie {tag} jpg {'wav ' if SOUND else ''}jpeg_quality 90 framerate 25 no_unique_dir", wait=0.2)
    pictures, end = lambda: sorted((GAME / "dota").glob(tag + "*.jpg")), time.time() + 60
    while len(pictures()) < seconds * 25 and time.time() < end and game.wait(0.1) is None:
        pass
    vc("endmovie", wait=1)
    frames = []
    for i, f in enumerate(pictures()):
        if i < seconds * 25:
            with Image.open(f) as im:
                frames.append(im.convert("RGB"))
        f.unlink()
    for f in (GAME / "dota").glob(tag + "*.wav"):
        shutil.move(f, f"{prefix}-{name}.wav")
    if len(frames) < seconds * 25:
        raise SystemExit(f"{name}: the game filmed {len(frames)} pictures of {round(seconds * 25)}")
    return frames


def dummy():
    lua("if not (MMD and not MMD:IsNull()) then MMD=CreateUnitByName('npc_dota_hero_target_dummy',thisEntity:GetAbsOrigin()"
        "+thisEntity:GetForwardVector()*150,true,nil,nil,DOTA_TEAM_BADGUYS) end", wait=1)


def cast(slot):
    dummy()
    lua(f"local a=thisEntity:GetAbilityByIndex({slot}) a:SetLevel(1) thisEntity:SetMana(9999) a:EndCooldown()")
    # one line: the film starts with the cast
    return (f'ent_fire {me} RunScriptCode "local a=thisEntity:GetAbilityByIndex({slot}) local b=a:GetBehaviorInt() '
            "if bit.band(b,8)~=0 then thisEntity:CastAbilityOnTarget(MMD,a,0) elseif bit.band(b,16)~=0 then "
            'thisEntity:CastAbilityOnPosition(MMD:GetAbsOrigin(),a,0) else thisEntity:CastAbilityNoTarget(a,0) end"')


def swing(frames):
    """The middle of how much each 80 ms changes the picture round the hero."""
    from PIL import ImageChops, ImageStat
    parts = [f.convert("L").crop((400, 150, 880, 720)) for f in frames[::2]]
    return statistics.median(ImageStat.Stat(ImageChops.difference(a, b)).mean[0] for a, b in zip(parts, parts[1:]))


def attack():
    dummy()
    close(0, 300)
    vc("r_drawparticles 0", wait=0.5)
    lua("thisEntity:SetIdleAcquire(false) thisEntity:SetAcquisitionRange(0) thisEntity:Stop()", wait=2)
    still = swing(film("still", 3))
    lua("thisEntity:SetBaseAttackTime(0.6) thisEntity:MoveToTargetToAttack(MMD)", wait=2)  # one swing after another
    frames = film("attack", 3)
    vc("r_drawparticles 1", wait=0.2)
    lua("thisEntity:Stop()")
    moved = swing(frames)
    from PIL import Image
    small = [f.resize((320, 180)) for f in frames[::5]]
    out = Image.new("RGB", (320 * 5, 180 * 3))
    for i, f in enumerate(small):
        out.paste(f, (i % 5 * 320, i // 5 * 180))
    out.save(f"{prefix}-attack.png")
    print(json.dumps({"attack": round(moved, 2), "still": round(still, 2)}), flush=True)
    return moved, still


def hear(sound, name):
    with wave.open(f"{prefix}-{name}.wav") as w:
        if not any(w.readframes(w.getnframes())):
            raise SystemExit(f"{name}: the film has no sound at all, so it proves nothing")
    tool = os.environ.get("MM_CI") or HERE.parents[2] / "target" / "release" / "mm-ci"
    r = subprocess.run([str(tool), "hear", str(sound), f"{prefix}-{name}.wav"], capture_output=True, text=True, encoding="utf8")
    print((r.stdout or r.stderr).strip(), flush=True)
    return r.returncode == 0


SPOTS = dict(mid=(0, 0), rad_jungle=(-1500, -4000), rad_forest=(-4500, -1500), dire_jungle=(2500, 3500),
             river_top=(-3000, 3000), river_bot=(3500, -3500), rad_base=(-6500, -6000))


def fps():
    vc("fps_max 999", "cl_showfps 2", "dota_all_vision 1", "dota_pause", wait=2)
    rates = {}
    for spot, (x, y) in SPOTS.items():
        vc(f"dota_camera_set_lookatpos {x} {y}", wait=2)
        vc("cl_resetfps", wait=5)
        found = re.findall(r"([\d.]+) fps", vc("cl_printfps", wait=0.7))
        rates[spot] = float(found[-1]) if found else None
    vc("cl_showfps 0", "dota_pause", wait=0.3)
    print(json.dumps(rates), flush=True)
    return rates


def profile():
    """The settings of every Steam account on this computer that Dota writes as it closes."""
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, r"Software\Valve\Steam") as k:
        users = Path(winreg.QueryValueEx(k, "SteamPath")[0]) / "userdata"
    files = [f for n in ("machine_convars.vcfg", "video.txt", "video_tools.txt") for f in users.glob("*/570/local/cfg/" + n)]
    return {f: f.read_bytes() for f in files}


def own_settings():
    """The player's own gameplay settings that the steps name. Dota keeps these in Steam's cloud, where
    a file put back is not enough: the game itself has to be told the old values before it closes."""
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, r"Software\Valve\Steam") as k:
        users = Path(winreg.QueryValueEx(k, "SteamPath")[0]) / "userdata"
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, r"Software\Valve\Steam\ActiveProcess") as k:
        cfg = users / str(winreg.QueryValueEx(k, "ActiveUser")[0]) / "570" / "local" / "cfg"
    read = lambda name: re.findall(r'^\s*"(.+?)"\s+"(.*)"\s*$', (cfg / name).read_text("utf8", "replace"), re.M) if (cfg / name).exists() else []
    told = steps + Path(__file__).read_text("utf8")
    back = [f'{k} "{v}"' for k, v in read("user_convars_0_slot0.vcfg") if re.search(rf"\b{re.escape(k)}\b", told)]
    if re.search(r"\b(un)?bind", steps):
        back += ["unbindall"] + [f'bind "{k}" "{v}"' for k, v in read("user_keys_0_slot0.vcfg")]
    return back


if port_open():
    sys.exit("Dota with -vconsole already runs: close it first")
os.environ.update(SteamAppId="570", SteamGameId="570")
exe = GAME / "bin" / "win64" / "dota2.exe"
# This Dota is signed in to the same account as the player's own: its size, sound and frame limit
# would be waiting in the player's next game. A run that was killed leaves its copies there.
kept, game, own = profile(), None, own_settings()
copies = DOTA_DIR / f"profile-{int(began)}"
for f, data in kept.items():
    copy = copies / f.parts[-5] / f.name
    copy.parent.mkdir(parents=True, exist_ok=True)
    copy.write_bytes(data)
try:
    if mod:
        shutil.copyfile(mod, slot)
        print("mod in", slot, flush=True)
    game = Hidden([exe, *FLAGS, *extra], exe.parent)
    (DOTA_DIR / "pid").write_text(str(game.p.pid))
    until("Host activate: Idle", 90)  # commands sent before it are lost
    if SOUND:
        if not mute(game.p.pid, True):
            raise SystemExit("Dota is not in the volume mixer, so it cannot be muted")
    exec(steps)
finally:
    if game and game.wait(0) is None:
        if SOUND:  # Windows remembers a muted program for its next start
            vc("volume 0", wait=0.3)
            try:
                mute(game.p.pid, False)
            except OSError as e:
                print("still muted in the volume mixer:", e)
        if own:
            vc(*own, wait=0.5)
        vc("quit", wait=1)
        if game.wait(10) is None:
            game.kill()
            game.wait(10)
    for f, data in kept.items():
        if f.read_bytes() != data:
            f.write_bytes(data)
    shutil.rmtree(copies)
    if mod:
        slot.unlink(missing_ok=True)
        print("mod taken out")
    print("closed after %.0f s" % (time.time() - began))
