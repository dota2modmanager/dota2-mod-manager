# rd_acts.py (qrenderdoc --python): env RD_IN, RD_OUT, RD_FROM, RD_TO. Lists every action in that event
# range with its outputs (render targets) so passes that write a given target can be found.
import os, traceback
import renderdoc as rd
out = open(os.environ['RD_OUT'], 'w')
try:
    cap = rd.OpenCaptureFile(); cap.OpenFile(os.environ['RD_IN'], '', None)
    st, ctl = cap.OpenCapture(rd.ReplayOptions(), None)
    names = {r.resourceId: r.name for r in ctl.GetResources()}
    lo, hi = int(os.environ['RD_FROM']), int(os.environ['RD_TO'])
    def walk(acts):
        for a in acts:
            if a.children: walk(a.children)
            if lo <= a.eventId <= hi:
                outs = [names.get(o, str(o)) for o in a.outputs if o != rd.ResourceId.Null()]
                cp = ''
                if a.flags & rd.ActionFlags.Copy or a.flags & rd.ActionFlags.Resolve:
                    cp = ' src=%s dst=%s' % (names.get(a.copySource, ''), names.get(a.copyDestination, ''))
                out.write('%d %s | %s%s\n' % (a.eventId, a.GetName(ctl.GetStructuredFile()), ','.join(outs), cp))
    walk(ctl.GetRootActions())
    ctl.Shutdown(); cap.Shutdown()
except Exception:
    out.write(traceback.format_exc())
out.close()
os._exit(0)
