# rd_vs.py (qrenderdoc --python): env RD_IN, RD_OUT, RD_EID: the vertex shader's disassembly at that event
# and its constant buffers (floats).
import os, traceback
import renderdoc as rd
out = open(os.environ['RD_OUT'], 'w')
try:
    cap = rd.OpenCaptureFile(); cap.OpenFile(os.environ['RD_IN'], '', None)
    st, ctl = cap.OpenCapture(rd.ReplayOptions(), None)
    ctl.SetFrameEvent(int(os.environ['RD_EID']), True)
    ps = ctl.GetPipelineState()
    refl = ps.GetShaderReflection(rd.ShaderStage.Vertex)
    pipe = ps.GetGraphicsPipelineObject()
    tgt = ctl.GetDisassemblyTargets(True)[0]
    out.write(ctl.DisassembleShader(pipe, refl, tgt))
    for i in range(len(refl.constantBlocks)):
        b = ps.GetConstantBlock(rd.ShaderStage.Vertex, i, 0).descriptor
        data = ctl.GetBufferData(b.resource, b.byteOffset, min(b.byteSize, 4096))
        import struct
        f = struct.unpack('%df' % (len(data) // 4), data)
        out.write('\ncb%d %s\n' % (i, ' '.join('%.6g' % x for x in f)))
    ctl.Shutdown(); cap.Shutdown()
except Exception:
    out.write(traceback.format_exc())
out.close()
os._exit(0)
