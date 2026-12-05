# annot.py map.json (D_* combos pick the dynamic variant) file.vcs dict.bin out.asm COMBO=value ... -> disassembly of one static combo with named material constants
import json, sys, re, struct, zstandard as z, ctypes
m=json.load(open(sys.argv[1])); vcs=open(sys.argv[2],'rb').read()
dc=z.ZstdDecompressor(dict_data=z.ZstdCompressionDict(open(sys.argv[3],'rb').read(),dict_type=z.DICT_TYPE_FULLDICT))
want=dict(a.split('=') for a in sys.argv[5:])
cid=sum(int(want.get(n,0))*mul for n,lo,hi,mul in m['combos'])
did=sum(int(want.get(n,0))*mul for n,lo,hi,mul in m.get('dyn',[]))
if cid not in m['ids']: print('combo',cid,'not compiled'); sys.exit(1)
d=m['data'][m['ids'].index(cid)]; bc=m['bc'][d['bcidx']]
res_size=struct.unpack_from('<I',vcs,0)[0]  # the leading resource (metadata) size
base=vcs.find(b'\x28\xb5\x2f\xfd',res_size)
frame=dc.decompressobj().decompress(vcs[base+bc['offs']:base+bc['offs']+bc['size']])
names={}; tex={}
for v in d['allvars']:
    i,reg=v>>16, v&0xffff
    if i>=len(m['var']): continue
    var=m['var'][i]
    if var['rt']==3:
        for e in range(max(var['n'],1)): names[reg+e]=var['name']+('' if var['n']<=1 else '.'+'xyzw'[e])
    elif var['rt']==4: tex[reg]=var['name']
print('combo',cid,'cb bytes',d['cb'],'dyn',d['dynids'],'bci',d['bci'])
print('textures',tex); print('constants',{k:names[k] for k in sorted(names)})
D=ctypes.WinDLL('d3dcompiler_47.dll')
D.D3DDisassemble.argtypes=[ctypes.c_void_p,ctypes.c_size_t,ctypes.c_uint,ctypes.c_char_p,ctypes.POINTER(ctypes.c_void_p)]
def dis(b):
  p=ctypes.c_void_p(); D.D3DDisassemble(b,len(b),0,None,ctypes.byref(p))
  vt=ctypes.cast(ctypes.cast(p,ctypes.POINTER(ctypes.c_void_p))[0],ctypes.POINTER(ctypes.c_void_p))
  ptr=ctypes.CFUNCTYPE(ctypes.c_void_p,ctypes.c_void_p)(vt[3])(p); n=ctypes.CFUNCTYPE(ctypes.c_size_t,ctypes.c_void_p)(vt[4])(p)
  return ctypes.string_at(ptr,n).decode('latin1')
k=frame.find(b'DXBC'); outs=[]
while k>=0:
    size=struct.unpack_from('<I',frame,k+24)[0]; outs.append(frame[k:k+size]); k=frame.find(b'DXBC',k+size)
print('bytecodes in frame',len(outs))
mcb=sys.argv[6] if False else None
pick=0
if did in d['dynids']:
    pick=d['bci'][d['dynids'].index(did)]
    print('dynamic',did,'-> bytecode',pick)
elif not d['dynids'] and did < len(d['bci']):
    pick=d['bci'][did]; print('dynamic',did,'-> bytecode',pick,'(every dynamic combo compiled)')
else: print('dynamic',did,'not compiled; using 0. compiled:',d['dynids'][:40])
asm=dis(outs[pick])
cbs=re.findall(r'dcl_constantbuffer CB(\d+)\[(\d+)\]',asm); print('cbuffers',cbs)
regs=d['cb']//16
mat=[c for c,n in cbs if int(n)<=regs+1 and int(n)>=regs-2]
print('material cb guess',mat)
if mat:
    c=mat[0]  # the 'BlendToFull' maxes against masks show CB0 is the material buffer
    def rep(mo):
        r=int(mo.group(1)); comps=mo.group(2)
        nm=[names.get(r*4+'xyzw'.index(ch),'?') for ch in comps]
        return f'cb{c}[{r}].{comps}' + '{' + ','.join(nm) + '}'
    asm=re.sub(r'cb'+c+r'\[(\d+)\]\.([xyzw]+)',rep,asm)
for t,nm in tex.items(): asm=re.sub(r'\bt%d\b'%t, f't{t}{{{nm}}}', asm)
open(sys.argv[4],'w').write(asm); print('lines',asm.count('\n'))
