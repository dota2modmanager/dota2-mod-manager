# consts.py <dll> <addr...> : float constants read RIP-relative by each function (up to its ret-padding end)
import sys, struct, capstone
b = open(sys.argv[1], 'rb').read()
pe = struct.unpack_from('<I', b, 0x3c)[0]; nsec = struct.unpack_from('<H', b, pe + 6)[0]; opt = pe + 24
base = struct.unpack_from('<Q', b, opt + 24)[0]; s0 = opt + struct.unpack_from('<H', b, pe + 20)[0]
secs = [struct.unpack_from('<8sIIII', b, s0 + 40 * i) for i in range(nsec)]
def off(a):
    for nm, vs, va, rs, ro in secs:
        if va <= a - base < va + vs: return ro + a - base - va
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_64); md.detail = True
for f in sys.argv[2:]:
    a = int(f, 16); o = off(a); seen = {}
    for ins in md.disasm(b[o:o + 12000], a):
        if ins.mnemonic == 'int3': break
        if ('ss' in ins.mnemonic or 'ps' in ins.mnemonic) and 'rip' in ins.op_str:
            for op in ins.operands:
                if op.type == capstone.x86.X86_OP_MEM and op.mem.base == capstone.x86.X86_REG_RIP:
                    t = ins.address + ins.size + op.mem.disp; v = struct.unpack_from('<f', b, off(t))[0]
                    seen.setdefault(round(v, 6), []).append(hex(ins.address))
    print(f, {k: v[:3] for k, v in seen.items()})
