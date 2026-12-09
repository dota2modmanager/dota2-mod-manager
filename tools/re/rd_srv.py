# rd_srv.py (qrenderdoc --python): env RD_IN, RD_OUT, RD_EID: the pixel shader's bound textures (slot, name, size, format)
import os, traceback
import renderdoc as rd
out = open(os.environ['RD_OUT'], 'w')
try:
    cap = rd.OpenCaptureFile(); cap.OpenFile(os.environ['RD_IN'], '', None)
    st, ctl = cap.OpenCapture(rd.ReplayOptions(), None)
    ctl.SetFrameEvent(int(os.environ['RD_EID']), True)
    ps = ctl.GetPipelineState()
    names = {r.resourceId: r.name for r in ctl.GetResources()}
    texs = {t.resourceId: t for t in ctl.GetTextures()}
    for stage in (rd.ShaderStage.Vertex, rd.ShaderStage.Pixel):
        for b in ps.GetReadOnlyResources(stage):
            d = b.descriptor
            t = texs.get(d.resource)
            out.write('%s t%d %s %s %s\n' % (stage, b.access.index, names.get(d.resource, d.resource), '%dx%d' % (t.width, t.height) if t else '', t.format.Name() if t else ''))
    ctl.Shutdown(); cap.Shutdown()
except Exception:
    out.write(traceback.format_exc())
out.close()
os._exit(0)
