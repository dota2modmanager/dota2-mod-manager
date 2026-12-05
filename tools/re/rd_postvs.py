# rd_postvs.py (qrenderdoc --python): env RD_IN, RD_OUT, RD_EID, optional RD_N (vertices, default 12): the vertex
# shader's outputs at that draw, vertex by vertex (every output's floats), as RenderDoc's mesh view has them.
import os, traceback, struct
import renderdoc as rd
out = open(os.environ['RD_OUT'], 'w')
try:
    cap = rd.OpenCaptureFile(); cap.OpenFile(os.environ['RD_IN'], '', None)
    st, ctl = cap.OpenCapture(rd.ReplayOptions(), None)
    ctl.SetFrameEvent(int(os.environ['RD_EID']), True)
    refl = ctl.GetPipelineState().GetShaderReflection(rd.ShaderStage.Vertex)
    mo = ctl.GetPostVSData(0, 0, rd.MeshDataStage.VSOut)
    data = bytes(ctl.GetBufferData(mo.vertexResourceId, mo.vertexByteOffset, 0))
    sigs = refl.outputSignature
    out.write('stride %d count %d\n' % (mo.vertexByteStride, mo.numIndices))
    out.write(' | '.join('%s%d(%s)' % (s.semanticName, s.semanticIndex, s.varName) for s in sigs) + '\n')
    n = min(int(os.environ.get('RD_N', 12)), len(data) // mo.vertexByteStride)
    for v in range(n):
        base = v * mo.vertexByteStride
        floats = struct.unpack('%df' % (mo.vertexByteStride // 4), data[base: base + mo.vertexByteStride])
        out.write('%d: %s\n' % (v, ' '.join('%.4g' % f for f in floats)))
    ctl.Shutdown(); cap.Shutdown()
except Exception:
    out.write(traceback.format_exc())
out.close()
os._exit(0)
