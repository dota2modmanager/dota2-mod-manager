# rd_cover.py (qrenderdoc --python): env RD_IN, RD_OUT, RD_FROM, RD_TO, RD_PX "x,y": which draws in
# [RD_FROM, RD_TO] run their pixel shader at that pixel (a pixel debug that finds a fragment).
import os, traceback
import renderdoc as rd
out = open(os.environ['RD_OUT'], 'w')
try:
    x, y = (int(v) for v in os.environ['RD_PX'].split(','))
    lo, hi = int(os.environ['RD_FROM']), int(os.environ['RD_TO'])
    cap = rd.OpenCaptureFile(); cap.OpenFile(os.environ['RD_IN'], '', None)
    st, ctl = cap.OpenCapture(rd.ReplayOptions(), None)
    acts = []
    def walk(a):
        for z in a:
            acts.append(z); walk(z.children)
    walk(ctl.GetRootActions())
    for a in acts:
        if a.eventId < lo or a.eventId > hi or not (a.flags & rd.ActionFlags.Drawcall): continue
        ctl.SetFrameEvent(a.eventId, True)
        inp = rd.DebugPixelInputs()
        t = ctl.DebugPixel(x, y, inp)
        if t is not None and t.debugger is not None:
            out.write('%d covers\n' % a.eventId); out.flush()
            ctl.FreeTrace(t)
    ctl.Shutdown(); cap.Shutdown()
except Exception:
    out.write(traceback.format_exc())
out.close()
os._exit(0)
