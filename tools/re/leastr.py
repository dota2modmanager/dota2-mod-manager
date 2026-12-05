"""leastr.py <dll> <func_hex> [n] : disassemble a function, show each RIP-relative lea's C string and nearby immediates."""
import sys, pefile, capstone
pe = pefile.PE(sys.argv[1], fast_load=True); base = pe.OPTIONAL_HEADER.ImageBase
pe.parse_data_directories(directories=[3])
f = int(sys.argv[2], 16); end = f + 0x4000
for e in pe.DIRECTORY_ENTRY_EXCEPTION:
    if e.struct.BeginAddress + base == f: end = e.struct.EndAddress + base
data = pe.get_data(f - base, end - f)
def cstr(va):
    try: b = pe.get_data(va - base, 80)
    except Exception: return None
    s = b.split(b'\0')[0]
    return s.decode('latin1') if len(s) >= 2 and all(32 <= c < 127 for c in s) else None
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_64); md.detail = True
for i in md.disasm(data, f):
    note = ''
    if i.mnemonic in ('lea', 'mov', 'movss', 'movsd', 'movups', 'movaps') and 'rip' in i.op_str:
        for op in i.operands:
            if op.type == capstone.x86.X86_OP_MEM and op.mem.base == capstone.x86.X86_REG_RIP:
                va = i.address + i.size + op.mem.disp; s = cstr(va); note = f'  ; {va:#x} {s!r}' if s else f'  ; {va:#x}'
    print(f'{i.address:x}  {i.mnemonic} {i.op_str}{note}')
