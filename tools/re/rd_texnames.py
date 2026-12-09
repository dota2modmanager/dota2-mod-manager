# rd_texnames.py (qrenderdoc --python): env RD_IN, RD_OUT, optional RD_MATCH: the names of the frame's textures
# (those containing RD_MATCH, case-insensitive), with size and format.
import os, traceback
import renderdoc as rd
out = open(os.environ['RD_OUT'], 'w')
try:
    cap = rd.OpenCaptureFile(); cap.OpenFile(os.environ['RD_IN'], '', None)
    st, ctl = cap.OpenCapture(rd.ReplayOptions(), None)
    key = os.environ.get('RD_MATCH', '').lower()
    texs = {t.resourceId: t for t in ctl.GetTextures()}
    for r in ctl.GetResources():
        t = texs.get(r.resourceId)
        if t and key in r.name.lower():
            out.write('%s %s %dx%d %s\n' % (r.resourceId, r.name, t.width, t.height, t.format.Name()))
    ctl.Shutdown(); cap.Shutdown()
except Exception:
    out.write(traceback.format_exc())
out.close()
os._exit(0)
