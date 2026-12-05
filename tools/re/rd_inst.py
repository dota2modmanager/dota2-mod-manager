# rd_inst.py (qrenderdoc --python): env RD_IN, RD_OUT, RD_EID, RD_N: the event's per-instance vertex inputs,
# instance by instance (float formats and unorm8).
import os, traceback, struct
import renderdoc as rd
out = open(os.environ['RD_OUT'], 'w')
try:
    cap = rd.OpenCaptureFile(); cap.OpenFile(os.environ['RD_IN'], '', None)
    st, ctl = cap.OpenCapture(rd.ReplayOptions(), None)
    ctl.SetFrameEvent(int(os.environ['RD_EID']), True)
    ps = ctl.GetPipelineState(); vbs = ps.GetVBuffers()
    acts = []
    def walk(x):
        for y in x:
            acts.append(y); walk(y.children)
    walk(ctl.GetRootActions())
    act = [a for a in acts if a.eventId == int(os.environ['RD_EID'])][0]
    out.write('instances %d offset %d\n' % (act.numInstances, act.instanceOffset))
    for i in range(min(act.numInstances, int(os.environ.get('RD_N', '6')))):
        row = []
        for a in ps.GetVertexInputs():
            if not a.perInstance: continue
            vb = vbs[a.vertexBuffer]; n = a.format.compCount; cb = a.format.compByteWidth
            d = ctl.GetBufferData(vb.resourceId, vb.byteOffset + (i + act.instanceOffset) * vb.byteStride + a.byteOffset, n * cb)
            vals = struct.unpack('<%df' % n, d) if cb == 4 else tuple(x / 255 for x in d)
            row.append('%s(%s)' % (a.name, ' '.join('%.4g' % x for x in vals)))
        out.write('%d: %s\n' % (i, ' '.join(row)))
    ctl.Shutdown(); cap.Shutdown()
except Exception:
    out.write(traceback.format_exc())
out.close()
os._exit(0)
