# rd_state.py (qrenderdoc --python): env RD_IN, RD_OUT, RD_EIDS "e1,e2": each event's depth-stencil and blend state (D3D11).
import os, traceback
import renderdoc as rd
out = open(os.environ['RD_OUT'], 'w')
try:
    cap = rd.OpenCaptureFile(); cap.OpenFile(os.environ['RD_IN'], '', None)
    st, ctl = cap.OpenCapture(rd.ReplayOptions(), None)
    for e in os.environ['RD_EIDS'].split(','):
        ctl.SetFrameEvent(int(e), True)
        d = ctl.GetD3D11PipelineState()
        ds = d.outputMerger.depthStencilState
        out.write('%s depthEnable=%s write=%s func=%s stencil=%s\n' % (e, ds.depthEnable, ds.depthWrites, ds.depthFunction, ds.stencilEnable))
        for i, b in enumerate(d.outputMerger.blendState.blends[:3]):
            out.write('  rt%d enable=%s color=%s %s %s alpha=%s %s %s mask=%s\n' % (i, b.enabled, b.colorBlend.source, b.colorBlend.destination, b.colorBlend.operation, b.alphaBlend.source, b.alphaBlend.destination, b.alphaBlend.operation, b.writeMask))
        rs = d.rasterizer.state
        out.write('  depthBias=%s slope=%s cull=%s\n' % (rs.depthBias, rs.slopeScaledDepthBias, rs.cullMode))
    ctl.Shutdown(); cap.Shutdown()
except Exception:
    out.write(traceback.format_exc())
out.close()
os._exit(0)
