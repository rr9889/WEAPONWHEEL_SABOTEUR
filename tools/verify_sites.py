"""Check every identity-gate window and byte patch declared in src/lib.rs against an exe file.

Usage: python verify_sites.py <exe> [<exe> ...]   (exit 1 on any mismatch)
"""
import re, struct, sys
import pefile

import os
src = open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "src", "lib.rs")).read()
num = lambda s: int(s.replace("_", ""), 16)
gate = [(num(a), h) for a, h in re.findall(r'\(0x([0-9A-Fa-f_]+),\s*"([0-9a-f]+)"\)', src.split("pub const GATE")[1].split("];")[0])]
patches = [(num(a), o, p) for a, o, p in re.findall(r'\(0x([0-9A-Fa-f_]+),\s*"([0-9a-f]+)",\s*"([0-9a-f]+)"', src)]
vt = num(re.search(r"UPDATE_VT: usize = 0x([0-9A-Fa-f_]+)", src).group(1))
fn = num(re.search(r"UPDATE_FN: usize = 0x([0-9A-Fa-f_]+)", src).group(1))
assert len(gate)==36, len(gate)
bad = 0
for exe in sys.argv[1:]:
    pe = pefile.PE(exe, fast_load=True)
    img = pe.get_memory_mapped_image(); base = pe.OPTIONAL_HEADER.ImageBase
    rd = lambda a, n: img[a - base:a - base + n]
    for a, h in gate:
        ok = rd(a, len(h) // 2).hex() == h; bad += not ok
        print("%s gate  %08x %s" % ("OK  " if ok else "FAIL", a, h))
    for a, o, p in patches:
        ok = rd(a, len(o) // 2).hex() == o; bad += not ok
        print("%s patch %08x %s -> %s" % ("OK  " if ok else "FAIL", a, o, p))
    v = struct.unpack("<I", rd(vt, 4))[0]; ok = v == fn; bad += not ok
    print("%s vtable %08x = %08x (want %08x)  [%s]" % ("OK  " if ok else "FAIL", vt, v, fn, exe))
print("MISMATCHES:", bad)
sys.exit(1 if bad else 0)


