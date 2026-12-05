# rd_delta.py (qrenderdoc --python): env RD_IN, RD_OUT (a folder), RD_EIDS (comma-separated): for each draw, its first
# colour target before and after it, as <eid>_before.bin / <eid>_after.bin, with <eid>.txt "width height format".
# Compare them outside (numpy is not in RenderDoc's Python).
import os, traceback
import renderdoc as rd
d = os.environ['RD_OUT']; os.makedirs(d, exist_ok=True)
log = open(os.path.join(d, 'log.txt'), 'w')
try:
    cap = rd.OpenCaptureFile(); cap.OpenFile(os.environ['RD_IN'], '', None)
    st, ctl = cap.OpenCapture(rd.ReplayOptions(), None)
    acts = []
    def walk(a):
        for x in a:
            acts.append(x); walk(x.children)
    walk(ctl.GetRootActions())
    ids = [a.eventId for a in acts]
    texs = {t.resourceId: t for t in ctl.GetTextures()}
    for eid in [int(x) for x in os.environ['RD_EIDS'].split(',')]:
        i = ids.index(eid)
        ctl.SetFrameEvent(eid, True)
        tgt = [o.resource for o in ctl.GetPipelineState().GetOutputTargets() if o.resource != rd.ResourceId.Null()][0]
        t = texs[tgt]
        open(os.path.join(d, '%d_after.bin' % eid), 'wb').write(bytes(ctl.GetTextureData(tgt, rd.Subresource(0, 0, 0))))
        ctl.SetFrameEvent(ids[i - 1], True)
        open(os.path.join(d, '%d_before.bin' % eid), 'wb').write(bytes(ctl.GetTextureData(tgt, rd.Subresource(0, 0, 0))))
        open(os.path.join(d, '%d.txt' % eid), 'w').write('%d %d %s' % (t.width, t.height, t.format.Name()))
        log.write('%d ok\n' % eid)
    ctl.Shutdown(); cap.Shutdown()
except Exception:
    log.write(traceback.format_exc())
log.close()
os._exit(0)
