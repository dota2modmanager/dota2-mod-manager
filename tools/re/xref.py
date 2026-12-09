# fast probe: string -> code refs (RIP-relative) -> containing function (.pdata) -> disassembly
import pefile, sys, struct, bisect, capstone, time
t=time.time()
path, needle = sys.argv[1], sys.argv[2].encode()
pe=pefile.PE(path, fast_load=True); pe.parse_data_directories(directories=[3])
base=pe.OPTIONAL_HEADER.ImageBase; data=pe.__data__
secs={s.Name.rstrip(b'\0').decode():s for s in pe.sections}
def rva2off(r): return pe.get_offset_from_rva(r)
text=secs['.text']; tb=text.get_data(); trva=text.VirtualAddress
funcs=sorted((e.struct.BeginAddress,e.struct.EndAddress) for e in pe.DIRECTORY_ENTRY_EXCEPTION)
starts=[f[0] for f in funcs]
targets=[]
for n in ('.rdata','.data'):
  s=secs.get(n); 
  if not s: continue
  b=s.get_data(); i=0
  while True:
    i=b.find(needle,i)
    if i<0: break
    if b[i-1:i]==b'\0': targets.append(s.VirtualAddress+i)
    i+=1
print('strings at', [hex(base+t_) for t_ in targets])
tset=set(targets); hits=[]
# absolute 8-byte pointers to the string (ConCommand/ConVar tables) -> treat holder as new target
for n in ('.rdata','.data'):
  sec=secs.get(n)
  if not sec: continue
  b=sec.get_data()
  for t_ in list(targets):
    p=struct.pack('<Q',base+t_); i=0
    while True:
      i=b.find(p,i)
      if i<0: break
      print('pointer to string held at', hex(base+sec.VirtualAddress+i)); tset.add(sec.VirtualAddress+i); tset.update(sec.VirtualAddress+i-o for o in range(8,72,8)); i+=8
# scan for disp32 that resolves to a target: rip-relative where next-instr = pos+4 (+imm for some)
for i in range(len(tb)-4):
  disp=struct.unpack_from('<i',tb,i)[0]
  r=trva+i+4+disp
  if r in tset and tb[i-2] in (0x8d,0x8b) : hits.append(trva+i)
md=capstone.Cs(capstone.CS_ARCH_X86,capstone.CS_MODE_64)
seen=set()
for h in hits:
  k=bisect.bisect_right(starts,h)-1; fs,fe=funcs[k]
  if fs in seen: continue
  seen.add(fs)
  print(f'\n== ref at {hex(base+h)} in function {hex(base+fs)}..{hex(base+fe)} ({fe-fs} bytes)')
  code=data[rva2off(fs):rva2off(fs)+min(fe-fs,int(sys.argv[3]) if len(sys.argv)>3 else 200)]
  for ins in md.disasm(code, base+fs): print(f'  {ins.address:x}  {ins.mnemonic} {ins.op_str}')
print(f'\n{time.time()-t:.1f}s')
