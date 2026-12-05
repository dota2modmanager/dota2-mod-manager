# rd_out.py (qrenderdoc --python): env RD_IN, RD_OUT, RD_EID: the bytes of the first colour target of
# the action at RD_EID, as it stands after that action (format in RD_OUT.txt).
import os, traceback
import renderdoc as rd
out = open(os.environ['RD_OUT'] + '.txt', 'w')
try:
    cap = rd.OpenCaptureFile(); cap.OpenFile(os.environ['RD_IN'], '', None)
    st, ctl = cap.OpenCapture(rd.ReplayOptions(), None)
    eid = int(os.environ['RD_EID'])
    acts = []
    def walk(a):
        for x in a:
            acts.append(x); walk(x.children)
    walk(ctl.GetRootActions())
    a = [x for x in acts if x.eventId == eid][0]
    rt = a.outputs[0]
    ctl.SetFrameEvent(eid, True)
    t = [x for x in ctl.GetTextures() if x.resourceId == rt][0]
    data = bytes(ctl.GetTextureData(rt, rd.Subresource(0, 0, 0)))
    open(os.environ['RD_OUT'], 'wb').write(data)
    out.write('%dx%d %s %d bytes\n' % (t.width, t.height, t.format.Name(), len(data)))
    ctl.Shutdown(); cap.Shutdown()
except Exception:
    out.write(traceback.format_exc())
out.close()
os._exit(0)
