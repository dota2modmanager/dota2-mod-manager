"""Write particle systems of your own as KV3 text, for `modkit compile` to build.

    python scripts/particles.py "<install>/content/dota_addons/<addon>"

writes an example: particles/example/ring.vpcf (one burst) with sparks.vpcf as its child (a stream
that stops by itself). Import the module to write your own:

    from particles import system
    system(addon, "particles/mymod/burst.vpcf", burst=30, life=(0.4, 0.8), radius=(8, 14),
           ring=(20, 60), speed=(80, 200), color=(120, 200, 255))

A stream needs `duration=` (seconds) or `forever=True`. The game starts a cast's effect and never
destroys it, so a continuous emitter without a duration runs for the rest of the match. Use
`forever` only in an effect the game ends itself: a toggle, a channel, an ambient.

A texture of your own is a PNG with a .vtex beside it: texture(addon, "materials/particle/mymod/x")
writes the .vtex for x.png, and the system takes tex="materials/particle/mymod/x.vtex".
"""
import os
import sys

HEAD = ('<!-- kv3 encoding:text:version{e21c7f3c-8a33-41c5-9977-a76d3a32aa0d} '
        'format:vpcf45:version{73c3d623-a141-4df2-b548-41dd786e6300} -->\n')
GLOW = "materials/particle/particle_glow_05.vtex"

VTEX = '''<!-- dmx encoding keyvalues2_noids 1 format vtex 1 -->
"CDmeVtex"
{
	"m_inputTextureArray" "element_array"
	[
		"CDmeInputTexture"
		{
			"m_name" "string" "SheetTexture"
			"m_fileName" "string" "%s.png"
			"m_colorSpace" "string" "srgb"
			"m_typeString" "string" "2D"
		}
	]
	"m_outputTypeString" "string" "2D"
	"m_outputFormat" "string" "BC7"
	"m_textureOutputChannelArray" "element_array"
	[
		"CDmeTextureOutputChannel"
		{
			"m_inputTextureArray" "string_array" [ "SheetTexture" ]
			"m_srcChannels" "string" "rgba"
			"m_dstChannels" "string" "rgba"
			"m_mipAlgorithm" "CDmeImageProcessor"
			{
				"m_algorithm" "string" "Box"
				"m_stringArg" "string" ""
				"m_vFloat4Arg" "vector4" "0 0 0 0"
			}
			"m_outputColorSpace" "string" "srgb"
		}
	]
}
'''


def _write(addon, rel, text):
    path = os.path.join(addon, rel)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)


def texture(addon, rel):
    """The .vtex for <rel>.png, both inside the addon's content folder."""
    _write(addon, rel + ".vtex", VTEX % rel)


def _kv(v, depth=0):
    pad = "\t" * depth
    if isinstance(v, bool):
        return "true" if v else "false"
    if isinstance(v, str):
        return v if v.startswith("resource:") else '"%s"' % v
    if isinstance(v, (int, float)):
        return str(v)
    if isinstance(v, tuple):
        return "[ %s ]" % ", ".join(str(x) for x in v)
    if isinstance(v, list):
        return "[\n" + "".join("%s\t%s,\n" % (pad, _kv(x, depth + 1)) for x in v) + pad + "]"
    return "{\n" + "".join("%s\t%s = %s\n" % (pad, k, _kv(x, depth + 1)) for k, x in v.items()) + pad + "}"


def _op(cls, **kw):
    return dict(_class=cls, **kw)


def _number(a, b=None):
    if b is None or a == b:
        return {"m_nType": "PF_TYPE_LITERAL", "m_flLiteralValue": float(a)}
    return {"m_nType": "PF_TYPE_RANDOM_UNIFORM", "m_flRandomMin": float(a), "m_flRandomMax": float(b),
            "m_nRandomMode": "PF_RANDOM_MODE_CONSTANT"}


def _init(field, a, b):
    return _op("C_INIT_InitFloat", m_InputValue=_number(a, b), m_nOutputField=field)


def system(addon, rel, burst=0, rate=0, duration=None, forever=False, children=(), max_particles=64,
           life=(1.0, 1.0), radius=(10, 10), alpha=(1.0, 1.0), color=(255, 255, 255), color2=None,
           ring=(0, 0), height=(0, 0), speed=(0, 0), gravity=0.0, spin=0.0, orbit=0.0, lock=False,
           grow=None, fade=(0.1, 0.3), tex=GLOW, flat=False, additive=True, bright=1.0):
    """One system with at most one emitter, drawn as sprites round control point 0.

    ring and height: where particles are born (distance from the point, offset up).
    speed: outward. gravity: units/s^2 downwards. orbit: degrees/s round the vertical axis.
    flat: lie on the ground. grow: (start, end) radius scale over the life. children: .vpcf paths.
    """
    if burst and rate:
        raise ValueError("one emitter per system: put the stream in a child")
    if rate and duration is None and not forever:
        raise ValueError("%s: a stream needs duration= or forever=True" % rel)
    s = {"_class": "CParticleSystemDefinition", "m_nBehaviorVersion": 12, "m_nMaxParticles": max_particles}
    if burst or rate:
        if burst:
            emitter = _op("C_OP_InstantaneousEmitter", m_nParticlesToEmit=_number(burst))
        else:
            emitter = _op("C_OP_ContinuousEmitter", m_flEmitRate=_number(rate))
            if not forever:
                emitter["m_flEmissionDuration"] = _number(duration)
        s["m_Emitters"] = [emitter]
        s["m_Initializers"] = [
            _init(1, *life), _init(3, *radius), _init(7, *alpha), _init(4, 0, 360),
            _op("C_INIT_CreateWithinSphereTransform", m_TransformInput={"m_nControlPoint": 0},
                m_fRadiusMin=float(ring[0]), m_fRadiusMax=float(ring[1]), m_vecDistanceBias=(1.0, 1.0, 0.0),
                m_fSpeedMin=float(speed[0]), m_fSpeedMax=float(speed[1])),
            _op("C_INIT_PositionOffset", m_OffsetMin=(0.0, 0.0, float(height[0])),
                m_OffsetMax=(0.0, 0.0, float(height[1]))),
            _op("C_INIT_RandomColor", m_ColorMin=tuple(color) + (255,), m_ColorMax=tuple(color2 or color) + (255,)),
        ]
        ops = [_op("C_OP_Decay"), _op("C_OP_FadeInSimple", m_flFadeInTime=float(fade[0])),
               _op("C_OP_FadeOutSimple", m_flFadeOutTime=float(fade[1])),
               _op("C_OP_BasicMovement", m_Gravity=(0.0, 0.0, float(-gravity)))]
        if spin:
            s["m_Initializers"].append(_init(5, -spin, spin))
            ops.append(_op("C_OP_SpinUpdate"))
        if orbit:
            ops.append(_op("C_OP_MovementRotateParticleAroundAxis", m_vecRotAxis=(0.0, 0.0, 1.0),
                           m_flRotRate=float(orbit)))
        if grow:
            ops.append(_op("C_OP_InterpolateRadius", m_flStartScale=float(grow[0]), m_flEndScale=float(grow[1])))
        if lock:
            ops.append(_op("C_OP_PositionLock", m_nControlPointNumber=0))
        s["m_Operators"] = ops
        sprite = _op("C_OP_RenderSprites", m_flOverbrightFactor=float(bright),
                     m_vecTexturesInput=[{"m_hTexture": 'resource:"%s"' % tex}])
        if additive:
            sprite["m_nOutputBlendMode"] = "PARTICLE_OUTPUT_BLEND_MODE_ADD"
        if flat:
            sprite["m_nOrientationType"] = "PARTICLE_ORIENTATION_WORLD_Z_ALIGNED"
        s["m_Renderers"] = [sprite]
    if children:
        s["m_Children"] = [{"m_ChildRef": 'resource:"%s"' % c} for c in children]
    _write(addon, rel, HEAD + _kv(s) + "\n")
    return rel


def example(addon):
    sparks = system(addon, "particles/example/sparks.vpcf", rate=30, duration=1.0, life=(0.5, 0.9),
                    radius=(4, 8), ring=(40, 80), height=(10, 80), color=(120, 200, 255), orbit=90, lock=True)
    system(addon, "particles/example/ring.vpcf", burst=24, life=(0.4, 0.7), radius=(10, 18), ring=(20, 40),
           speed=(150, 260), height=(20, 40), color=(255, 200, 90), children=[sparks])


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    example(sys.argv[1])
    print("wrote particles/example/ring.vpcf and sparks.vpcf")
