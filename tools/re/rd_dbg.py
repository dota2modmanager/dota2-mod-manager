# rd_dbg.py (qrenderdoc --python): env RD_IN, RD_OUT, RD_EID, RD_PX "x,y;x,y" (pixels of the event's target).
# Debugs the first of those pixels the event's pixel shader ran on and writes every instruction with
# the registers it changed ("<next instruction> <reg> = values").
import os, traceback
import renderdoc as rd
out = open(os.environ['RD_OUT'], 'w')
try:
    pts = [tuple(int(v) for v in p.split(',')) for p in os.environ['RD_PX'].split(';')]
    cap = rd.OpenCaptureFile(); cap.OpenFile(os.environ['RD_IN'], '', None)
    st, ctl = cap.OpenCapture(rd.ReplayOptions(), None)
    ctl.SetFrameEvent(int(os.environ['RD_EID']), True)
    trace = None
    for (x, y) in pts:
        trace = ctl.DebugPixel(x, y, rd.DebugPixelInputs())
        if trace.debugger is not None:
            out.write('pixel %d,%d\n' % (x, y))
            break
        out.write('no trace %d,%d\n' % (x, y))
    if trace is not None and trace.debugger is not None:
        while True:
            states = ctl.ContinueDebug(trace.debugger)
            if not states: break
            for s in states:
                for ch in s.changes:
                    v = ch.after
                    vals = ' '.join('%.5g' % v.value.f32v[i] for i in range(v.columns))
                    out.write('%d %s = %s\n' % (s.nextInstruction, v.name, vals))
        ctl.FreeTrace(trace)
    ctl.Shutdown(); cap.Shutdown()
except Exception:
    out.write(traceback.format_exc())
out.close()
os._exit(0)
