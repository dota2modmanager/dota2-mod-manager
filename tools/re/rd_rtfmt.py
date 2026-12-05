# rd_rtfmt.py (qrenderdoc --python): env RD_IN, RD_OUT, RD_EID: the colour targets' view formats and blend at that event
import os, traceback
import renderdoc as rd
out = open(os.environ['RD_OUT'], 'w')
try:
    cap = rd.OpenCaptureFile(); cap.OpenFile(os.environ['RD_IN'], '', None)
    st, ctl = cap.OpenCapture(rd.ReplayOptions(), None)
    ctl.SetFrameEvent(int(os.environ['RD_EID']), True)
    ps = ctl.GetPipelineState()
    for d in ps.GetOutputTargets():
        out.write('target %s view format %s\n' % (d.resource, d.format.Name()))
    try:
        for b in ps.GetColorBlends():
            out.write('blend en=%s src=%s dst=%s op=%s\n' % (b.enabled, b.colorBlend.source, b.colorBlend.destination, b.colorBlend.operation))
    except Exception:
        out.write(traceback.format_exc())
    ctl.Shutdown(); cap.Shutdown()
except Exception:
    out.write(traceback.format_exc())
out.close()
os._exit(0)
