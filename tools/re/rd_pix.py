# rd_pix.py (qrenderdoc --python): env RD_IN capture, RD_OUT text file, RD_PX "x,y;x,y" screen pixels (1920x1080).
# For every draw/dispatch from the first full-screen-sized colour target on, the value of its first
# colour target at those pixels after it ran: where along the frame a pixel changes.
import os, traceback
import renderdoc as rd
out = open(os.environ['RD_OUT'], 'w')
try:
    pts = [tuple(int(v) for v in p.split(',')) for p in os.environ['RD_PX'].split(';')]
    cap = rd.OpenCaptureFile(); cap.OpenFile(os.environ['RD_IN'], '', None)
    st, ctl = cap.OpenCapture(rd.ReplayOptions(), None)
    sdf = ctl.GetStructuredFile()
    texs = {t.resourceId: t for t in ctl.GetTextures()}
    names = {r.resourceId: r.name for r in ctl.GetResources()}
    acts = []
    def walk(a):
        for x in a:
            acts.append(x); walk(x.children)
    walk(ctl.GetRootActions())
    for a in acts:
        if not (a.flags & (rd.ActionFlags.Drawcall | rd.ActionFlags.Dispatch | rd.ActionFlags.Clear)): continue
        rt = a.outputs[0] if a.outputs else rd.ResourceId.Null()
        if rt == rd.ResourceId.Null() or rt not in texs: continue
        t = texs[rt]
        if t.width < 960: continue
        ctl.SetFrameEvent(a.eventId, True)
        vals = []
        for (x, y) in pts:
            px, py = x * t.width // 1920, y * t.height // 1080
            v = ctl.PickPixel(rt, px, py, rd.Subresource(0, 0, 0), rd.CompType.Typeless).floatValue
            vals.append('%.3f %.3f %.3f' % (v[0], v[1], v[2]))
        ps = ctl.GetPipelineState()
        refl = ps.GetShaderReflection(rd.ShaderStage.Pixel) or ps.GetShaderReflection(rd.ShaderStage.Compute)
        import hashlib
        h = hashlib.sha1(bytes(refl.rawBytes)).hexdigest()[:16] if refl else '-'
        out.write('%d %s %s %dx%d | %s\n' % (a.eventId, h, names.get(rt, str(rt))[:40], t.width, t.height, ' | '.join(vals)))
    ctl.Shutdown(); cap.Shutdown()
except Exception:
    out.write(traceback.format_exc())
out.close()
os._exit(0)
