# callers.py <dll> <hexaddr>: functions that call the given address (direct E8 calls), with .pdata bounds
import pefile, sys, struct, bisect
pe=pefile.PE(sys.argv[1], fast_load=True); pe.parse_data_directories(directories=[3])
base=pe.OPTIONAL_HEADER.ImageBase; target=int(sys.argv[2],16)-base
text=[s for s in pe.sections if s.Name.startswith(b'.text')][0]; tb=text.get_data(); trva=text.VirtualAddress
funcs=sorted((e.struct.BeginAddress,e.struct.EndAddress) for e in pe.DIRECTORY_ENTRY_EXCEPTION); starts=[f[0] for f in funcs]
seen=set(); i=tb.find(b'\xe8')
while i>=0 and i+5<=len(tb):
    if trva+i+5+struct.unpack_from('<i',tb,i+1)[0]==target:
        k=bisect.bisect_right(starts,trva+i)-1; f=funcs[k][0]
        if f not in seen: seen.add(f); print(f'call at {hex(base+trva+i)} in {hex(base+f)}')
    i=tb.find(b'\xe8',i+1)
