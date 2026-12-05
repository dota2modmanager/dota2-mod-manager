# rd_findvs.py (qrenderdoc --python): env RD_IN, RD_OUT, RD_NEEDLE: every draw whose vertex shader's
# disassembly holds RD_NEEDLE, with its cb0 (floats) - e.g. the wind shader by its "l(128.000000)".
import os, traceback, struct
import renderdoc as rd
out = open(os.environ['RD_OUT'], 'w')
try:
    cap = rd.OpenCaptureFile(); cap.OpenFile(os.environ['RD_IN'], '', None)
    st, ctl = cap.OpenCapture(rd.ReplayOptions(), None)
    acts = []
    def walk(a):
        for x in a:
            acts.append(x); walk(x.children)
    walk(ctl.GetRootActions())
    tgt = ctl.GetDisassemblyTargets(True)[0]
    seen = {}
    n = 0
    for a in acts:
        if not (a.flags & rd.ActionFlags.Drawcall): continue
        ctl.SetFrameEvent(a.eventId, False)
        ps = ctl.GetPipelineState()
        refl = ps.GetShaderReflection(rd.ShaderStage.Vertex)
        if refl is None: continue
        rid = refl.resourceId
        if rid not in seen:
            seen[rid] = os.environ['RD_NEEDLE'] in ctl.DisassembleShader(ps.GetGraphicsPipelineObject(), refl, tgt)
        if not seen[rid]: continue
        b = ps.GetConstantBlock(rd.ShaderStage.Vertex, 0, 0).descriptor
        data = ctl.GetBufferData(b.resource, b.byteOffset, min(b.byteSize, 256))
        f = struct.unpack('%df' % (len(data) // 4), data)
        out.write('%d inst=%d idx=%d cb0 %s\n' % (a.eventId, a.numInstances, a.numIndices, ' '.join('%.4g' % x for x in f)))
        n += 1
        if n > 200: break
    ctl.Shutdown(); cap.Shutdown()
except Exception:
    out.write(traceback.format_exc())
out.close()
os._exit(0)
