"""Draw a font with code: a TrueType file out of plain Python, nothing to install.

    from font import Font, SKELETON, lines
    f = Font("Tape", cap=700)                 # cap: the height of a capital, in units of 1000
    f.glyph("A", 560, [[(x, y), ...], ...])   # the width it takes, and closed shapes
    f.save("tape.ttf")

Shapes are lists of corners, y up from the line the letters stand on. Shapes of one letter may lie
over each other. A hole is a shape given to `holes`. SKELETON has the centre lines of every letter
the interface needs (Latin, Cyrillic, digits, signs) on a grid 4 wide and 6 high: put your own
stroke on them, or draw letters of your own in the same form.
Then: modkit font tape.ttf --out tape.zip
"""
import struct

# "x,y x,y|x,y x,y": strokes of a letter, on a grid where a capital is 6 high
SKELETON = {
    "A": "0,0 2,6 4,0|0.8,2.2 3.2,2.2", "B": "0,0 0,6 2.6,6 3.6,4.8 2.4,3.3 0,3.3|2.4,3.3 4,1.7 2.8,0 0,0",
    "C": "4,5 2.6,6 1,5.6 0,3.4 0.4,1 2,0 4,1", "D": "0,0 0,6 2,6 4,4 4,2 2,0 0,0",
    "E": "4,6 0,6 0,0 4,0|0,3.1 3,3.1", "F": "4,6 0,6 0,0|0,3.1 3,3.1",
    "G": "4,5 2.6,6 1,5.6 0,3.4 0.4,1 2,0 4,1 4,2.8 2.3,2.8", "H": "0,0 0,6|4,0 4,6|0,3.1 4,3.1",
    "I": "0,0 0,6", "J": "3,6 3,1.4 1.8,0 0,1", "K": "0,0 0,6|4,6 0,2.6|1.3,3.6 4,0", "L": "0,6 0,0 3.6,0",
    "M": "0,0 0.4,6 2.5,2 4.6,6 5,0", "N": "0,0 0,6 4,0 4,6", "O": "2,6 0,3.2 2,0 4,2.8 2,6",
    "P": "0,0 0,6 2.6,6 4,4.5 2.6,2.8 0,2.8", "Q": "2,6 0,3.2 2,0 4,2.8 2,6|2.4,1.6 4.2,-0.4",
    "R": "0,0 0,6 2.6,6 4,4.5 2.6,2.8 0,2.8|1.6,2.8 4,0", "S": "4,5.2 2.4,6 0.4,4.9 0.6,3.6 3.5,2.5 3.8,1.2 2,0 0,0.9",
    "T": "0,6 4.2,6|2.1,6 2.1,0", "U": "0,6 0,1.4 1.6,0 4,1.4 4,6", "V": "0,6 2,0 4,6", "W": "0,6 1.3,0 2.6,4 3.9,0 5.2,6",
    "X": "0,0 4,6|0,6 4,0", "Y": "0,6 2,3 4,6|2,3 2,0", "Z": "0,6 4,6 0,0 4,0",
    "0": "2,6 0.2,4.6 0,1.6 1.8,0 3.8,1.5 3.8,4.6 2,6", "1": "0,4.6 1.6,6 1.6,0", "2": "0,4.8 1.8,6 3.8,4.8 3.4,3.2 0,0 4,0",
    "3": "0,6 3.8,6 1.8,3.6 3.8,2.2 3,0.4 1.6,0 0,0.8", "4": "3,0 3,6 0,2 4.2,2", "5": "3.8,6 0.4,6 0.2,3.5 2.4,3.8 3.9,2.2 2.6,0.2 0,0.4",
    "6": "3.4,6 1.2,4.4 0,2 1.6,0 3.8,1.4 2.8,3.2 0.3,2.6", "7": "0,6 4,6 1.4,0", "8": "2,3.3 0.3,4.8 2,6 3.7,4.8 2,3.3 0,1.6 2,0 4,1.6 2,3.3",
    "9": "0.6,0 2.8,1.6 4,4 2.4,6 0.2,4.6 1.2,2.8 3.7,3.4",
    "Б": "3.8,6 0,6 0,0 2.8,0 4,1.7 2.6,3.3 0,3.3", "Г": "0,0 0,6 3.8,6", "Д": "0,-1 0,0 4.6,0 4.6,-1|0.7,0 1.6,6 3.9,6 3.9,0",
    "Ж": "2.6,0 2.6,6|0,6 2.6,3.1 5.2,6|0,0 2.6,3.1 5.2,0", "З": "0,5.3 2,6 3.7,4.8 1.6,3.3 3.9,1.7 2,0 0,0.8",
    "И": "0,6 0,0 4,6 4,0", "Л": "0,0 1,1 1.5,6 4,6 4,0", "П": "0,0 0,6 4,6 4,0", "У": "0,6 2,2.8|4,6 1,0",
    "Ф": "2.4,-0.3 2.4,6.3|2.4,5.3 0,3.2 2.4,1 4.8,3.2 2.4,5.3", "Ц": "0,6 0,0 4.5,0 4.5,-1|3.8,6 3.8,0", "Ч": "0,6 0,3.4 1,2.6 3.8,3|3.8,6 3.8,0",
    "Ш": "0,6 0,0 5.2,0 5.2,6|2.6,6 2.6,0", "Щ": "0,6 0,0 5.9,0 5.9,-1|2.6,6 2.6,0|5.2,6 5.2,0", "Ъ": "0,6 1.2,6 1.2,0 3.6,0 4.6,1.7 3.6,3.2 1.2,3.2",
    "Ы": "0,6 0,0 2,0 3,1.7 2,3.2 0,3.2|4.4,6 4.4,0", "Ь": "0,6 0,0 2.6,0 3.8,1.7 2.6,3.2 0,3.2", "Э": "0,5.2 1.6,6 3.6,4.8 4,3 3.4,1 1.6,0 0,0.8|1.2,3.1 4,3.1",
    "Ю": "0,0 0,6|0,3.1 1.4,3.1|3.4,6 1.4,3.2 3.4,0 5.4,2.8 3.4,6", "Я": "4,0 4,6 1.4,6 0,4.5 1.4,2.8 4,2.8|2.4,2.8 0,0",
    "І": "0,0 0,6", "Є": "4,5 2.6,6 1,5.6 0,3.4 0.4,1 2,0 4,1|0,3.1 2.8,3.1", "Ґ": "0,0 0,6 3.6,6 3.6,7.2",
    ".": "0,0 0,0.3", ",": "0.5,0.3 0,-1", ":": "0,0.6 0,0.9|0,3.3 0,3.6", ";": "0.5,0.6 0,-0.8|0.5,3.3 0.5,3.6", "!": "0,0 0,0.3|0,1.8 0,6",
    "?": "0,5 1.6,6 3.4,4.8 1.7,3 1.7,1.8|1.7,0 1.7,0.3", "-": "0,2.8 2.2,2.8", "–": "0,2.8 3.4,2.8", "—": "0,2.8 5,2.8", "_": "0,-0.8 4,-0.8",
    "+": "0,2.8 3.4,2.8|1.7,1.1 1.7,4.5", "=": "0,2 3.4,2|0,3.8 3.4,3.8", "/": "0,-0.5 2.6,6.5", "\\": "0,6.5 2.6,-0.5", "|": "0,-1 0,7",
    "(": "1.2,7 0,4.6 0,1.4 1.2,-1", ")": "0,7 1.2,4.6 1.2,1.4 0,-1", "[": "1.2,7 0,7 0,-1 1.2,-1", "]": "0,7 1.2,7 1.2,-1 0,-1",
    "%": "0,0 4.6,6|0.9,6 0,5 0.9,4 1.8,5 0.9,6|3.7,2 2.8,1 3.7,0 4.6,1 3.7,2", "'": "0,4.8 0,6", "\"": "0,4.8 0,6|1.1,4.8 1.1,6", "’": "0,4.8 0.4,6",
    "“": "0.4,4.8 0,6|1.5,4.8 1.1,6", "”": "0,4.8 0.4,6|1.1,4.8 1.5,6", "«": "1.2,4.4 0,2.8 1.2,1.2|2.6,4.4 1.4,2.8 2.6,1.2", "»": "0,4.4 1.2,2.8 0,1.2|1.4,4.4 2.6,2.8 1.4,1.2",
    "<": "3,5 0,2.8 3,0.6", ">": "0,5 3,2.8 0,0.6", "*": "1.5,3.4 1.5,6|0.3,4 2.7,5.4|0.3,5.4 2.7,4", "#": "1,0 1.6,6|2.8,0 3.4,6|0,2 4,2|0.3,4 4.3,4",
    "&": "4,0 0.8,4.8 1.9,6 2.9,4.8 0.2,2 1.4,0 4,2.4", "@": "3.4,2 2,1.8 1.6,3.6 3.2,4 3.4,2 4.8,2.4 4.6,5 2.4,6 0,4 0.4,1 2.6,-0.2 4.4,0.4",
    "$": "4,5.2 2.4,6 0.4,4.9 0.6,3.6 3.5,2.5 3.8,1.2 2,0 0,0.9|2,-0.8 2,6.8", "•": "0,2.6 0,3.1", "×": "0,1.4 2.8,4.2|0,4.2 2.8,1.4", "…": "0,0 0,0.3|1.6,0 1.6,0.3|3.2,0 3.2,0.3",
}
SKELETON.update({c: SKELETON[l] for c, l in zip("АВЕКМНОРСТХ", "ABEKMHOPCTX")})
SKELETON["Ё"] = SKELETON["E"] + "|1,7.2 1,7.5|3,7.2 3,7.5"
SKELETON["Й"] = SKELETON["И"] + "|1,7.4 2,6.9 3,7.4"
SKELETON["Ї"] = "0.6,0 0.6,6|0,7.2 0,7.5|1.2,7.2 1.2,7.5"


def lines(char):
    """The strokes of a letter, lists of points on the grid."""
    return [[tuple(map(float, p.split(","))) for p in s.split()] for s in SKELETON[char].split("|")]


def _area(shape):
    return sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(shape, shape[1:] + shape[:1]))


class Font:
    def __init__(self, name, cap=700, space=260):
        self.name, self.cap, self.glyphs = name, cap, {" ": (space, []), "\u00a0": (space, [])}

    def glyph(self, char, width, shapes, holes=()):
        """A letter: the width it takes on the line, its shapes and the holes in them."""
        turned = [s if _area(s) < 0 else s[::-1] for s in map(list, shapes)]
        turned += [s if _area(s) > 0 else s[::-1] for s in map(list, holes)]
        self.glyphs[char] = (round(width), [[(round(x), round(y)) for x, y in s] for s in turned if len(s) > 2])

    def small_capitals(self, scale=0.76):
        """Small letters that were not drawn become the capitals, smaller."""
        for c, (w, shapes) in list(self.glyphs.items()):
            low = c.lower()
            if len(low) == 1 and low not in self.glyphs:
                self.glyphs[low] = (round(w * scale), [[(round(x * scale), round(y * scale)) for x, y in s] for s in shapes])

    def save(self, path):
        chars = sorted(self.glyphs)
        box = [(60, 0), (60, self.cap), (440, self.cap), (440, 0)]
        all_ = [(500, [box])] + [self.glyphs[c] for c in chars]
        glyf, loca, hmtx, corners, most = b"", [0], b"", [], (0, 0)
        for width, shapes in all_:
            pts = [p for s in shapes for p in s]
            x0 = min((p[0] for p in pts), default=0)
            hmtx += struct.pack(">Hh", width, x0)
            if pts:
                bounds = (x0, min(p[1] for p in pts), max(p[0] for p in pts), max(p[1] for p in pts))
                corners.append(bounds)
                most = (max(most[0], len(pts)), max(most[1], len(shapes)))
                ends, n = b"", -1
                for s in shapes:
                    n += len(s)
                    ends += struct.pack(">H", n)
                xs = [b - a for a, b in zip([0] + [p[0] for p in pts], [p[0] for p in pts])]
                ys = [b - a for a, b in zip([0] + [p[1] for p in pts], [p[1] for p in pts])]
                # 0x40: the shapes lie over each other
                one = struct.pack(">hhhhh", len(shapes), *bounds) + ends + b"\0\0" + b"\x41" + b"\x01" * (len(pts) - 1)
                one += struct.pack(f">{len(pts)}h", *xs) + struct.pack(f">{len(pts)}h", *ys)
                glyf += one + b"\0" * (-len(one) % 4)
            loca.append(len(glyf))
        x0, y0 = min(c[0] for c in corners), min(c[1] for c in corners)
        x1, y1 = max(c[2] for c in corners), max(c[3] for c in corners)
        widest = max(w for w, _ in all_)
        up, down = max(950, y1), min(-250, y0)
        runs = []
        for i, c in enumerate(map(ord, chars), 1):
            if runs and c == runs[-1][1] + 1:
                runs[-1][1] = c
            else:
                runs.append([c, c, i])
        runs.append([0xFFFF, 0xFFFF, 0])
        n = len(runs)
        top = 1
        while top * 2 <= n:
            top *= 2
        sub = struct.pack(">HHHH", n * 2, top * 2, top.bit_length() - 1, (n - top) * 2)
        sub += b"".join(struct.pack(">H", r[1]) for r in runs) + b"\0\0" + b"".join(struct.pack(">H", r[0]) for r in runs)
        sub += b"".join(struct.pack(">H", (r[2] - r[0]) % 65536 if r[2] else 1) for r in runs) + b"\0\0" * n
        sub = struct.pack(">HHH", 4, len(sub) + 6, 0) + sub
        names = [(1, self.name), (2, "Regular"), (3, self.name), (4, self.name), (6, self.name.replace(" ", ""))]
        text, rec = b"", b""
        for i, t in names:
            t = t.encode("utf-16-be")
            rec += struct.pack(">HHHHHH", 3, 1, 0x409, i, len(t), len(text))
            text += t
        average = sum(w for w, _ in all_) // len(all_)
        tables = {
            b"head": struct.pack(">IIIIHHqqhhhhHHhhh", 0x10000, 0x10000, 0, 0x5F0F3CF5, 3, 1000, 0, 0, x0, y0, x1, y1, 0, 8, 2, 1, 0),
            b"hhea": struct.pack(">IhhhHhhhhhhhhhhhH", 0x10000, up, down, 0, widest, x0, 0, x1, 1, 0, 0, 0, 0, 0, 0, 0, len(all_)),
            b"maxp": struct.pack(">IHHHHHHHHHHHHHH", 0x10000, len(all_), most[0], most[1], 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0),
            b"OS/2": struct.pack(">HhHHHhhhhhhhhhhh10sIIII4sHHHhhhHHIIhhHHH", 4, average, 400, 5, 0, 650, 600, 0, 75, 650, 600, 0, 350, 50, 300, 0,
                                 b"\0" * 10, 0x203, 0, 0, 0, b"    ", 0x40, ord(chars[0]), min(0xFFFF, ord(chars[-1])), up, down, 0, up, -down,
                                 5, 0, self.cap * 3 // 4, self.cap, 0, 32, 1),
            b"hmtx": hmtx, b"cmap": struct.pack(">HHHHI", 0, 1, 3, 1, 12) + sub, b"loca": struct.pack(f">{len(loca)}I", *loca), b"glyf": glyf,
            b"name": struct.pack(">HHH", 0, len(names), 6 + 12 * len(names)) + rec + text, b"post": struct.pack(">IIhhIIIII", 0x30000, 0, -100, 50, 0, 0, 0, 0, 0),
        }
        top = 1
        while top * 2 <= len(tables):
            top *= 2
        out = struct.pack(">IHHHH", 0x10000, len(tables), top * 16, top.bit_length() - 1, (len(tables) - top) * 16)
        at, data = 12 + 16 * len(tables), b""
        for tag in sorted(tables):
            t = tables[tag]
            full = t + b"\0" * (-len(t) % 4)
            out += tag + struct.pack(">III", sum(struct.unpack(f">{len(full) // 4}I", full)) & 0xFFFFFFFF, at + len(data), len(t))
            data += full
        with open(path, "wb") as f:
            f.write(out + data)
