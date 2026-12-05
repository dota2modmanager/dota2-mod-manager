# dis.py <dll> <addr> [count] : disassemble at a virtual address
import sys, struct, capstone
b = open(sys.argv[1], 'rb').read(); a = int(sys.argv[2], 16); n = int(sys.argv[3]) if len(sys.argv) > 3 else 80
pe = struct.unpack_from('<I', b, 0x3c)[0]; nsec = struct.unpack_from('<H', b, pe + 6)[0]; opt = pe + 24
base = struct.unpack_from('<Q', b, opt + 24)[0]; sec0 = opt + struct.unpack_from('<H', b, pe + 20)[0]
for i in range(nsec):
    nm, vs, va, rs, ro = struct.unpack_from('<8sIIII', b, sec0 + 40 * i)
    if va <= a - base < va + vs: off = ro + a - base - va
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_64)
for k, ins in enumerate(md.disasm(b[off:off + n * 15], a)):
    if k >= n: break
    print(hex(ins.address), ins.mnemonic, ins.op_str)
    if ins.mnemonic == 'ret' and k > 3 and len(sys.argv) < 5: break
