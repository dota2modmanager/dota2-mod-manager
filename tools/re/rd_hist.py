# rd_hist.py (qrenderdoc --python): env RD_IN, RD_OUT, RD_EID (an event that wrote the target), RD_PX "x,y".
# RenderDoc's pixel history of that event's first colour target at the pixel: every event that touched it,
# whether it passed, and the colour before/after.
import os, traceback
import renderdoc as rd
out = open(os.environ['RD_OUT'], 'w')
try:
    x, y = (int(v) for v in os.environ['RD_PX'].split(','))
    cap = rd.OpenCaptureFile(); cap.OpenFile(os.environ['RD_IN'], '', None)
    st, ctl = cap.OpenCapture(rd.ReplayOptions(), None)
    ctl.SetFrameEvent(int(os.environ['RD_EID']), True)
    rt = ctl.GetPipelineState().GetOutputTargets()[0].resource
    for m in ctl.PixelHistory(rt, x, y, rd.Subresource(0, 0, 0), rd.CompType.Typeless):
        pre, post = m.preMod.col.floatValue, m.postMod.col.floatValue
        out.write('%d prim=%d passed=%s frag=%s | %.3f %.3f %.3f %.3f -> %.3f %.3f %.3f %.3f\n' % (
            m.eventId, m.primitiveID, m.Passed(), m.shaderOut.col.floatValue[:4] if m.shaderOut else '-',
            pre[0], pre[1], pre[2], pre[3], post[0], post[1], post[2], post[3]))
    ctl.Shutdown(); cap.Shutdown()
except Exception:
    out.write(traceback.format_exc())
out.close()
os._exit(0)
