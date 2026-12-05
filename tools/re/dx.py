import zstandard as z, sys, struct, hashlib, ctypes, os, json
S=sys.argv[1]; vcs=sys.argv[2]; out=sys.argv[3]
os.makedirs(out,exist_ok=True)
dc=z.ZstdDecompressor(dict_data=z.ZstdCompressionDict(open(S+'/dict.bin','rb').read(),dict_type=z.DICT_TYPE_FULLDICT))
d=open(vcs,'rb').read()
blobs={}; j=0
while True:
  j=d.find(b'\x28\xb5\x2f\xfd',j)
  if j<0: break
  try: o=dc.decompressobj().decompress(d[j:j+20_000_000])
  except Exception: j+=4; continue
  k=0
  while True:
    k=o.find(b'DXBC',k)
    if k<0: break
    size=struct.unpack_from('<I',o,k+24)[0]
    b=o[k:k+size]
    if len(b)==size: blobs.setdefault(hashlib.sha1(b).hexdigest()[:12],b)
    k+=4
  j+=4
D=ctypes.WinDLL('d3dcompiler_47.dll')
class Blob(ctypes.Structure): pass
D.D3DDisassemble.argtypes=[ctypes.c_void_p,ctypes.c_size_t,ctypes.c_uint,ctypes.c_char_p,ctypes.POINTER(ctypes.c_void_p)]
def dis(b):
  p=ctypes.c_void_p()
  if D.D3DDisassemble(b,len(b),0,None,ctypes.byref(p)): return None
  vt=ctypes.cast(ctypes.cast(p,ctypes.POINTER(ctypes.c_void_p))[0],ctypes.POINTER(ctypes.c_void_p))
  ptr=ctypes.CFUNCTYPE(ctypes.c_void_p,ctypes.c_void_p)(vt[3])(p); n=ctypes.CFUNCTYPE(ctypes.c_size_t,ctypes.c_void_p)(vt[4])(p)
  s=ctypes.string_at(ptr,n).decode('latin1'); ctypes.CFUNCTYPE(ctypes.c_ulong,ctypes.c_void_p)(vt[2])(p); return s
stats=[]
for h,b in blobs.items():
  s=dis(b)
  if not s: continue
  open(f'{out}/{h}.asm','w').write(s)
  stats.append((len(b),h,s.count('\n')))
stats.sort(reverse=True)
print('unique',len(blobs),'disassembled',len(stats)); print(stats[:5])
