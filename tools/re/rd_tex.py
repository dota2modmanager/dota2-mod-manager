# rd_tex.py (qrenderdoc --python): env RD_IN, RD_OUT, RD_EID, RD_NAME: the bytes of the texture of that name bound at that event
import os, traceback
import renderdoc as rd
out = open(os.environ['RD_OUT'] + '.txt', 'w')
try:
    cap = rd.OpenCaptureFile(); cap.OpenFile(os.environ['RD_IN'], '', None)
    st, ctl = cap.OpenCapture(rd.ReplayOptions(), None)
    ctl.SetFrameEvent(int(os.environ['RD_EID']), True)
    for r in ctl.GetResources():
        if r.name == os.environ['RD_NAME']:
            t = [x for x in ctl.GetTextures() if x.resourceId == r.resourceId][0]
            data = bytes(ctl.GetTextureData(r.resourceId, rd.Subresource(0, 0, 0)))
            open(os.environ['RD_OUT'], 'wb').write(data)
            out.write('%dx%d %s %d bytes\n' % (t.width, t.height, t.format.Name(), len(data)))
    ctl.Shutdown(); cap.Shutdown()
except Exception:
    out.write(traceback.format_exc())
out.close()
os._exit(0)
