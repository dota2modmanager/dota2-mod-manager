# rd_names.py (qrenderdoc --python): env RD_IN, RD_OUT, RD_EID, RD_NAME: every texture of that name at that
# event, with its format and the mean of its first channels (several resources can share one name).
import os, traceback, struct
import renderdoc as rd
out = open(os.environ['RD_OUT'], 'w')
try:
    cap = rd.OpenCaptureFile(); cap.OpenFile(os.environ['RD_IN'], '', None)
    st, ctl = cap.OpenCapture(rd.ReplayOptions(), None)
    ctl.SetFrameEvent(int(os.environ['RD_EID']), True)
    texs = {t.resourceId: t for t in ctl.GetTextures()}
    for r in ctl.GetResources():
        if r.name == os.environ['RD_NAME'] and r.resourceId in texs:
            t = texs[r.resourceId]
            data = bytes(ctl.GetTextureData(r.resourceId, rd.Subresource(0, 0, 0)))
            nz = sum(1 for b in data[::997] if b)
            out.write('%s %dx%d %s bytes %d nonzero-sample %d/%d\n' % (r.resourceId, t.width, t.height, t.format.Name(), len(data), nz, len(data[::997])))
    ctl.Shutdown(); cap.Shutdown()
except Exception:
    out.write(traceback.format_exc())
out.close()
os._exit(0)
