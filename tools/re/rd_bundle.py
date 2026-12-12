# RD_IN capture, RD_OUT folder, RD_EIDS "a,b,c": everything needed to repeat those draws, as bundle.json + blobs.
import os, struct, json, hashlib, traceback
import renderdoc as rd
out=os.environ['RD_OUT']; os.makedirs(out,exist_ok=True); log=open(out+'/log.txt','w')
def blob(b,ext='bin'):
    b=bytes(b); n=hashlib.sha1(b).hexdigest()[:16]+'.'+ext; p=os.path.join(out,n)
    if not os.path.exists(p): open(p,'wb').write(b)
    return n
S=lambda x:str(x).split('.')[-1]
try:
    cap=rd.OpenCaptureFile(); cap.OpenFile(os.environ['RD_IN'],'',None); st,ctl=cap.OpenCapture(rd.ReplayOptions(),None)
    tex={t.resourceId:t for t in ctl.GetTextures()}; names={r.resourceId:r.name for r in ctl.GetResources()}
    done={}
    def texture(rid,key=''):
        k=str(rid)+key
        if k not in done:
            t=tex[rid]; subs=[]
            if t.msSamp>1: done[k]={'name':names.get(rid),'fmt':t.format.Name(),'w':t.width,'h':t.height,'samples':t.msSamp}; return done[k]
            for s in range(t.arraysize):
                for m in range(t.mips): subs.append({'mip':m,'layer':s,'data':blob(ctl.GetTextureData(rid,rd.Subresource(m,s,0)))})
            done[k]={'name':names.get(rid),'fmt':t.format.Name(),'srgb':t.format.SRGBCorrected(),'w':t.width,'h':t.height,'d':t.depth,'layers':t.arraysize,'mips':t.mips,'cube':t.cubemap,'samples':t.msSamp,'subs':subs}
        return done[k]
    draws=[]; acts={}
    def walk(l):
        for a in l: acts[a.eventId]=a; walk(a.children)
    walk(ctl.GetRootActions())
    for e in map(int,os.environ['RD_EIDS'].split(',')):
        ctl.SetFrameEvent(e-1,False); p0=ctl.GetPipelineState(); before=[texture(o.resource,'@%d'%(e-1)) for o in p0.GetOutputTargets() if o.resource!=rd.ResourceId.Null()]
        ctl.SetFrameEvent(e,False); a=acts[e]; ps=ctl.GetPipelineState(); vk=ctl.GetVulkanPipelineState()
        d={'eid':e,'indices':a.numIndices,'instances':a.numInstances,'firstIndex':a.indexOffset,'baseVertex':a.baseVertex,'firstInstance':a.instanceOffset,'topology':S(ps.GetPrimitiveTopology()),'stages':{}}
        ib=ps.GetIBuffer(); d['ib']={'stride':ib.byteStride,'offset':ib.byteOffset,'data':blob(ctl.GetBufferData(ib.resourceId,ib.byteOffset+a.indexOffset*ib.byteStride,a.numIndices*ib.byteStride))} if ib.byteStride else None
        d['attrs']=[{'loc':i.genericEnabled or 0,'name':i.name,'vb':i.vertexBuffer,'off':i.byteOffset,'inst':i.perInstance,'fmt':i.format.Name(),'used':i.used} for i in ps.GetVertexInputs()]
        d['vkattrs']=[{'loc':x.location,'bind':x.binding,'fmt':x.format.Name(),'off':x.byteOffset} for x in vk.vertexInput.attributes]
        nv=(max(struct.unpack('<%dH'%a.numIndices,bytes(ctl.GetBufferData(ib.resourceId,ib.byteOffset+a.indexOffset*2,a.numIndices*2))))+1) if ib.byteStride==2 else a.numIndices
        inst={i.vertexBuffer for i in ps.GetVertexInputs() if i.perInstance}
        need=lambda i,v:(a.numInstances if i in inst else nv)*max(v.byteStride,16)+64
        d['vb']=[{'stride':v.byteStride,'offset':v.byteOffset,'size':v.byteSize,'data':blob(ctl.GetBufferData(v.resourceId,v.byteOffset,need(i,v))) if v.resourceId!=rd.ResourceId.Null() else None} for i,v in enumerate(ps.GetVBuffers())]
        for stn,stage in (('vs',rd.ShaderStage.Vertex),('ps',rd.ShaderStage.Pixel)):
            r=ps.GetShaderReflection(stage)
            if r is None: continue
            s={'spv':blob(r.rawBytes,'spv'),'entry':ps.GetShaderEntryPoint(stage),'ubo':[],'ro':[],'samp':[]}
            def use(lst,refl,kind):
                for u in lst:
                    if u.access.index>=len(refl): continue
                    x=refl[u.access.index]; ds=u.descriptor; o={'set':x.fixedBindSetOrSpace,'bind':x.fixedBindNumber,'type':S(u.access.type)}
                    if kind=='samp':
                        q=u.sampler; o.update(addr=[S(q.addressU),S(q.addressV),S(q.addressW)],min=S(q.filter.minify),mag=S(q.filter.magnify),mip=S(q.filter.mip),func=S(q.filter.filter),cmp=S(q.compareFunction),aniso=q.maxAnisotropy,lod=[q.minLOD,q.maxLOD,q.mipBias],border=list(q.borderColorValue.floatValue))
                    elif ds.resource in tex: o['tex']=texture(ds.resource); o['view']={'fmt':ds.format.Name(),'mip':ds.firstMip,'mips':ds.numMips,'layer':ds.firstSlice,'layers':ds.numSlices,'kind':S(ds.textureType),'swz':[S(ds.swizzle.red),S(ds.swizzle.green),S(ds.swizzle.blue),S(ds.swizzle.alpha)]}
                    else: o['off']=ds.byteOffset; o['size']=ds.byteSize; o['data']=blob(ctl.GetBufferData(ds.resource,ds.byteOffset,min(ds.byteSize,1<<26)))
                    s[kind].append(o)
            use(ps.GetConstantBlocks(stage),r.constantBlocks,'ubo'); use(ps.GetReadOnlyResources(stage),r.readOnlyResources,'ro'); use(ps.GetReadWriteResources(stage),r.readWriteResources,'ro'); use(ps.GetSamplers(stage),r.samplers,'samp')
            d['stages'][stn]=s
        v=ps.GetViewport(0); c=ps.GetScissor(0); d['viewport']=[v.x,v.y,v.width,v.height,v.minDepth,v.maxDepth]; d['scissor']=[c.x,c.y,c.width,c.height]
        R=vk.rasterizer; D=vk.depthStencil
        d['raster']={'cull':S(R.cullMode),'ccw':R.frontCCW,'bias':[R.depthBias,R.depthBiasClamp,R.slopeScaledDepthBias],'clampDepth':R.depthClampEnable}
        d['depth']={'test':D.depthTestEnable,'write':D.depthWriteEnable,'func':S(D.depthFunction),'stencil':D.stencilTestEnable}
        b=vk.colorBlend.blends[0]; d['blend']={'on':b.enabled,'c':[S(b.colorBlend.source),S(b.colorBlend.destination),S(b.colorBlend.operation)],'a':[S(b.alphaBlend.source),S(b.alphaBlend.destination),S(b.alphaBlend.operation)],'mask':b.writeMask}
        d['samples']=vk.multisample.rasterSamples
        d['targets']=[texture(o.resource,'@%d'%e) for o in ps.GetOutputTargets() if o.resource!=rd.ResourceId.Null()]
        d['before']=before
        z=ps.GetDepthTarget().resource; d['depthTarget']=texture(z,'@%d'%e) if z!=rd.ResourceId.Null() else None
        draws.append(d); log.write('%d ok\n'%e); log.flush()
    json.dump(draws,open(out+'/bundle.json','w'),indent=1)
except Exception: log.write(traceback.format_exc())
log.close(); os._exit(0)
