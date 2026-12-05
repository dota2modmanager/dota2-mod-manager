# rd_depth.py (qrenderdoc --python): env RD_IN, RD_OUT, RD_EIDS "e1,e2": each event's depth test, write and function
import os, traceback
import renderdoc as rd
out = open(os.environ['RD_OUT'], 'w')
try:
    cap = rd.OpenCaptureFile(); cap.OpenFile(os.environ['RD_IN'], '', None)
    st, ctl = cap.OpenCapture(rd.ReplayOptions(), None)
    for e in os.environ['RD_EIDS'].split(','):
        ctl.SetFrameEvent(int(e), True)
        api = ctl.GetAPIProperties().pipelineType
        try:
            if api == rd.GraphicsAPI.Vulkan:
                d = ctl.GetVulkanPipelineState().depthStencil
                out.write('%s vk test=%s write=%s func=%s\n' % (e, d.depthTestEnable, d.depthWriteEnable, d.depthFunction))
            elif api == rd.GraphicsAPI.D3D11:
                d = ctl.GetD3D11PipelineState().outputMerger.depthStencilState
                out.write('%s d3d11 test=%s write=%s func=%s\n' % (e, d.depthEnable, d.depthWrites, d.depthFunction))
            else:
                d = ctl.GetD3D12PipelineState().outputMerger.depthStencilState
                out.write('%s d3d12 test=%s write=%s func=%s\n' % (e, d.depthEnable, d.depthWrites, d.depthFunction))
        except Exception:
            out.write(traceback.format_exc())
    ctl.Shutdown(); cap.Shutdown()
except Exception:
    out.write(traceback.format_exc())
out.close()
os._exit(0)
