# rd_dump.py: run inside qrenderdoc (--python). Env RD_IN = capture .rdc, RD_OUT = output folder.
# Writes draws.json (every draw: event id, name, shaders, bound textures, raw cbuffer floats of VS/PS/CS)
# and one disassembly per unique pixel/compute shader (shaders/<id>.txt).
import os, json, struct, hashlib, traceback
import renderdoc as rd

src, out = os.environ['RD_IN'], os.environ['RD_OUT']
os.makedirs(os.path.join(out, 'shaders'), exist_ok=True)
log = open(os.path.join(out, 'log.txt'), 'w')
try:
    cap = rd.OpenCaptureFile()
    st = cap.OpenFile(src, '', None)
    log.write('open %s\n' % st)
    st, ctl = cap.OpenCapture(rd.ReplayOptions(), None)
    log.write('replay %s\n' % st)
    sdf = ctl.GetStructuredFile()
    acts = []
    def walk(a):
        for x in a:
            acts.append(x)
            walk(x.children)
    walk(ctl.GetRootActions())
    names = {r.resourceId: r.name for r in ctl.GetResources()}
    seen = set()
    draws = []
    for a in acts:
        flags = a.flags
        if not (flags & rd.ActionFlags.Drawcall or flags & rd.ActionFlags.Dispatch):
            continue
        ctl.SetFrameEvent(a.eventId, False)
        ps = ctl.GetPipelineState()
        d = {'eid': a.eventId, 'name': a.GetName(sdf), 'stages': {}}
        stages = [rd.ShaderStage.Compute] if flags & rd.ActionFlags.Dispatch else [rd.ShaderStage.Vertex, rd.ShaderStage.Pixel]
        for stage in stages:
            refl = ps.GetShaderReflection(stage)
            if refl is None:
                continue
            sid = str(ps.GetShader(stage))
            h = hashlib.sha1(bytes(refl.rawBytes)).hexdigest()[:16]
            s = {'id': sid, 'hash': h, 'cb': {}, 'tex': []}
            if stage != rd.ShaderStage.Vertex and h not in seen:
                seen.add(h)
                try:
                    tgt = ctl.GetDisassemblyTargets(True)[0]
                    txt = ctl.DisassembleShader(ps.GetGraphicsPipelineObject() if stage != rd.ShaderStage.Compute else ps.GetComputePipelineObject(), refl, tgt)
                    open(os.path.join(out, 'shaders', h + '.txt'), 'w').write(txt)
                except Exception as e:
                    log.write('disasm %s\n' % e)
            for i, cb in enumerate(refl.constantBlocks):
                b = ps.GetConstantBlock(stage, i, 0)
                rid = b.descriptor.resource
                size = b.descriptor.byteSize
                if rid == rd.ResourceId.Null() or size == 0:
                    continue
                data = ctl.GetBufferData(rid, b.descriptor.byteOffset, min(size, 4096 * 16))
                n = len(data) // 4
                s['cb'][str(cb.fixedBindNumber)] = {'name': cb.name, 'f': list(struct.unpack('<%df' % n, bytes(data[:n * 4])))}
            for i, r in enumerate(ps.GetReadOnlyResources(stage)):
                rid = r.descriptor.resource
                if rid != rd.ResourceId.Null():
                    s['tex'].append([r.access.index, names.get(rid, str(rid))])
            d['stages'][str(stage).split('.')[-1]] = s
        draws.append(d)
    json.dump(draws, open(os.path.join(out, 'draws.json'), 'w'))
    log.write('draws %d\n' % len(draws))
    ctl.Shutdown(); cap.Shutdown()
except Exception:
    log.write(traceback.format_exc())
log.close()
os._exit(0)
