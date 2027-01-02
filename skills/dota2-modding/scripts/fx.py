"""Write particle effects of your own as Dota's text (.vpcf); `modkit make` compiles them.

    from fx import Fx
    fx = Fx("work/src", "particles/modkit/rifle")
    fx.sprites("flash", "materials/particle/particle_glow_05.vtex", count=1, life=0.12, size=90, color=(255, 190, 60))
    fx.sprites("fire", FIRE, rate=70, during=0.25, life=(0.4, 0.7), size=(8, 14), at=3, drift=(20, 60))
    fx.group("impact", ["flash", "fire"])
    fx.save_as("particles/units/heroes/hero_sniper/sniper_base_attack_explosion.vpcf", "impact")

A number may be a pair (least, most), and each particle takes its own between them. Names in lists
are effects of this folder; a path that starts with particles/ is taken as it is. `at` is the
control point a layer is born at: 0 the unit that started the effect, 1 its target, 3 the bullet
inside a `projectile`. Local directions: x the way that point looks, y to its left, z up.
`rate` is a stream: give it `during` (seconds) unless the game ends the effect itself. `lock` holds a layer
at a control point, `lock_turn=True` turns it with that point as well.
"""
import os

HEAD = ("<!-- kv3 encoding:text:version{e21c7f3c-8a33-41c5-9977-a76d3a32aa0d} "
        "format:generic:version{73c3d623-a141-4df2-b548-41dd786e6300} -->\n")
FIRE = "materials/particle/fire_particle_10/fire_particle_10_low.vtex"
SMOKE = "materials/particle/smoke1/smoke1.vtex"
SPARK = "materials/particle/sparks/sparks.vtex"
GLOW = "materials/particle/particle_glow_05.vtex"
RING = "materials/particle/particle_ring_wave_8.vtex"
LIFE, SIZE, TURN, SPIN, ALPHA, YAW, ALPHA2 = 1, None, 4, 5, 7, 12, 16


class Res(str):
    """A path the game loads: a texture, a model, another effect."""


class Word(str):
    """A word that stands without a type of its own."""


def text(v, tab=0):
    pad = "\t" * (tab + 1)
    if isinstance(v, bool):
        return "true" if v else "false"
    if isinstance(v, Res):
        return f'resource:"{v}"'
    if isinstance(v, str):
        return f'"{v}"'
    if isinstance(v, int):
        return str(v)
    if isinstance(v, float):
        return f"{v:.6f}"
    if isinstance(v, dict):
        return "{\n" + "".join(f"{pad}{k} = {text(x, tab + 1)}\n" for k, x in v.items() if x is not None) + "\t" * tab + "}"
    return "[\n" + "".join(f"{pad}{text(x, tab + 1)},\n" for x in v if x is not None) + "\t" * tab + "]"


def pair(v):
    return (float(v[0]), float(v[1])) if isinstance(v, (tuple, list)) else (float(v), float(v))


def number(v):
    a, b = pair(v)
    if a == b:
        return {"m_nType": "PF_TYPE_LITERAL", "m_flLiteralValue": a}
    return {"m_nType": "PF_TYPE_RANDOM_UNIFORM", "m_flRandomMin": a, "m_flRandomMax": b, "m_nRandomMode": "PF_RANDOM_MODE_CONSTANT"}


def start(field, v, sign=False):
    if v is None:
        return None
    n = number(v)
    if sign:
        n["m_bHasRandomSignFlip"] = True
    return {"_class": "C_INIT_InitFloat", "m_InputValue": n, "m_nOutputField": field}


def vec(v):
    return [float(x) for x in v]


def colors(c):
    """One colour or two, each of three or four numbers."""
    two = c if isinstance(c[0], (tuple, list)) else (c, c)
    return [[int(x) for x in (*one, 255)[:4]] for one in two]


class Fx:
    def __init__(self, src, folder):
        self.src, self.folder = src, folder.strip("/")
        self.endless, self.kids = set(), {}

    def path(self, name):
        return name if name.startswith("particles/") else f"{self.folder}/{name}.vpcf"

    def write(self, path, body):
        file = os.path.join(self.src, *path.split("/"))
        os.makedirs(os.path.dirname(file), exist_ok=True)
        with open(file, "w", encoding="utf-8", newline="\n") as f:
            f.write(HEAD + text({"_class": "CParticleSystemDefinition", **body, "m_nBehaviorVersion": 12}) + "\n")

    def paths(self, names):
        return [self.path(n[0] if isinstance(n, tuple) else n) for n in names or ()]

    def streams(self, path, seen=()):
        """The layers under an effect that have no end of their own."""
        if path in seen:
            return []
        below = [s for k in self.kids.get(path, ()) for s in self.streams(k, (*seen, path))]
        return ([path] if path in self.endless else []) + below

    def children(self, names):
        """Names; ("name", "end") plays when the effect is over, ("name", 0.2) after that many seconds."""
        out = []
        for n in names or ():
            n, when = n if isinstance(n, tuple) else (n, None)
            one = {"m_ChildRef": Res(self.path(n))}
            if when == "end":
                one["m_bEndCap"] = True
            elif when:
                one["m_flDelay"] = float(when)
            out.append(one)
        return out

    def layer(self, name, renderers, *, count=None, rate=None, during=None, life=1.0, size=10, grow=None, from_size=None, bias=0.5,
              color=(255, 255, 255), fade_to=None, alpha=None, fade_in=0.0, fade_out=0.5, at=0, inside=0, speed=None, drift=None,
              drift_to=None, offset=None, offset_to=None, gravity=(0, 0, 0), drag=0.0, turn=None, spin=None, lock=None, lock_turn=False, frames=None,
              noise=None, pull=None, still=False, most=None, children=(), ops=(), inits=(), body=None):
        if count is None and rate is None:
            count = 1
        longest = pair(life)[1]
        most = most or int((pair(count)[1] if count else 0) + (rate * min(longest, during or longest) * 1.3 if rate else 0)) + 2
        self.kids[self.path(name)] = self.paths(children)
        if rate and not during:
            self.endless.add(self.path(name))
        c = colors(color)
        move = None if still else {"_class": "C_OP_BasicMovement", "m_Gravity": vec(gravity), "m_fDrag": float(drag)}
        radius = None
        if grow is not None or from_size is not None:
            radius = {"_class": "C_OP_InterpolateRadius", "m_flStartScale": float(1 if from_size is None else from_size),
                      "m_flEndScale": float(1 if grow is None else grow), "m_flBias": float(bias)}
        operators = [
            move, {"_class": "C_OP_Decay"}, radius,
            {"_class": "C_OP_FadeInSimple", "m_flFadeInTime": float(fade_in)} if fade_in else None,
            {"_class": "C_OP_FadeOutSimple", "m_flFadeOutTime": float(fade_out)} if fade_out else None,
            {"_class": "C_OP_ColorInterpolate", "m_ColorFade": colors(fade_to)[0]} if fade_to else None,
            {"_class": "C_OP_VectorNoise", "m_nFieldOutput": 0, "m_fl4NoiseScale": 0.5, "m_bAdditive": True,
             "m_vecOutputMin": [-float(noise)] * 3, "m_vecOutputMax": [float(noise)] * 3} if noise else None,
            {"_class": "C_OP_Spin", "m_nSpinRateDegrees": int(spin)} if spin else None,
            {"_class": "C_OP_PositionLock", "m_nControlPointNumber": lock,
             "m_bLockRot": True if lock_turn else None} if lock is not None else None, *ops]
        if still:  # held in place: it has to go when the game ends the effect, not when its own time is up
            end = "PARTICLE_ENDCAP_ENDCAP_ON"
            operators += [{"_class": "C_OP_RampScalarLinearSimple", "m_Rate": -9.0, "m_flEndTime": 9999.0, "m_nField": ALPHA2, "m_nOpEndCapState": end},
                          {"_class": "C_OP_AlphaDecay", "m_nOpEndCapState": end}]
        born = {"_class": "C_INIT_CreateWithinSphere", "m_nControlPointNumber": at, "m_fRadiusMax": float(inside)}
        if speed is not None:
            born["m_fSpeedMin"], born["m_fSpeedMax"] = pair(speed)
        if drift is not None:
            born["m_LocalCoordinateSystemSpeedMin"] = vec(drift)
            born["m_LocalCoordinateSystemSpeedMax"] = vec(drift_to or drift)
        initializers = [
            born, start(LIFE, life), {"_class": "C_INIT_InitFloat", "m_InputValue": number(size)}, start(ALPHA, alpha),
            start(TURN, turn, True), {"_class": "C_INIT_RandomColor", "m_ColorMin": c[0], "m_ColorMax": c[1]},
            {"_class": "C_INIT_RandomSequence", "m_nSequenceMax": frames} if frames else None,
            {"_class": "C_INIT_PositionOffset", "m_OffsetMin": vec(offset), "m_OffsetMax": vec(offset_to or offset),
             "m_bLocalCoords": True, "m_nControlPointNumber": at} if offset else None, *inits]
        emitters = [
            {"_class": "C_OP_InstantaneousEmitter", "m_nParticlesToEmit": number(count)} if count else None,
            {"_class": "C_OP_ContinuousEmitter", "m_flEmitRate": number(rate),
             "m_flEmissionDuration": number(during) if during else None} if rate else None]
        self.write(self.path(name), {
            "m_nMaxParticles": most, "m_Renderers": renderers, "m_Operators": [o for o in operators if o],
            "m_Initializers": [i for i in initializers if i], "m_Emitters": [e for e in emitters if e],
            "m_ForceGenerators": [{"_class": "C_OP_AttractToControlPoint", "m_nControlPointNumber": pull[0],
                                   "m_fForceAmount": number(pull[1]), "m_fFalloffPower": 0.0}] if pull else None,
            "m_Children": self.children(children) or None, **(body or {})})

    def sprites(self, name, texture, *, bright=1.0, add=True, flat=False, animate=None, **more):
        """Pictures that face the camera; `flat` lays them on the ground."""
        r = {"_class": "C_OP_RenderSprites", "m_flOverbrightFactor": float(bright), "m_vecTexturesInput": [{"m_hTexture": Res(texture)}]}
        if add:
            r["m_nOutputBlendMode"] = "PARTICLE_OUTPUT_BLEND_MODE_ADD"
        if flat:
            r["m_nOrientationType"] = "PARTICLE_ORIENTATION_WORLD_Z_ALIGNED"
        if animate:
            r["m_flAnimationRate"] = float(animate)
        self.layer(name, [r], **more)

    def sparks(self, name, texture=SPARK, *, bright=2.0, long=0.05, most_long=200, **more):
        """Streaks drawn out along their own flight."""
        self.layer(name, [{"_class": "C_OP_RenderTrails", "m_flOverbrightFactor": float(bright), "m_flMaxLength": float(most_long),
                           "m_flLengthFadeInTime": 0.03, "m_nOutputBlendMode": "PARTICLE_OUTPUT_BLEND_MODE_ADD",
                           "m_vecTexturesInput": [{"m_hTexture": Res(texture)}]}],
                   inits=[start(10, long)], **more)

    def ribbon(self, name, texture, *, bright=2.0, world=100.0, scroll=0.0, rate=60, **more):
        """A band through the particles in the order they were born: the trail of what moves."""
        self.layer(name, [{"_class": "C_OP_RenderRopes", "m_flOverbrightFactor": float(bright), "m_flTextureVWorldSize": float(world),
                           "m_flTextureVScrollRate": float(scroll), "m_nMinTesselation": 4, "m_nMaxTesselation": 4,
                           "m_nOutputBlendMode": "PARTICLE_OUTPUT_BLEND_MODE_ADD",
                           "m_vecTexturesInput": [{"m_hTexture": Res(texture)}]}], rate=rate, **more)

    def model(self, name, model, *, skin=0, sequence=0, speed_up=1.0, along=True, yaw=0.0, lock=0, life=10.0, size=1.0, **more):
        """One model held at a control point and turned the way it looks."""
        face = {"_class": "C_INIT_RemapInitialCPDirectionToRotation", "m_nFieldOutput": YAW, "m_nCP": lock, "m_flOffsetRot": float(yaw)}
        self.layer(name, [{"_class": "C_OP_RenderModels", "m_ModelList": [{"m_model": Res(model)}], "m_bAnimated": True,
                           "m_bForceLoopingAnimation": True, "m_bOrientZ": True, "m_nSkin": skin, "m_flAnimationRate": float(speed_up)}],
                   count=1, at=lock, lock=lock, still=True, life=life, size=size, inits=[face] if along else [],
                   body={"m_nConstantSequenceNumber1": sequence}, **more)

    def group(self, name, names):
        """Effects that start together under one name."""
        self.kids[self.path(name)] = self.paths(names)
        self.write(self.path(name), {"m_nMaxParticles": 1, "m_Children": self.children(names)})

    def projectile(self, name, flying=(), hit=(), texture=SPARK, size=17, color=(255, 255, 255, 10), bright=3.0, length=384):
        """What the game sends from control point 0 to 1 at the speed in 2. `flying` starts with it
        and sees the bullet at control point 3, `hit` plays where it lands."""
        self.kids[self.path(name)] = self.paths(hit)  # what flies ends with the bullet
        self.write(self.path(name), {
            "m_nMaxParticles": 1, "m_ConstantColor": colors(color)[0],
            "m_Renderers": [{"_class": "C_OP_RenderTrails", "m_flOverbrightFactor": float(bright), "m_flMaxLength": float(length),
                             "m_flLengthFadeInTime": 0.05, "m_flRadiusScale": number(0.5), "m_flTailAlphaScale": number(0),
                             "m_vecTexturesInput": [{"m_hTexture": Res(texture)}]}],
            "m_Operators": [
                {"_class": "C_OP_BasicMovement"}, {"_class": "C_OP_MaxVelocity", "m_nOverrideCP": 2, "m_flMaxVelocity": 600.0},
                {"_class": "C_OP_Decay", "m_nOpEndCapState": "PARTICLE_ENDCAP_ENDCAP_ON"},
                {"_class": "C_OP_SetChildControlPoints", "m_nFirstControlPoint": 3, "m_bSetOrientation": True},
                {"_class": "C_OP_DampenToCP", "m_flScale": 100.0, "m_flRange": 16.0, "m_nControlPointNumber": 1}],
            "m_Initializers": [{"_class": "C_INIT_CreateWithinSphere"}, {"_class": "C_INIT_InitFloat", "m_InputValue": number(size)},
                               {"_class": "C_INIT_InitFloat", "m_nOutputField": 1}, start(10, 0.2)],
            "m_Emitters": [{"_class": "C_OP_InstantaneousEmitter", "m_nParticlesToEmit": number(1)}],
            "m_ForceGenerators": [{"_class": "C_OP_AttractToControlPoint", "m_fForceAmount": number(1000000), "m_fFalloffPower": 0.0,
                                   "m_nControlPointNumber": 1}],
            "m_Children": self.children([*flying, *((h, "end") for h in hit)])})

    def save_as(self, path, name):
        """An effect of this folder under a path of the game's: that is what puts it into the game."""
        for s in sorted(set(self.streams(self.path(name)))):
            print(f"note: {path}: {s} streams without `during`: right for what the game ends (an ambient, a toggle), "
                  "in a cast or a hit it never stops")
        with open(os.path.join(self.src, *self.path(name).split("/")), encoding="utf-8") as f:
            body = f.read()
        file = os.path.join(self.src, *path.split("/"))
        os.makedirs(os.path.dirname(file), exist_ok=True)
        with open(file, "w", encoding="utf-8", newline="\n") as f:
            f.write(body)
