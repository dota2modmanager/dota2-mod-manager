# rd_readers.py (qrenderdoc --python): env RD_IN, RD_OUT, RD_MATCH (substring of a resource name, case-insensitive):
# the resources whose names match, and every draw or dispatch that reads one (stage, slot) or writes one (as a target).
import os, traceback, hashlib
import renderdoc as rd
out = open(os.environ['RD_OUT'], 'w')
try:
    cap = rd.OpenCaptureFile(); cap.OpenFile(os.environ['RD_IN'], '', None)
    st, ctl = cap.OpenCapture(rd.ReplayOptions(), None)
    key = os.environ['RD_MATCH'].lower()
    names = {r.resourceId: r.name for r in ctl.GetResources()}
    texs = {t.resourceId: t for t in ctl.GetTextures()}
    want = {rid for rid, n in names.items() if key in n.lower()}
    for rid in want:
        t = texs.get(rid)
        out.write('RES %s %s %s\n' % (names[rid], '%dx%d' % (t.width, t.height) if t else '', t.format.Name() if t else ''))
    acts = []
    def walk(a):
        for x in a:
            acts.append(x); walk(x.children)
    walk(ctl.GetRootActions())
    for a in acts:
        if not (a.flags & (rd.ActionFlags.Drawcall | rd.ActionFlags.Dispatch)): continue
        ctl.SetFrameEvent(a.eventId, True)
        ps = ctl.GetPipelineState()
        hits = []
        for stage in (rd.ShaderStage.Pixel, rd.ShaderStage.Compute):
            for b in ps.GetReadOnlyResources(stage):
                if b.descriptor.resource in want: hits.append('read %s t%d %s' % (stage, b.access.index, names[b.descriptor.resource]))
            for b in ps.GetReadWriteResources(stage):
                if b.descriptor.resource in want: hits.append('rw %s u%d %s' % (stage, b.access.index, names[b.descriptor.resource]))
        for o in ps.GetOutputTargets():
            if o.resource in want: hits.append('write %s' % names[o.resource])
        if hits:
            refl = ps.GetShaderReflection(rd.ShaderStage.Pixel) or ps.GetShaderReflection(rd.ShaderStage.Compute)
            h = hashlib.sha1(bytes(refl.rawBytes)).hexdigest()[:16] if refl else '-'
            out.write('%d %s idx=%d ps=%s | %s\n' % (a.eventId, a.customName or '', a.numIndices, h, '; '.join(hits)))
    ctl.Shutdown(); cap.Shutdown()
except Exception:
    out.write(traceback.format_exc())
out.close()
os._exit(0)
