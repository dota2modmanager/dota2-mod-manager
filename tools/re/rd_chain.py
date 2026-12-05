# rd_chain.py (qrenderdoc --python): env RD_IN, RD_OUT, RD_SHADER (substring of a pixel shader's resource name):
# the draws with that shader and the targets they write, then every later draw or dispatch reading those targets,
# with its pixel shader's name, hash and the slot it reads them at.
import os, traceback, hashlib
import renderdoc as rd
out = open(os.environ['RD_OUT'], 'w')
try:
    cap = rd.OpenCaptureFile(); cap.OpenFile(os.environ['RD_IN'], '', None)
    st, ctl = cap.OpenCapture(rd.ReplayOptions(), None)
    key = os.environ['RD_SHADER'].lower()
    names = {r.resourceId: r.name for r in ctl.GetResources()}
    texs = {t.resourceId: t for t in ctl.GetTextures()}
    acts = []
    def walk(a):
        for x in a:
            acts.append(x); walk(x.children)
    walk(ctl.GetRootActions())
    made = {}
    for a in acts:
        if not (a.flags & (rd.ActionFlags.Drawcall | rd.ActionFlags.Dispatch)): continue
        ctl.SetFrameEvent(a.eventId, True)
        ps = ctl.GetPipelineState()
        sid = ps.GetShader(rd.ShaderStage.Pixel)
        if sid == rd.ResourceId.Null(): sid = ps.GetShader(rd.ShaderStage.Compute)
        sname = names.get(sid, '?')
        refl = ps.GetShaderReflection(rd.ShaderStage.Pixel) or ps.GetShaderReflection(rd.ShaderStage.Compute)
        h = hashlib.sha1(bytes(refl.rawBytes)).hexdigest()[:16] if refl else '-'
        reads = []
        for stage in (rd.ShaderStage.Pixel, rd.ShaderStage.Compute):
            for b in ps.GetReadOnlyResources(stage):
                r = b.descriptor.resource
                if r in made: reads.append('t%d<-%d' % (b.access.index, made[r]))
        if key in sname.lower():
            for o in ps.GetOutputTargets():
                if o.resource != rd.ResourceId.Null():
                    t = texs.get(o.resource)
                    made[o.resource] = a.eventId
                    out.write('MAKE %d %s %s %s %s\n' % (a.eventId, sname, h, '%dx%d' % (t.width, t.height) if t else '', t.format.Name() if t else ''))
        elif reads:
            tg = ' '.join('%dx%d %s' % (texs[o.resource].width, texs[o.resource].height, texs[o.resource].format.Name()) for o in ps.GetOutputTargets() if o.resource in texs)
            out.write('READ %d %s %s idx=%d | %s | out %s\n' % (a.eventId, sname, h, a.numIndices, ' '.join(reads), tg))
    ctl.Shutdown(); cap.Shutdown()
except Exception:
    out.write(traceback.format_exc())
out.close()
os._exit(0)
