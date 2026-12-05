# rd_bound.py (qrenderdoc --python): env RD_IN, RD_OUT (folder), RD_EID: the pixel shader's bound textures
# at that event, mip 0, as t<slot>.png with alpha kept, and names.txt (slot, name, size, format).
import os, traceback
import renderdoc as rd
o = os.environ['RD_OUT']
out = open(os.path.join(o, 'names.txt'), 'w')
try:
    cap = rd.OpenCaptureFile(); cap.OpenFile(os.environ['RD_IN'], '', None)
    st, ctl = cap.OpenCapture(rd.ReplayOptions(), None)
    names = {r.resourceId: r.name for r in ctl.GetResources()}
    texs = {t.resourceId: t for t in ctl.GetTextures()}
    ctl.SetFrameEvent(int(os.environ['RD_EID']), True)
    ps = ctl.GetPipelineState()
    for d in ps.GetReadOnlyResources(rd.ShaderStage.Pixel):
        rid = d.descriptor.resource
        if rid not in texs: continue
        t = texs[rid]
        slot = d.access.index
        out.write('t%d %s %dx%d %s\n' % (slot, names.get(rid, str(rid)), t.width, t.height, t.format.Name()))
        s = rd.TextureSave(); s.resourceId = rid; s.destType = rd.FileType.PNG; s.alpha = rd.AlphaMapping.Preserve
        s.mip = 0
        ctl.SaveTexture(s, os.path.join(o, 't%d.png' % slot))
    ctl.Shutdown(); cap.Shutdown()
except Exception:
    out.write(traceback.format_exc())
out.close()
os._exit(0)
