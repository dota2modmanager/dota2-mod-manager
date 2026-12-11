#!/usr/bin/env python3
"""Procedural texture generator for the Dota 2 mod 'Grid Blocks Trees v2'.

Generates 1024x1024 top textures, 256x256 side textures, and a contact sheet
for the visual styles (radiant, dire, wood, green, blue, radiant_frame,
dire_frame). All vector elements are drawn at 4x supersampling and downscaled
with Lanczos filtering.
"""

from __future__ import annotations

import argparse
import math
import os
import random
import sys
from dataclasses import dataclass, replace
from typing import Iterable

from PIL import Image, ImageChops, ImageDraw, ImageFilter, ImageFont

RGB = tuple[int, int, int]
RGBA = tuple[int, int, int, int]

TOP_SIZE = 1024
SIDE_SIZE = 256
SUPERSAMPLE = 4
WORK_SIZE = TOP_SIZE * SUPERSAMPLE  # 4096

# Proportions tuned for crisp readability at ~48 px in-game while keeping trunk.png's motif.
FRAME_RATIO = 0.034         # ~3.4% of width (~35 px at 1024, ~1.6 px at 48 px)
CORNER_RATIO = 0.190        # ~19.0% of width (~195 px at 1024, ~9.1 px at 48 px)
CORNER_WALL_RATIO = 0.020   # inner border of corner square (~20 px at 1024, ~1.0 px at 48 px)
TRUNK_DIAM_RATIO = 0.420    # ~42.0% diameter (~430 px at 1024, ~20.2 px at 48 px)
TRUNK_RING_RATIO = 0.021    # bold dark outline around trunk circle (~21.5 px at 1024, ~1.0 px at 48 px)
SIDE_TOP_BAND_PX = 18       # prominent frame-color top edge band on 256 side
SIDE_BOTTOM_RIM_PX = 8      # subtle matching bottom rim on 256 side

# Thin-frame look: narrower border, compact corner squares, finer ornament, open center.
FRAME_STYLE_FRAME_RATIO = 0.020        # ~20 px at 1024, ~1.0 px at 48 px
FRAME_STYLE_CORNER_RATIO = 0.155       # ~159 px at 1024, ~7.4 px at 48 px
FRAME_STYLE_CORNER_WALL_RATIO = 0.012  # ~12 px at 1024, ~0.6 px at 48 px
FRAME_STYLE_STROKE_SCALE = 0.80        # crisper botanical strokes for the thinner frame


@dataclass(frozen=True)
class Style:
    name: str
    top_fill: RGB
    top_mottle: int
    side_fill: RGB
    side_mottle: int
    frame: RGB
    ornament: RGB
    trunk_fill: RGB
    trunk_edge_shade: RGB
    trunk_ring: RGB
    trunk_ink: RGB
    glow_color: RGB | None = None
    glow_strength: float = 0.0
    seed: int = 1
    # surface pattern under the frame: "grass" (blades) or "cracks" (scorched ground with embers)
    pattern: str = ""
    pattern_dark: RGB = (0, 0, 0)
    pattern_light: RGB = (0, 0, 0)
    has_trunk: bool = True
    frame_ratio: float = FRAME_RATIO
    corner_ratio: float = CORNER_RATIO
    corner_wall_ratio: float = CORNER_WALL_RATIO
    ornament_stroke_scale: float = 1.0


_BASE_STYLES: tuple[Style, ...] = (
    Style(
        # Radiant: the side's grass under daylight, its gold stone for the lines
        name="radiant",
        top_fill=(92, 134, 50),           # sunlit Radiant grass
        top_mottle=14,
        side_fill=(62, 96, 36),           # the same grass in shade
        side_mottle=9,
        frame=(236, 204, 104),            # Radiant gold (the Ancient, the towers' trim)
        ornament=(232, 198, 96),
        trunk_fill=(184, 134, 78),        # warm oak brown
        trunk_edge_shade=(146, 100, 50),
        trunk_ring=(38, 30, 12),
        trunk_ink=(48, 34, 14),
        seed=101,
        pattern="grass",
        pattern_dark=(50, 86, 28),
        pattern_light=(150, 190, 82),
    ),
    Style(
        # Dire: scorched dark-red ground split by glowing cracks, as around the Dire Ancient
        name="dire",
        top_fill=(72, 12, 18),            # deep blood red
        top_mottle=12,
        side_fill=(50, 8, 12),            # darker red
        side_mottle=8,
        frame=(178, 34, 28),              # dark ember red
        ornament=(172, 32, 26),
        trunk_fill=(150, 98, 70),         # scorched redwood brown, lifted to read on the red
        trunk_edge_shade=(108, 64, 44),
        trunk_ring=(20, 6, 6),
        trunk_ink=(30, 10, 8),
        glow_color=(150, 24, 12),
        glow_strength=0.35,
        seed=202,
        pattern="cracks",
        pattern_dark=(34, 6, 8),
        pattern_light=(236, 84, 30),
    ),
    Style(
        name="wood",
        top_fill=(146, 166, 104),         # fresh natural forest moss
        top_mottle=12,
        side_fill=(112, 130, 76),         # deeper moss
        side_mottle=8,
        frame=(40, 23, 13),               # deep dark bark brown
        ornament=(36, 20, 11),
        trunk_fill=(176, 124, 76),        # warm chestnut wood
        trunk_edge_shade=(138, 92, 52),
        trunk_ring=(30, 17, 9),           # crisp dark bark outline
        trunk_ink=(36, 21, 11),
        seed=303,
    ),
    Style(
        name="green",
        top_fill=(118, 192, 76),          # vivid v1 grass green
        top_mottle=13,
        side_fill=(84, 148, 54),          # darker grass green
        side_mottle=8,
        frame=(18, 22, 28),               # crisp dark charcoal-slate border
        ornament=(16, 20, 26),
        trunk_fill=(186, 136, 76),        # warm natural timber
        trunk_edge_shade=(146, 100, 50),
        trunk_ring=(16, 20, 24),          # clear dark outline
        trunk_ink=(22, 26, 30),
        seed=404,
    ),
    Style(
        name="blue",
        top_fill=(22, 72, 148),           # deep royal blue (matches misha_1204_a)
        top_mottle=10,
        side_fill=(15, 50, 108),          # deeper navy
        side_mottle=6,
        frame=(166, 250, 255),            # glowing bright cyan
        ornament=(156, 246, 255),
        trunk_fill=(168, 124, 84),        # warm wood trunk contrasting against royal blue
        trunk_edge_shade=(130, 90, 58),
        trunk_ring=(12, 22, 42),          # clear dark navy-charcoal outline
        trunk_ink=(34, 23, 16),
        glow_color=(56, 198, 255),
        glow_strength=0.58,
        seed=505,
    ),
)

_FRAME_OVERRIDES = dict(
    has_trunk=False,
    frame_ratio=FRAME_STYLE_FRAME_RATIO,
    corner_ratio=FRAME_STYLE_CORNER_RATIO,
    corner_wall_ratio=FRAME_STYLE_CORNER_WALL_RATIO,
    ornament_stroke_scale=FRAME_STYLE_STROKE_SCALE,
)

STYLES: tuple[Style, ...] = _BASE_STYLES + (
    replace(_BASE_STYLES[0], name="radiant_frame", **_FRAME_OVERRIDES),
    replace(_BASE_STYLES[1], name="dire_frame", **_FRAME_OVERRIDES),
)


def clamp_byte(v: float) -> int:
    return max(0, min(255, int(round(v))))


def lerp_rgb(a: RGB, b: RGB, t: float) -> RGB:
    return (
        clamp_byte(a[0] + (b[0] - a[0]) * t),
        clamp_byte(a[1] + (b[1] - a[1]) * t),
        clamp_byte(a[2] + (b[2] - a[2]) * t),
    )


def make_mottled_surface(size: int, base: RGB, amplitude: int, seed: int) -> Image.Image:
    """Create a subtle painterly mottled fill using two smooth noise octaves."""
    if amplitude <= 0:
        return Image.new("RGB", (size, size), base)

    rng = random.Random(seed)

    def octave(grid: int, weight: float) -> Image.Image:
        small = Image.new("L", (grid, grid))
        px = small.load()
        for y in range(grid):
            for x in range(grid):
                px[x, y] = clamp_byte(128 + rng.uniform(-1.0, 1.0) * 127 * weight)
        return small.resize((size, size), Image.Resampling.BICUBIC)

    # Low-frequency cloud mottle keeps the surface organic without noisy grit.
    oct1 = octave(10, 0.70)
    oct2 = octave(22, 0.35)
    noise = ImageChops.blend(oct1, oct2, 0.38).filter(
        ImageFilter.GaussianBlur(radius=max(1.0, size / 96.0))
    )

    channels: list[Image.Image] = []
    for c in base:
        lut = [clamp_byte(c + ((i - 128) / 127.0) * amplitude) for i in range(256)]
        channels.append(noise.point(lut))
    return Image.merge("RGB", tuple(channels))


def draw_pattern(canvas: Image.Image, style: Style, seed: int) -> Image.Image:
    """Lay the style's surface pattern over an RGBA canvas and return it."""
    if not style.pattern:
        return canvas
    size = canvas.width
    k = size / (TOP_SIZE if size >= TOP_SIZE else SIDE_SIZE * 4)
    rng = random.Random(seed)
    layer = Image.new("RGBA", canvas.size, (0, 0, 0, 0))
    draw = ImageDraw.Draw(layer)
    if style.pattern == "grass":
        # short tufts of blades, darker ones first, lit tips over them
        for col, n, alpha in ((style.pattern_dark, 900, 170), (style.pattern_light, 520, 120)):
            for _ in range(n * 4):
                x, y = rng.uniform(0, size), rng.uniform(0, size)
                for _ in range(rng.randint(2, 4)):
                    ang = math.radians(rng.uniform(-115, -65))
                    ln = rng.uniform(14, 30) * k
                    bend = rng.uniform(-6, 6) * k
                    pts = sample_cubic_bezier(
                        (x, y),
                        (x + math.cos(ang) * ln * 0.4, y + math.sin(ang) * ln * 0.4),
                        (x + math.cos(ang) * ln * 0.8 + bend, y + math.sin(ang) * ln * 0.8),
                        (x + math.cos(ang) * ln + bend * 1.6, y + math.sin(ang) * ln),
                        steps=8,
                    )
                    draw_smooth_polyline(draw, pts, (*col, alpha), max(1.0, 2.6 * k))
        return Image.alpha_composite(canvas, layer)
    if style.pattern == "cracks":
        # branching cracks: a soft ember glow, then the dark split, then a hot thin core
        paths: list[list[tuple[float, float]]] = []

        def crack(x: float, y: float, ang: float, ln: float, depth: int) -> None:
            pts = [(x, y)]
            for _ in range(int(ln / (18 * k)) + 1):
                ang += rng.uniform(-0.55, 0.55)
                x += math.cos(ang) * 18 * k
                y += math.sin(ang) * 18 * k
                pts.append((x, y))
                if depth < 2 and rng.random() < 0.10:
                    crack(x, y, ang + rng.choice((-1, 1)) * rng.uniform(0.6, 1.2), ln * 0.45, depth + 1)
            paths.append(pts)

        cells = 4
        for i in range(cells * cells):
            # one crack per cell of a jittered grid, so they spread over the whole face
            cx = (i % cells + rng.uniform(0.1, 0.9)) * size / cells
            cy = (i // cells + rng.uniform(0.1, 0.9)) * size / cells
            crack(cx, cy, rng.uniform(0, 2 * math.pi), rng.uniform(160, 340) * k, 0)
        glow = Image.new("L", canvas.size, 0)
        gdraw = ImageDraw.Draw(glow)
        for pts in paths:
            draw_smooth_polyline(gdraw, pts, 255, 14 * k)
        canvas = apply_glow(canvas, glow, style.pattern_light, radius=10 * k, strength=0.55)
        for pts in paths:
            draw_smooth_polyline(draw, pts, (*style.pattern_dark, 255), 9 * k)
        for pts in paths:
            draw_smooth_polyline(draw, pts, (*style.pattern_light, 235), 3.2 * k)
        return Image.alpha_composite(canvas, layer)
    raise ValueError(f"unknown pattern {style.pattern}")


def sample_cubic_bezier(
    p0: tuple[float, float],
    p1: tuple[float, float],
    p2: tuple[float, float],
    p3: tuple[float, float],
    steps: int = 36,
) -> list[tuple[float, float]]:
    pts: list[tuple[float, float]] = []
    for i in range(steps + 1):
        t = i / steps
        mt = 1.0 - t
        x = (
            mt**3 * p0[0]
            + 3 * mt**2 * t * p1[0]
            + 3 * mt * t**2 * p2[0]
            + t**3 * p3[0]
        )
        y = (
            mt**3 * p0[1]
            + 3 * mt**2 * t * p1[1]
            + 3 * mt * t**2 * p2[1]
            + t**3 * p3[1]
        )
        pts.append((x, y))
    return pts


def draw_smooth_polyline(
    draw: ImageDraw.ImageDraw,
    pts: list[tuple[float, float]],
    color: RGBA,
    width: float,
) -> None:
    """Draw a polyline with round caps and smooth joins at arbitrary width."""
    w = max(1, int(round(width)))
    if len(pts) < 2:
        return
    draw.line(pts, fill=color, width=w, joint="curve")
    r = width / 2.0
    for x, y in (pts[0], pts[-1]):
        draw.ellipse((x - r, y - r, x + r, y + r), fill=color)


def draw_rotated_ellipse(
    draw: ImageDraw.ImageDraw,
    cx: float,
    cy: float,
    rx: float,
    ry: float,
    angle_deg: float,
    fill: RGBA | None = None,
    outline: RGBA | None = None,
    width: float = 0.0,
    steps: int = 40,
) -> None:
    rad = math.radians(angle_deg)
    ca, sa = math.cos(rad), math.sin(rad)
    pts: list[tuple[float, float]] = []
    for i in range(steps):
        t = (2.0 * math.pi * i) / steps
        lx = rx * math.cos(t)
        ly = ry * math.sin(t)
        pts.append((cx + lx * ca - ly * sa, cy + lx * sa + ly * ca))
    if fill is not None:
        draw.polygon(pts, fill=fill)
    if outline is not None and width > 0:
        draw_smooth_polyline(draw, pts + [pts[0]], outline, width)


def draw_almond_petal(
    draw: ImageDraw.ImageDraw,
    cx: float,
    cy: float,
    length: float,
    half_width: float,
    angle_deg: float,
    outline: RGBA,
    stroke: float,
    fill: RGBA | None = None,
    start_offset: float = 0.0,
    steps: int = 24,
) -> None:
    """Draw a pointed-almond botanical petal radiating from (cx, cy)."""
    rad = math.radians(angle_deg)
    ca, sa = math.cos(rad), math.sin(rad)

    def to_world(lx: float, ly: float) -> tuple[float, float]:
        return (cx + lx * ca - ly * sa, cy + lx * sa + ly * ca)

    # Upper and lower smooth arcs meeting at base and tip.
    top_pts: list[tuple[float, float]] = []
    bot_pts: list[tuple[float, float]] = []
    span = length - start_offset
    for i in range(steps + 1):
        u = i / steps
        lx = start_offset + span * u
        # Gentle teardrop-almond profile peaking around 45% along petal length.
        profile = math.sin(math.pi * (u**0.88))
        ly = half_width * profile
        top_pts.append(to_world(lx, ly))
        bot_pts.append(to_world(lx, -ly))

    poly = top_pts + list(reversed(bot_pts[1:-1]))
    if fill is not None:
        draw.polygon(poly, fill=fill)
    draw_smooth_polyline(draw, poly + [poly[0]], outline, stroke)


def draw_rosette(
    draw: ImageDraw.ImageDraw,
    cx: float,
    cy: float,
    radius: float,
    color: RGBA,
    stroke: float,
    petals: int = 6,
    angle_offset: float = 0.0,
) -> None:
    """Draw a small 6-petal botanical flower with a solid center disc."""
    center_r = radius * 0.34
    for k in range(petals):
        ang = angle_offset + k * (360.0 / petals)
        draw_almond_petal(
            draw,
            cx,
            cy,
            length=radius,
            half_width=radius * 0.27,
            angle_deg=ang,
            outline=color,
            stroke=stroke,
            start_offset=center_r * 0.50,
        )
    draw.ellipse(
        (cx - center_r, cy - center_r, cx + center_r, cy + center_r),
        fill=color,
    )


def draw_spiral_tendril(
    draw: ImageDraw.ImageDraw,
    x0: float,
    y0: float,
    scale: float,
    start_angle_deg: float,
    turns: float,
    direction: float,
    color: RGBA,
    stroke: float,
    steps: int = 36,
) -> None:
    """Draw a small curled vine tendril ending in a tight spiral."""
    pts: list[tuple[float, float]] = []
    a0 = math.radians(start_angle_deg)
    for i in range(steps + 1):
        t = i / steps
        ang = a0 + direction * turns * 2.0 * math.pi * t
        r = scale * (1.0 - 0.72 * t)
        # Anchor start of spiral at (x0, y0).
        cx = x0 - scale * math.cos(a0)
        cy = y0 - scale * math.sin(a0)
        pts.append((cx + r * math.cos(ang), cy + r * math.sin(ang)))
    draw_smooth_polyline(draw, pts, color, stroke)


def build_corner_ornament(
    corner_px: int,
    frame_px: int,
    wall_px: int,
    frame_color: RGB,
    ornament_color: RGB,
    stroke_scale: float = 1.0,
) -> Image.Image:
    """Build the top-left corner ornament square on a transparent RGBA canvas."""
    tile = Image.new("RGBA", (corner_px, corner_px), (0, 0, 0, 0))
    draw = ImageDraw.Draw(tile)
    fc = (*frame_color, 255)
    oc = (*ornament_color, 255)

    # Inner right and bottom border walls of the corner square.
    draw.rectangle((corner_px - wall_px, 0, corner_px - 1, corner_px - 1), fill=fc)
    draw.rectangle((0, corner_px - wall_px, corner_px - 1, corner_px - 1), fill=fc)

    # Local interior coordinate box [0..1] x [0..1] inside the corner frame.
    x0 = float(frame_px)
    y0 = float(frame_px)
    span = float(corner_px - frame_px - wall_px)

    def pt(u: float, v: float) -> tuple[float, float]:
        return (x0 + u * span, y0 + v * span)

    vine_w = span * 0.076 * stroke_scale
    thin_w = span * 0.054 * stroke_scale

    # Main sweeping diagonal vine from bottom-left to top-right (mirrors trunk.png).
    main_vine = sample_cubic_bezier(
        pt(0.05, 0.95),
        pt(0.32, 0.62),
        pt(0.62, 0.34),
        pt(0.95, 0.05),
        steps=44,
    )
    draw_smooth_polyline(draw, main_vine, oc, vine_w)

    # Secondary gentle branching stems reaching toward the curls.
    branch_a = sample_cubic_bezier(
        pt(0.42, 0.54),
        pt(0.32, 0.52),
        pt(0.24, 0.60),
        pt(0.12, 0.64),
        steps=24,
    )
    branch_b = sample_cubic_bezier(
        pt(0.54, 0.42),
        pt(0.52, 0.32),
        pt(0.60, 0.24),
        pt(0.64, 0.12),
        steps=24,
    )
    draw_smooth_polyline(draw, branch_a, oc, thin_w)
    draw_smooth_polyline(draw, branch_b, oc, thin_w)

    # Curled vine tendrils tucked beside the rosettes.
    draw_spiral_tendril(
        draw,
        *pt(0.12, 0.64),
        scale=span * 0.078,
        start_angle_deg=110.0,
        turns=0.78,
        direction=1.0,
        color=oc,
        stroke=thin_w * 0.88,
    )
    draw_spiral_tendril(
        draw,
        *pt(0.64, 0.12),
        scale=span * 0.078,
        start_angle_deg=-20.0,
        turns=0.78,
        direction=-1.0,
        color=oc,
        stroke=thin_w * 0.88,
    )
    draw_spiral_tendril(
        draw,
        *pt(0.87, 0.35),
        scale=span * 0.074,
        start_angle_deg=200.0,
        turns=0.75,
        direction=1.0,
        color=oc,
        stroke=thin_w * 0.88,
    )
    draw_spiral_tendril(
        draw,
        *pt(0.35, 0.87),
        scale=span * 0.074,
        start_angle_deg=70.0,
        turns=0.75,
        direction=-1.0,
        color=oc,
        stroke=thin_w * 0.88,
    )

    # Two bold 6-petal flowers in the opposing sub-quadrants (matches trunk.png).
    draw_rosette(
        draw,
        *pt(0.27, 0.27),
        radius=span * 0.238,
        color=oc,
        stroke=thin_w * 0.85,
        petals=6,
        angle_offset=18.0,
    )
    draw_rosette(
        draw,
        *pt(0.73, 0.73),
        radius=span * 0.234,
        color=oc,
        stroke=thin_w * 0.85,
        petals=6,
        angle_offset=-12.0,
    )

    # Bold filled teardrop leaves along the vine and edges so the motif reads at 48 px.
    leaves = (
        (0.50, 0.45, 0.102, 0.046, -22.0),
        (0.45, 0.52, 0.102, 0.046, -68.0),
        (0.24, 0.76, 0.098, 0.044, -18.0),
        (0.76, 0.24, 0.098, 0.044, -72.0),
        (0.84, 0.14, 0.090, 0.042, -30.0),
        (0.14, 0.84, 0.090, 0.042, -60.0),
        (0.89, 0.54, 0.078, 0.038, 72.0),
        (0.54, 0.89, 0.078, 0.038, 18.0),
    )
    for u, v, rx, ry, ang in leaves:
        draw_rotated_ellipse(
            draw,
            *pt(u, v),
            rx=rx * span,
            ry=ry * span,
            angle_deg=ang,
            fill=oc,
        )

    # Accent botanical berry dots filling negative corners.
    dots = (
        (0.09, 0.10, 0.046),
        (0.90, 0.90, 0.046),
        (0.45, 0.09, 0.042),
        (0.09, 0.45, 0.042),
        (0.91, 0.43, 0.038),
        (0.43, 0.91, 0.038),
        (0.34, 0.66, 0.036),
        (0.66, 0.34, 0.036),
    )
    for u, v, r in dots:
        cx, cy = pt(u, v)
        rr = r * span
        draw.ellipse((cx - rr, cy - rr, cx + rr, cy + rr), fill=oc)

    return tile


def draw_trunk_medallion(
    canvas: Image.Image,
    style: Style,
    size: int,
) -> Image.Image:
    """Draw the center tree trunk medallion onto canvas and return a ring mask for glow."""
    cx = cy = size / 2.0
    r = size * (TRUNK_DIAM_RATIO / 2.0)

    # Render trunk disc with subtle warm radial shading toward the bark edge.
    trunk_layer = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    tdraw = ImageDraw.Draw(trunk_layer)

    steps = 18
    for i in range(steps):
        t = i / (steps - 1)  # 0 at outer edge -> 1 toward center
        rr = r * (1.0 - 0.55 * t)
        # Keep the interior clean and flat-graphic like trunk.png, shading only the rim.
        shade_t = max(0.0, 1.0 - t * 2.2)
        col = lerp_rgb(style.trunk_fill, style.trunk_edge_shade, shade_t)
        tdraw.ellipse((cx - rr, cy - rr, cx + rr, cy + rr), fill=(*col, 255))

    # Subtle organic wood variation clipped strictly inside the trunk circle.
    mottle_px = make_mottled_surface(TOP_SIZE, style.trunk_fill, 6, style.seed + 77).resize(
        (size, size), Image.Resampling.BILINEAR
    )
    disc_mask = Image.new("L", (size, size), 0)
    ImageDraw.Draw(disc_mask).ellipse((cx - r, cy - r, cx + r, cy + r), fill=255)
    mottle_rgba = mottle_px.convert("RGBA")
    mottle_rgba.putalpha(disc_mask.point(lambda a: int(a * 0.28)))
    trunk_layer = Image.alpha_composite(trunk_layer, mottle_rgba)

    ink = (*style.trunk_ink, 255)
    ring_col = (*style.trunk_ring, 255)
    tdraw = ImageDraw.Draw(trunk_layer)

    # 1. Wavy organic growth ring (~58% radius, 7 irregular lobes like trunk.png).
    wavy_pts: list[tuple[float, float]] = []
    wavy_steps = 360
    for i in range(wavy_steps + 1):
        theta = (2.0 * math.pi * i) / wavy_steps
        rad_wave = r * (
            0.585
            + 0.040 * math.sin(7.0 * theta + 0.85)
            + 0.017 * math.cos(3.0 * theta - 0.70)
            + 0.009 * math.sin(10.0 * theta + 1.1)
        )
        wavy_pts.append((cx + rad_wave * math.cos(theta), cy + rad_wave * math.sin(theta)))
    draw_smooth_polyline(tdraw, wavy_pts, ink, width=size * 0.0068)

    # 2. Outer ring of 6 dark elongated seeds/leaves seated cleanly inside the thick outline.
    outer_seeds = (
        (294.0, 0.765, 0.126, 0.054, 6.0),     # top-right
        (12.0,  0.775, 0.126, 0.054, 56.0),    # right
        (68.0,  0.770, 0.126, 0.054, -58.0),   # bottom-right
        (126.0, 0.765, 0.126, 0.054, 8.0),     # bottom-left
        (184.0, 0.775, 0.126, 0.054, 58.0),    # left
        (244.0, 0.765, 0.126, 0.054, -56.0),   # top-left
    )
    for pos_deg, dist, rx, ry, rot_deg in outer_seeds:
        rad = math.radians(pos_deg)
        sx = cx + r * dist * math.cos(rad)
        sy = cy + r * dist * math.sin(rad)
        draw_rotated_ellipse(tdraw, sx, sy, r * rx, r * ry, rot_deg, fill=ink)

    # 3. Inner ring of 6 seeds each paired with a round bud/dot inside the wavy ring.
    # Tuple: (pos_deg, dist, rx, ry, rot_deg, dot_side +1/-1)
    inner_seeds = (
        (274.0, 0.455, 0.114, 0.050, 44.0,  +1.0),  # top
        (342.0, 0.455, 0.114, 0.050, 94.0,  +1.0),  # upper-right
        (36.0,  0.455, 0.114, 0.050, -24.0, -1.0),  # lower-right
        (96.0,  0.455, 0.114, 0.050, 40.0,  -1.0),  # bottom
        (162.0, 0.455, 0.114, 0.050, 94.0,  -1.0),  # lower-left
        (214.0, 0.455, 0.114, 0.050, -22.0, +1.0),  # upper-left
    )
    dot_r = r * 0.048
    for pos_deg, dist, rx, ry, rot_deg, dot_side in inner_seeds:
        rad = math.radians(pos_deg)
        sx = cx + r * dist * math.cos(rad)
        sy = cy + r * dist * math.sin(rad)
        draw_rotated_ellipse(tdraw, sx, sy, r * rx, r * ry, rot_deg, fill=ink)
        # Place the small circular bud just off one end of the seed axis.
        rot_rad = math.radians(rot_deg)
        offset = dot_side * r * (rx + 0.058)
        dx = sx + offset * math.cos(rot_rad)
        dy = sy + offset * math.sin(rot_rad)
        tdraw.ellipse((dx - dot_r, dy - dot_r, dx + dot_r, dy + dot_r), fill=ink)

    # 4. Center 6-petal flower with horizontal petals and solid dark core.
    petal_len = r * 0.310
    petal_hw = r * 0.082
    core_r = r * 0.110
    for k in range(6):
        draw_almond_petal(
            tdraw,
            cx,
            cy,
            length=petal_len,
            half_width=petal_hw,
            angle_deg=k * 60.0,
            outline=ink,
            stroke=size * 0.0068,
            start_offset=core_r * 0.50,
        )
    tdraw.ellipse((cx - core_r, cy - core_r, cx + core_r, cy + core_r), fill=ink)

    # 5. Bold dark outer boundary ring of the trunk circle so it reads cleanly at 48 px.
    ring_w = max(4, int(round(size * TRUNK_RING_RATIO)))
    tdraw.ellipse(
        (cx - r, cy - r, cx + r, cy + r),
        outline=ring_col,
        width=ring_w,
    )

    canvas.alpha_composite(trunk_layer)

    ring_mask = Image.new("L", (size, size), 0)
    ImageDraw.Draw(ring_mask).ellipse(
        (cx - r, cy - r, cx + r, cy + r),
        outline=255,
        width=ring_w,
    )
    return ring_mask


def apply_glow(
    base: Image.Image,
    mask: Image.Image,
    color: RGB,
    radius: float,
    strength: float,
) -> Image.Image:
    """Composite a soft colored halo around a line mask onto base (RGBA)."""
    blurred = mask.filter(ImageFilter.GaussianBlur(radius=radius))
    alpha = blurred.point(lambda a: clamp_byte(a * strength))
    glow = Image.new("RGBA", base.size, (*color, 0))
    glow.putalpha(alpha)
    return Image.alpha_composite(base, glow)


def render_top(style: Style) -> Image.Image:
    """Render a 1024x1024 RGB top texture using 4x supersampling."""
    s = WORK_SIZE
    frame_px = int(round(s * style.frame_ratio))
    corner_px = int(round(s * style.corner_ratio))
    wall_px = int(round(s * style.corner_wall_ratio))

    # Build mottled surface at 1024 and smoothly scale to 4096 for vector compositing.
    bg = make_mottled_surface(TOP_SIZE, style.top_fill, style.top_mottle, style.seed).resize(
        (s, s), Image.Resampling.BILINEAR
    )
    canvas = draw_pattern(bg.convert("RGBA"), style, style.seed + 11)

    # Build frame + corner geometry layer so optional glow can sit beneath crisp lines.
    lines_layer = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    ldraw = ImageDraw.Draw(lines_layer)
    fc = (*style.frame, 255)

    # Four mirrored corner ornaments.
    tl = build_corner_ornament(
        corner_px, frame_px, wall_px, style.frame, style.ornament, style.ornament_stroke_scale
    )
    lines_layer.alpha_composite(tl, (0, 0))
    lines_layer.alpha_composite(tl.transpose(Image.Transpose.FLIP_LEFT_RIGHT), (s - corner_px, 0))
    lines_layer.alpha_composite(tl.transpose(Image.Transpose.FLIP_TOP_BOTTOM), (0, s - corner_px))
    lines_layer.alpha_composite(tl.transpose(Image.Transpose.ROTATE_180), (s - corner_px, s - corner_px))

    # Outer frame flush with all four edges (no inner cross lines).
    ldraw.rectangle((0, 0, s - 1, frame_px - 1), fill=fc)
    ldraw.rectangle((0, s - frame_px, s - 1, s - 1), fill=fc)
    ldraw.rectangle((0, 0, frame_px - 1, s - 1), fill=fc)
    ldraw.rectangle((s - frame_px, 0, s - 1, s - 1), fill=fc)

    if style.glow_color is not None and style.glow_strength > 0:
        frame_mask = lines_layer.getchannel("A")
        canvas = apply_glow(canvas, frame_mask, style.glow_color, radius=s * 0.012, strength=style.glow_strength)

    canvas = Image.alpha_composite(canvas, lines_layer)

    if style.has_trunk:
        # Center trunk medallion (with optional soft outer halo around the dark outline on glowing styles).
        if style.glow_color is not None and style.glow_strength > 0:
            r = s * (TRUNK_DIAM_RATIO / 2.0) + s * 0.004
            cx = cy = s / 2.0
            pre_mask = Image.new("L", (s, s), 0)
            ImageDraw.Draw(pre_mask).ellipse(
                (cx - r, cy - r, cx + r, cy + r),
                outline=255,
                width=int(round(s * 0.018)),
            )
            canvas = apply_glow(canvas, pre_mask, style.glow_color, radius=s * 0.018, strength=style.glow_strength * 0.85)

        draw_trunk_medallion(canvas, style, s)

    return canvas.convert("RGB").resize((TOP_SIZE, TOP_SIZE), Image.Resampling.LANCZOS)


def render_side(style: Style) -> Image.Image:
    """Render a 256x256 RGB side texture with a bold frame-color top edge band (4x supersampled)."""
    ss = SUPERSAMPLE
    s = SIDE_SIZE * ss
    top_band = SIDE_TOP_BAND_PX * ss
    bottom_rim = SIDE_BOTTOM_RIM_PX * ss
    img = make_mottled_surface(SIDE_SIZE, style.side_fill, style.side_mottle, style.seed + 999).resize(
        (s, s), Image.Resampling.BILINEAR
    )
    canvas = draw_pattern(img.convert("RGBA"), style, style.seed + 999)

    # Subtle vertical shading gives cube sides depth from the isometric camera.
    shade = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    sdraw = ImageDraw.Draw(shade)
    for y in range(s):
        t = y / max(1, s - 1)
        sdraw.line((0, y, s - 1, y), fill=(0, 0, 0, clamp_byte(t * 48)))
    canvas = Image.alpha_composite(canvas, shade)

    # Optional bloom beneath the top and bottom edge bands on glowing styles.
    if style.glow_color is not None and style.glow_strength > 0:
        rim_mask = Image.new("L", (s, s), 0)
        mdraw = ImageDraw.Draw(rim_mask)
        mdraw.rectangle((0, 0, s - 1, top_band - 1), fill=255)
        mdraw.rectangle((0, s - bottom_rim, s - 1, s - 1), fill=200)
        canvas = apply_glow(canvas, rim_mask, style.glow_color, radius=7.0 * ss, strength=style.glow_strength * 0.8)

    draw = ImageDraw.Draw(canvas)
    fc = (*style.frame, 255)
    draw.rectangle((0, 0, s - 1, top_band - 1), fill=fc)
    draw.rectangle((0, s - bottom_rim, s - 1, s - 1), fill=fc)
    return canvas.convert("RGB").resize((SIDE_SIZE, SIDE_SIZE), Image.Resampling.LANCZOS)


def load_label_font(size: int) -> ImageFont.FreeTypeFont | ImageFont.ImageFont:
    candidates = (
        "segoeui.ttf",
        "arial.ttf",
        "DejaVuSans.ttf",
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\arial.ttf",
    )
    for path in candidates:
        try:
            return ImageFont.truetype(path, size)
        except OSError:
            continue
    return ImageFont.load_default(size=size)


def render_contact_sheet(tops: Iterable[tuple[str, Image.Image]]) -> Image.Image:
    """Arrange style tops at 256x256 with a second row at 48x48 (in-game size)."""
    items = list(tops)
    tile = 256
    small_tile = 48
    pad = 16
    label_h = 34
    small_header_h = 26
    w = pad + len(items) * (tile + pad)
    h = pad + tile + label_h + small_header_h + small_tile + pad

    sheet = Image.new("RGB", (w, h), (38, 41, 48))
    draw = ImageDraw.Draw(sheet)
    font = load_label_font(22)
    small_font = load_label_font(15)

    small_row_label_y = pad + tile + label_h + 2
    small_row_y = pad + tile + label_h + small_header_h
    draw.text((pad, small_row_label_y), "48 px (in-game size)", fill=(182, 188, 198), font=small_font)

    for idx, (name, img) in enumerate(items):
        x = pad + idx * (tile + pad)
        y = pad
        thumb = img.resize((tile, tile), Image.Resampling.LANCZOS)
        sheet.paste(thumb, (x, y))

        bbox = draw.textbbox((0, 0), name, font=font)
        tw = bbox[2] - bbox[0]
        th = bbox[3] - bbox[1]
        tx = x + (tile - tw) // 2
        ty = y + tile + (label_h - th) // 2 - bbox[1]
        draw.text((tx, ty), name, fill=(236, 239, 245), font=font)

        mini = img.resize((small_tile, small_tile), Image.Resampling.LANCZOS)
        mx = x + (tile - small_tile) // 2
        sheet.paste(mini, (mx, small_row_y))

    return sheet


def generate_all(out_dir: str) -> None:
    os.makedirs(out_dir, exist_ok=True)
    tops: list[tuple[str, Image.Image]] = []

    for style in STYLES:
        top_img = render_top(style)
        side_img = render_side(style)
        top_img.save(os.path.join(out_dir, f"{style.name}_top.png"), format="PNG", optimize=True)
        side_img.save(os.path.join(out_dir, f"{style.name}_side.png"), format="PNG", optimize=True)
        tops.append((style.name, top_img))

    contact = render_contact_sheet(tops)
    contact.save(os.path.join(out_dir, "contact.png"), format="PNG", optimize=True)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Generate procedural PNG textures for Grid Blocks Trees v2."
    )
    parser.add_argument(
        "out_dir",
        help="Output directory for <style>_top.png, <style>_side.png, and contact.png",
    )
    args = parser.parse_args(argv)
    generate_all(args.out_dir)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
