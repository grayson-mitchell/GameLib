#!/usr/bin/env python3
"""Patch a COPY of EOSOverlayRenderer-Win64-Shipping.exe (overlay 1.3.8, CL-59787405) in place:
same-or-shorter switch strings, NUL padded, so no code moves. Usage: patch.py <exe> <set>
sets: base = disable-gpu + disable-gpu-compositing + no forced ANGLE; single = base + single-process"""
import sys, hashlib
EXPECT_SHA = None  # filled from the unpatched run, printed below
P = {
  'gpu':       (0x9fbc0, b'disable-gpu-shader-disk-cache', b'disable-gpu'),
  'compose':   (0x9fbf8, b'disable-kill-after-bad-ipc',    b'disable-gpu-compositing'),
  'angle':     (0x9fbe8, b'use-angle',                     b'xse-angle'),
  'single':    (0x9fc90, b'disable-popup-blocking',        b'single-process'),
}
SETS = {'base': ['gpu','compose','angle'], 'single': ['gpu','compose','angle','single']}
exe, which = sys.argv[1], sys.argv[2]
b = bytearray(open(exe,'rb').read())
print('sha256 before', hashlib.sha256(b).hexdigest())
for k in SETS[which]:
    off, old, new = P[k]
    cur = bytes(b[off:off+len(old)])
    if cur == new + b'\0'*(len(old)-len(new)): print('already', k); continue
    assert cur == old, f'{k}: unexpected bytes at {off:#x}: {cur!r}'
    assert b[off+len(old)] == 0, f'{k}: not NUL-terminated'
    b[off:off+len(old)] = new + b'\0'*(len(old)-len(new))
    print(f'patched {k}: {old.decode()} -> {new.decode()}')
open(exe,'wb').write(b)
print('sha256 after ', hashlib.sha256(b).hexdigest())
