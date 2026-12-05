# rd_save.py (qrenderdoc --python): env RD_IN, RD_OUT (folder), RD_EIDS "e1,e2": each event's first colour
# target after it ran, as <eid>.png, plus list.txt: every action up to the last event with its targets' names.
import os, traceback
import renderdoc as rd
o = os.environ['RD_OUT']
out = open(os.path.join(o, 'list.txt'), 'w')
try:
    cap = rd.OpenCaptureFile(); cap.OpenFile(os.environ['RD_IN'], '', None)
    st, ctl = cap.OpenCapture(rd.ReplayOptions(), None)
    names = {r.resourceId: r.name for r in ctl.GetResources()}
    texs = {t.resourceId: t for t in ctl.GetTextures()}
    eids = [int(v) for v in os.environ['RD_EIDS'].split(',')]
    acts = []
    def walk(a):
        for x in a:
            acts.append(x); walk(x.children)
    walk(ctl.GetRootActions())
    sdf = ctl.GetStructuredFile()
    for a in acts:
        if a.eventId > max(eids): break
        if not (a.flags & (rd.ActionFlags.Drawcall | rd.ActionFlags.Dispatch | rd.ActionFlags.Clear | rd.ActionFlags.Resolve | rd.ActionFlags.Copy)): continue
        tg = [names.get(r, str(r))[:36] + ('(%dx%d ms%d)' % (texs[r].width, texs[r].height, texs[r].msSamp) if r in texs else '') for r in a.outputs if r != rd.ResourceId.Null()]
        out.write('%d %s idx=%d inst=%d -> %s\n' % (a.eventId, a.GetName(sdf)[:50], a.numIndices, a.numInstances, ', '.join(tg)))
    for e in eids:
        ctl.SetFrameEvent(e, True)
        rt = ctl.GetPipelineState().GetOutputTargets()[0].resource
        s = rd.TextureSave(); s.resourceId = rt; s.destType = rd.FileType.PNG; s.alpha = rd.AlphaMapping.Discard
        ctl.SaveTexture(s, os.path.join(o, '%d.png' % e))
    ctl.Shutdown(); cap.Shutdown()
except Exception:
    out.write(traceback.format_exc())
out.close()
os._exit(0)
