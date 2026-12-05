# rd_vall.py (qrenderdoc --python): env RD_IN, RD_OUT, RD_EID: every vertex position (POSITION, float3) the
# draw's indices reach, one "x y z" per line.
import os, traceback, struct
import renderdoc as rd
out = open(os.environ['RD_OUT'], 'w')
try:
    cap = rd.OpenCaptureFile(); cap.OpenFile(os.environ['RD_IN'], '', None)
    st, ctl = cap.OpenCapture(rd.ReplayOptions(), None)
    ctl.SetFrameEvent(int(os.environ['RD_EID']), True)
    ps = ctl.GetPipelineState()
    vbs = ps.GetVBuffers(); ib = ps.GetIBuffer()
    acts = []
    def walk(x):
        for y in x:
            acts.append(y); walk(y.children)
    walk(ctl.GetRootActions())
    act = [a for a in acts if a.eventId == int(os.environ['RD_EID'])][0]
    idx = ctl.GetBufferData(ib.resourceId, ib.byteOffset + act.indexOffset * ib.byteStride, act.numIndices * ib.byteStride)
    f = 'H' if ib.byteStride == 2 else 'I'
    ids = sorted(set(struct.unpack('<%d%s' % (act.numIndices, f), idx)))
    a = [x for x in ps.GetVertexInputs() if x.name == 'POSITION'][0]
    vb = vbs[a.vertexBuffer]
    lo = (ids[0] + act.baseVertex) * vb.byteStride; hi = (ids[-1] + act.baseVertex + 1) * vb.byteStride
    blob = ctl.GetBufferData(vb.resourceId, vb.byteOffset + lo, hi - lo)
    for v in ids:
        o = (v + act.baseVertex) * vb.byteStride - lo + a.byteOffset
        out.write('%.3f %.3f %.3f\n' % struct.unpack_from('<3f', blob, o))
    ctl.Shutdown(); cap.Shutdown()
except Exception:
    out.write(traceback.format_exc())
out.close()
os._exit(0)
