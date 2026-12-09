# vtable.py <dll> <ClassName> : MSVC RTTI -> vtable entries of a class
import sys, struct
path, cls = sys.argv[1], sys.argv[2]
b = open(path, 'rb').read()
pe = struct.unpack_from('<I', b, 0x3c)[0]; nsec = struct.unpack_from('<H', b, pe + 6)[0]; opt = pe + 24
base = struct.unpack_from('<Q', b, opt + 24)[0]; sec0 = opt + struct.unpack_from('<H', b, pe + 20)[0]
secs = [struct.unpack_from('<8sIIII', b, sec0 + 40 * i) for i in range(nsec)]
def off2rva(o):
    for n, vs, va, rs, ro in secs:
        if ro <= o < ro + rs: return va + o - ro
def rva2off(r):
    for n, vs, va, rs, ro in secs:
        if va <= r < va + max(vs, rs): return ro + r - va
name = ('.?AV' + cls + '@@').encode()
i = b.find(name); assert i > 0, 'no RTTI name'
td = off2rva(i - 0x10); print('TypeDescriptor rva', hex(td))
# COL: sig=1, offset, cdOffset, pTypeDescriptor
for j in range(0, len(b) - 24, 4):
    if struct.unpack_from('<I', b, j)[0] == 1 and struct.unpack_from('<I', b, j + 12)[0] == td and struct.unpack_from('<I', b, j + 20)[0] == off2rva(j):
        col = base + off2rva(j); print('COL', hex(col), 'offset', struct.unpack_from('<I', b, j + 4)[0])
        k = b.find(struct.pack('<Q', col))
        while k >= 0:
            vt = off2rva(k + 8); print(' vtable', hex(base + vt))
            ents = [struct.unpack_from('<Q', b, k + 8 + 8 * n)[0] for n in range(int(sys.argv[3]) if len(sys.argv) > 3 else 24)]
            print('  ', ' '.join(hex(e) for e in ents))
            k = b.find(struct.pack('<Q', col), k + 1)
