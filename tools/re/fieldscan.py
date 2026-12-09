# fieldscan.py <dll> <from> <to> <off,off,...>: functions in [from,to) whose code reads all given struct offsets
import pefile, sys, bisect, capstone, re
pe=pefile.PE(sys.argv[1], fast_load=True); pe.parse_data_directories(directories=[3])
base=pe.OPTIONAL_HEADER.ImageBase; lo,hi=int(sys.argv[2],16)-base,int(sys.argv[3],16)-base
offs=[int(x,16) for x in sys.argv[4].split(',')]
md=capstone.Cs(capstone.CS_ARCH_X86,capstone.CS_MODE_64); d=pe.__data__
for b,e in sorted((x.struct.BeginAddress,x.struct.EndAddress) for x in pe.DIRECTORY_ENTRY_EXCEPTION):
    if b<lo or b>=hi: continue
    o=pe.get_offset_from_rva(b); txt=' '.join(f'{i.mnemonic} {i.op_str}' for i in md.disasm(d[o:o+(e-b)], base+b))
    if all(re.search(r'\+ %s\]'%hex(x), txt) for x in offs): print(hex(base+b), e-b, 'bytes')
