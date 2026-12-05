# rd_draw.py (qrenderdoc --python): env RD_IN, RD_OUT, RD_EIDS "e1,e2": each action's indices, instances, offsets
import os, traceback
import renderdoc as rd
out = open(os.environ['RD_OUT'], 'w')
try:
    cap = rd.OpenCaptureFile(); cap.OpenFile(os.environ['RD_IN'], '', None)
    st, ctl = cap.OpenCapture(rd.ReplayOptions(), None)
    want = {int(x) for x in os.environ['RD_EIDS'].split(',')}
    acts = []
    def walk(a):
        for x in a:
            acts.append(x); walk(x.children)
    walk(ctl.GetRootActions())
    sdf = ctl.GetStructuredFile()
    for a in acts:
        if a.eventId in want:
            out.write('%d %s idx=%d inst=%d idxoff=%d base=%d instoff=%d\n' % (a.eventId, a.GetName(sdf), a.numIndices, a.numInstances, a.indexOffset, a.baseVertex, a.instanceOffset))
    ctl.Shutdown(); cap.Shutdown()
except Exception:
    out.write(traceback.format_exc())
out.close()
os._exit(0)
