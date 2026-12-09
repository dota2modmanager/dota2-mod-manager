# rd_dpick.py (qrenderdoc --python): env RD_IN, RD_OUT, RD_EID, RD_PX "x,y;..": the bound depth target's value at those pixels
import os, traceback
import renderdoc as rd
out = open(os.environ['RD_OUT'], 'w')
try:
    cap = rd.OpenCaptureFile(); cap.OpenFile(os.environ['RD_IN'], '', None)
    st, ctl = cap.OpenCapture(rd.ReplayOptions(), None)
    ctl.SetFrameEvent(int(os.environ['RD_EID']), True)
    ps = ctl.GetPipelineState()
    d = ps.GetDepthTarget()
    tex = [t for t in ctl.GetTextures() if t.resourceId == d.resource][0]
    out.write('depth %s %dx%d ms=%d fmt=%s\n' % (d.resource, tex.width, tex.height, tex.msSamp, tex.format.Name()))
    c = ps.GetOutputTargets()[0].resource
    ct = [t for t in ctl.GetTextures() if t.resourceId == c][0]
    out.write('colour %dx%d ms=%d\n' % (ct.width, ct.height, ct.msSamp))
    for p in os.environ['RD_PX'].split(';'):
        x, y = (int(v) for v in p.split(','))
        for s in range(max(1, tex.msSamp)):
            v = ctl.PickPixel(d.resource, x, y, rd.Subresource(0, 0, s), rd.CompType.Depth)
            out.write('%d,%d s%d %s\n' % (x, y, s, v.floatValue[:2]))
    ctl.Shutdown(); cap.Shutdown()
except Exception:
    out.write(traceback.format_exc())
out.close()
os._exit(0)
