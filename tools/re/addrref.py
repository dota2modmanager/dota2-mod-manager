"""addrref.py <dll> <hexaddr> : functions whose code takes the address with a RIP-relative operand, with a window of code around it."""
import sys, pefile, capstone
pe = pefile.PE(sys.argv[1], fast_load=True); pe.parse_data_directories(directories=[3]); base = pe.OPTIONAL_HEADER.ImageBase
want = int(sys.argv[2], 16); md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_64); md.detail = True
for e in pe.DIRECTORY_ENTRY_EXCEPTION:
    b, n = e.struct.BeginAddress, e.struct.EndAddress - e.struct.BeginAddress
    code = pe.get_data(b, n)
    if b'' == code: continue
    ins = list(md.disasm(code, b + base))
    for k, i in enumerate(ins):
        for op in i.operands:
            if op.type == capstone.x86.X86_OP_MEM and op.mem.base == capstone.x86.X86_REG_RIP and i.address + i.size + op.mem.disp == want:
                print(f'== {b+base:#x} (+{i.address-b-base:#x})')
                for j in ins[max(0,k-3):k+25]: print(f'  {j.address:x} {j.mnemonic} {j.op_str}')
