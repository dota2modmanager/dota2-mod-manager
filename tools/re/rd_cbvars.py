# rd_cbvars.py (qrenderdoc --python): env RD_IN, RD_OUT, RD_EID, optional RD_STAGE (vs|ps, default vs): every constant
# buffer variable of that stage's shader at that event, by name, with its value (RenderDoc's own decoding).
import os, traceback
import renderdoc as rd
out = open(os.environ['RD_OUT'], 'w')
def show(v, pre=''):
    if v.members:
        for m in v.members: show(m, pre + v.name + '.')
        return
    vals = [v.value.f32v[i] for i in range(v.rows * v.columns)]
    out.write('%s%s = %s\n' % (pre, v.name, ' '.join('%.6g' % x for x in vals)))
try:
    cap = rd.OpenCaptureFile(); cap.OpenFile(os.environ['RD_IN'], '', None)
    st, ctl = cap.OpenCapture(rd.ReplayOptions(), None)
    ctl.SetFrameEvent(int(os.environ['RD_EID']), True)
    stage = rd.ShaderStage.Pixel if os.environ.get('RD_STAGE') == 'ps' else rd.ShaderStage.Vertex
    ps = ctl.GetPipelineState()
    refl = ps.GetShaderReflection(stage)
    pipe = ps.GetGraphicsPipelineObject()
    entry = ps.GetShaderEntryPoint(stage)
    sid = ps.GetShader(stage)
    for i, cb in enumerate(refl.constantBlocks):
        b = ps.GetConstantBlock(stage, i, 0).descriptor
        out.write('== cb%d %s\n' % (i, cb.name))
        for v in ctl.GetCBufferVariableContents(pipe, sid, stage, entry, i, b.resource, b.byteOffset, b.byteSize):
            show(v)
    ctl.Shutdown(); cap.Shutdown()
except Exception:
    out.write(traceback.format_exc())
out.close()
os._exit(0)
