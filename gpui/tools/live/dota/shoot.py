"""Films a long list of outfits in Dota and ranks them by how far ours is from Valve's, so nobody has to look at all.

  python tools/live/dota/shoot.py picks.txt [--scenes stand,walk,attack] [--limit 200] [--hours 6] [--per 8]

A line of the list is a hero and what he wears, items by number or name, `@1` for a style:

  earthshaker: 12692@0, 7032      # what follows a # is the outfit's name

`mm-ci pick-audit` writes such a list, picks.txt, beside its report; with --sets it is every set of the game.
Each outfit is filmed twice. Once the game reads it from its own item table, in a match of its own: how Valve means
it to look and move. Then as the app builds it, joining a match that a Dota without mods holds, as on Valve's servers.

target/live-dota/shoot/index.html shows the pairs, the most different first, and grows while it films. A list started
again goes on where it stopped. The number is a hint: idle poses and effects differ between two takes of the same
thing, so look at the top of the page and stop where the pairs start to match. The standing animation's name is no
proof either: the app puts an arcana's motion under the stock one's name, for a server that knows no other."""
import hashlib, html, json, re, shutil, subprocess, sys, time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
from common import DOTA_DIR

OUT = DOTA_DIR / "shoot"
HALVES = {"valve": ["--table"], "ours": ["--apart"]}


def outfits(text):
    """The list's lines as (hero, items, name), each outfit once."""
    seen, out = set(), []
    for line in text.splitlines():
        line, _, name = line.partition("#")
        hero, _, items = line.partition(":")
        items = [i.strip() for i in items.split(",") if i.strip()]
        key = (hero.strip(), tuple(items))
        if key[0] and items and key not in seen:
            seen.add(key)
            out.append((key[0], items, name.strip()))
    return out


def rounds(jobs, per):
    """Groups of outfits of different heroes: one Dota wears them all, and a start costs more than a picture."""
    left = list(jobs)
    while left:
        group, heroes = [], set()
        for job in left:
            if job[0] not in heroes and len(group) < per:
                heroes.add(job[0])
                group.append(job)
        left = [j for j in left if j not in group]
        yield group


def name_of(job):
    return f"{job[0]}-{hashlib.sha1(json.dumps(job[1]).encode()).hexdigest()[:10]}"


def difference(a, b):
    """How far two sheets are apart, 0 to 100: by the colours of each tile and by its blurred picture, the worse."""
    from PIL import Image, ImageChops, ImageStat
    a, b = (Image.open(p).convert("RGB") for p in (a, b))
    if a.size != b.size:
        return 100.0
    side = a.width // 5 if a.width % 5 == 0 and a.width // 5 == 300 else a.width // 4
    worst = 0.0
    for y in range(0, a.height, side):
        for x in range(0, a.width, side):
            one, two = (p.crop((x, y, x + side, y + side)) for p in (a, b))
            hists = [p.quantize(64, palette=PALETTE()).histogram()[:64] for p in (one, two)]
            colours = sum(abs(m - n) for m, n in zip(*hists)) / 2 / side ** 2 * 100
            small = [p.resize((12, 12), Image.BOX) for p in (one, two)]
            blurred = sum(ImageStat.Stat(ImageChops.difference(*small)).mean) / 3 / 2.55
            worst = max(worst, colours, blurred * 2)
    return round(worst, 1)


def PALETTE(kept=[]):
    from PIL import Image
    if not kept:
        p = Image.new("P", (1, 1))
        p.putpalette([v * 85 for r in range(4) for g in range(4) for b in range(4) for v in (r, g, b)])
        kept.append(p)
    return kept[0]


def pose(words):
    """The animation a standing hero plays. A hero has a few to pick from, `idle` and `idle_v2`: they count as one."""
    at = re.search(r"(?m)^sequence: (\S+)", words)
    return at and re.sub(r"(_?(v|alt|rare|0)?_?\d*|_anim)$", "", at[1])


def film(flags, group, scene):
    """One scene of every hero of the group; what the lab said of each, by hero."""
    if not group:
        return {}, ""
    items = [x for _, worn, _ in group for i in worn for x in ("--item", i)]
    try:
        r = subprocess.run([sys.executable, str(HERE / "lab.py"), *flags, *items, scene, *(h for h, _, _ in group)],
                           capture_output=True, encoding="utf8", errors="replace", timeout=120 + 60 * len(group))
        said = r.stdout + r.stderr
    except subprocess.TimeoutExpired as e:
        said = f"no answer in {e.timeout:.0f} s"
    found = {}
    for hero, _, _ in group:
        at = re.search(rf"(?ms)^(?:== )?{scene} {re.escape(hero)}\b.*?(?=^(?:== )?{scene} |\Z)", said)
        picture = at and re.search(r"(?m)^\s*picture: (.*)", at[0])
        if picture and Path(picture[1].strip()).exists():
            found[hero] = (Path(picture[1].strip()), at[0].strip())
    # an item the builder has no slot for, a persona's selector, stops the whole group: the rest goes without it
    if unknown := re.search(r'no item or set is called "([^"]+)"', said):
        rest = [j for j in group if unknown[1] not in [i.rpartition("@")[0] or i for i in j[1]]]
        if len(rest) < len(group):
            found, more = film(flags, rest, scene)
            said = f"{unknown[0]}\n{more}" if len(rest) else unknown[0]
    return found, said


def filmed(job):
    """Filmed whole, or with an item the lab cannot put on: another try would answer the same."""
    f = OUT / f"{name_of(job)}.json"
    failed = f.exists() and json.loads(f.read_text("utf8"))["failed"]
    return f.exists() and (not failed or "no item or set is called" in failed)


def shoot(todo, scenes):
    """Films the group and says whether the lab showed anything of it."""
    took = {name_of(j): {"hero": j[0], "items": j[1], "name": j[2], "scenes": {}} for j in todo}
    failed = {}
    for half, flags in HALVES.items():
        for scene in scenes:
            found, said = film(flags, todo, scene)
            for job in todo:
                n = name_of(job)
                if job[0] not in found:
                    failed.setdefault(n, f"{half} {scene}: {said[-600:]}")
                    continue
                picture, words = found[job[0]]
                kept = OUT / f"{n}-{scene}-{half}.png"
                shutil.copyfile(picture, kept)
                took[n]["scenes"].setdefault(scene, {})[half] = words
    for n, t in took.items():
        for scene, halves in t["scenes"].items():
            if len(halves) == 2:
                halves["apart"] = difference(*(OUT / f"{n}-{scene}-{h}.png" for h in HALVES))
        t["failed"] = failed.get(n)
        t["score"] = max([s.get("apart", 0) for s in t["scenes"].values()], default=0)
        poses = [pose(t["scenes"].get("stand", {}).get(h, "")) for h in HALVES]
        if all(poses) and poses[0] != poses[1]:
            t["pose"] = f"{poses[1]} in place of {poses[0]}"
        (OUT / f"{n}.json").write_text(json.dumps(t, ensure_ascii=False), "utf8")
    return any(t["scenes"] for t in took.values()) or all(filmed(j) for j in todo)


def page(jobs):
    """The page of what is filmed so far."""
    done = [(n, json.loads(f.read_text("utf8"))) for n in map(name_of, jobs) if (f := OUT / f"{n}.json").exists()]
    done.sort(key=lambda d: (d[1]["failed"] is None, -d[1]["score"]))
    rows = []
    for n, t in done:
        shots = "".join(
            f"<h3>{s}: {h.get('apart', '-')}</h3>" + "".join(
                f"<figure><figcaption>{'Valve' if half == 'valve' else 'the app, on a server without mods'}</figcaption>"
                f"<img loading=lazy src='{n}-{s}-{half}.png'><pre>{html.escape(h[half])}</pre></figure>" for half in HALVES if half in h)
            for s, h in t["scenes"].items())
        bad = f"<pre class=bad>{html.escape(t['failed'])}</pre>" if t["failed"] else ""
        title = f"{t['score']} {t['hero']}: {t['name'] or ', '.join(t['items'])}" + (f" - stands in {t['pose']}" if t.get("pose") else "")
        rows.append(f"<details{' open' if len(rows) < 20 else ''}><summary>{html.escape(title)}</summary>"
                    f"<p>--item {html.escape(' --item '.join(t['items']))}</p>{bad}{shots}</details>")
    head = ("<!doctype html><meta charset=utf8><title>Outfits</title><style>body{background:#181818;color:#ddd;font:15px sans-serif}"
            "img{max-width:100%}figure{margin:4px 0}summary{font-size:18px;padding:6px;cursor:pointer}pre{color:#999;white-space:pre-wrap}.bad{color:#f88}</style>")
    (OUT / "index.html").write_text(f"{head}<p>{len(done)} of {len(jobs)} outfits, the most different first</p>{''.join(rows)}", "utf8")
    return len(done)


def main(args):
    said = {"--scenes": "stand,walk,attack", "--limit": "0", "--hours": "0", "--per": "8"}
    lists = []
    while args:
        a = args.pop(0)
        if a in said and args:
            said[a] = args.pop(0)
        else:
            lists.append(a)
    if not lists or any(not Path(f).is_file() for f in lists):
        sys.exit(__doc__)
    jobs = [j for f in lists for j in outfits(Path(f).read_text("utf8"))]
    jobs = jobs[:int(said["--limit"]) or None]
    OUT.mkdir(parents=True, exist_ok=True)
    end = time.time() + float(said["--hours"]) * 3600 if float(said["--hours"]) else None
    started = time.time()
    down = [sys.executable, str(HERE / "lab.py"), "down"]
    for group in rounds([j for j in jobs if not filmed(j)], int(said["--per"])):
        if end and time.time() > end:
            break
        if not shoot(group, said["--scenes"].split(",")):
            subprocess.run(down, capture_output=True)
            time.sleep(10)
            if not shoot(group, said["--scenes"].split(",")):
                page(jobs)
                sys.exit(f"Dota shows nothing, twice: {json.loads((OUT / f'{name_of(group[0])}.json').read_text('utf8'))['failed']}")
        print(f"{page(jobs)} of {len(jobs)}, {time.time() - started:.0f} s", flush=True)
    page(jobs)
    subprocess.run(down, capture_output=True)
    print(f"page: {OUT / 'index.html'}")


if __name__ == "__main__":
    main(sys.argv[1:])
