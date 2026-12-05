# rd_ps_uses.py (qrenderdoc --python): env RD_IN, RD_OUT, RD_HASH (first 16 hex of sha1 of the PS bytes, as
# rd_pix.py prints), optional RD_FROM/RD_TO: every draw with that pixel shader, its pixel-stage textures,
# index count and the first 24 floats of cb0.
import os, traceback, struct, hashlib
import renderdoc as rd
out = open(os.environ['RD_OUT'], 'w')
try:
    cap = rd.OpenCaptureFile(); cap.OpenFile(os.environ['RD_IN'], '', None)
    st, ctl = cap.OpenCapture(rd.ReplayOptions(), None)
    names = {r.resourceId: r.name for r in ctl.GetResources()}
    lo, hi = int(os.environ.get('RD_FROM', 0)), int(os.environ.get('RD_TO', 10 ** 9))
    acts = []
    def walk(a):
        for x in a:
            acts.append(x); walk(x.children)
    walk(ctl.GetRootActions())
    seen = {}
    for a in acts:
        if not (a.flags & rd.ActionFlags.Drawcall) or not lo <= a.eventId <= hi: continue
        ctl.SetFrameEvent(a.eventId, True)
        ps = ctl.GetPipelineState()
        refl = ps.GetShaderReflection(rd.ShaderStage.Pixel)
        if not refl: continue
        rid = ps.GetShader(rd.ShaderStage.Pixel)
        h = seen.get(rid) or hashlib.sha1(bytes(refl.rawBytes)).hexdigest()[:16]
        seen[rid] = h
        if h != os.environ['RD_HASH']: continue
        tx = ' '.join('t%d=%s' % (b.access.index, names.get(b.descriptor.resource, '?')) for b in ps.GetReadOnlyResources(rd.ShaderStage.Pixel))
        b = ps.GetConstantBlock(rd.ShaderStage.Pixel, 0, 0).descriptor
        data = ctl.GetBufferData(b.resource, b.byteOffset, 96)
        f = struct.unpack('%df' % (len(data) // 4), data)
        out.write('%d idx=%d inst=%d %s | cb0 %s\n' % (a.eventId, a.numIndices, a.numInstances, tx, ' '.join('%.4g' % x for x in f)))
    ctl.Shutdown(); cap.Shutdown()
except Exception:
    out.write(traceback.format_exc())
out.close()
os._exit(0)
