# rd_match.py <draws.json> <vcs...>: which shader file (and which DXBC blob) each draw of a RenderDoc dump ran.
import zstandard as z, sys, struct, hashlib, json, os, collections
S=os.path.dirname(os.path.abspath(__file__))
dc=z.ZstdDecompressor(dict_data=z.ZstdCompressionDict(open(S+'/dict.bin','rb').read(),dict_type=z.DICT_TYPE_FULLDICT))
known={}
for vcs in sys.argv[2:]:
  d=open(vcs,'rb').read(); j=0
  while True:
    j=d.find(b'\x28\xb5\x2f\xfd',j)
    if j<0: break
    try: o=dc.decompressobj().decompress(d[j:j+20_000_000])
    except Exception: j+=4; continue
    k=0
    while True:
      k=o.find(b'DXBC',k)
      if k<0: break
      size=struct.unpack_from('<I',o,k+24)[0]; b=o[k:k+size]
      if len(b)==size: known.setdefault(hashlib.sha1(b).hexdigest()[:16], os.path.basename(vcs))
      k+=4
    j+=4
draws=json.load(open(sys.argv[1]))
hits=collections.Counter(); first={}
for x in draws:
  for st,s in x['stages'].items():
    n=known.get(s['hash'])
    if n: hits[(n,s['hash'])]+=1; first.setdefault((n,s['hash']),x['eid'])
for (n,h),c in sorted(hits.items(),key=lambda t:first[t[0]]): print(first[(n,h)],n,h,c)
print('known blobs',len(known))
