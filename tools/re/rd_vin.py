# rd_vin.py (qrenderdoc --python): env RD_IN, RD_OUT, RD_EID: the event's vertex inputs and the
# vertex shader's outputs for its first vertices (post-transform data).
import os, traceback, struct
import renderdoc as rd
out = open(os.environ['RD_OUT'], 'w')
try:
    cap = rd.OpenCaptureFile(); cap.OpenFile(os.environ['RD_IN'], '', None)
    st, ctl = cap.OpenCapture(rd.ReplayOptions(), None)
    ctl.SetFrameEvent(int(os.environ['RD_EID']), True)
    ps = ctl.GetPipelineState()
    for a in ps.GetVertexInputs():
        out.write('in %s fmt=%s buf=%d off=%d inst=%s\n' % (a.name, a.format.Name(), a.vertexBuffer, a.byteOffset, a.perInstance))
    vbs = ps.GetVBuffers()
    ib = ps.GetIBuffer()
    acts = []
    def walk(x):
        for y in x:
            acts.append(y); walk(y.children)
    walk(ctl.GetRootActions())
    act = [a for a in acts if a.eventId == int(os.environ['RD_EID'])][0]
    idx = ctl.GetBufferData(ib.resourceId, ib.byteOffset + act.indexOffset * ib.byteStride, act.numIndices * ib.byteStride)
    f = 'H' if ib.byteStride == 2 else 'I'
    ids = sorted(set(struct.unpack('<%d%s' % (act.numIndices, f), idx)))
    out.write('verts %s\n' % ids[:40])
    for a in ps.GetVertexInputs():
        vb = vbs[a.vertexBuffer]
        n = a.format.compCount; cb = a.format.compByteWidth
        for v in ids[:24]:
            o = vb.byteOffset + (v + act.baseVertex) * vb.byteStride + a.byteOffset
            d = ctl.GetBufferData(vb.resourceId, o, n * cb)
            if a.format.compType == rd.CompType.Float and cb == 4: vals = struct.unpack('<%df' % n, d)
            elif a.format.compType == rd.CompType.Float and cb == 2: vals = struct.unpack('<%de' % n, d)
            elif cb == 1: vals = tuple(x / 255 for x in d) if a.format.compType in (rd.CompType.UNorm, rd.CompType.UNormSRGB) else tuple(d)
            elif cb == 2: vals = struct.unpack('<%dh' % n, d)
            else: vals = struct.unpack('<%dI' % n, d)
            out.write('  %s v%d %s\n' % (a.name, v, ' '.join('%.3f' % x for x in vals)))
    ctl.Shutdown(); cap.Shutdown()
except Exception:
    out.write(traceback.format_exc())
out.close()
os._exit(0)
