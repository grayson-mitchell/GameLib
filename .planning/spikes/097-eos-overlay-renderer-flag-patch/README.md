---
spike: 097
idea: eos-overlay-macos
name: eos-overlay-renderer-flag-patch
type: standard
validates: "Given Trash Goblin on D3DMetal, where the EOS hook attaches but the CEF renderer crashes (096), when the renderer is patched to software drawing (--disable-gpu, --disable-gpu-compositing, no forced ANGLE) as Obelisk PR #54 did, then the renderer stays up and Shift+F3 draws the overlay"
verdict: INVALIDATED
related: [096, 095]
tags: [epic, eos-overlay, crossover, d3dmetal, cef, binary-patch, renderer-crash, fonts, macos]
---

# Spike 097: patching the EOS overlay renderer to software drawing

## What This Validates

096 found the renderer (`EOSOverlayRenderer-Win64-Shipping.exe`, CEF 128.4.13 / Chromium
128.0.6613.138) dies on `FATAL check.cc(376) NOTREACHED` 11-13 s after start, on every CrossOver
backend. Obelisk PR #54 (see 096 Research) reports getting past a renderer crash on macOS Wine by
patching the renderer to `--disable-gpu --disable-gpu-compositing --single-process` without
`use-angle=d3d11`, plus a font fix. This spike tries those fixes on CrossOver's D3DMetal, where
the hook already attaches (`GraphicsReady=1`).

## How to Run

```sh
T="$HOME/Library/Application Support/GameLib/tools"
cp -cR "$T/eos_overlay" "$T/eos_overlay_097"                       # APFS clone, real install untouched
./patch.py "$T/eos_overlay_097/EOSOverlayRenderer-Win64-Shipping.exe" base     # or: single
legendary -y eos-overlay enable --prefix <bottle> --path "$T/eos_overlay_097"  # game closed!
./run.sh <label>
```

`patch.py` rewrites the renderer's switch table in place (same-or-shorter strings, NUL padded,
asserting the original bytes, overlay 1.3.8 CL-59787405 only):

| Offset | Original | Patched |
|---|---|---|
| 0x9fbc0 | `disable-gpu-shader-disk-cache` | `disable-gpu` |
| 0x9fbf8 | `disable-kill-after-bad-ipc` | `disable-gpu-compositing` |
| 0x9fbe8 | `use-angle` (value `d3d11`) | `xse-angle` (ignored) |
| 0x9fc90 | `disable-popup-blocking` | `single-process` (set `single` only) |

## Investigation Trail

1. **Where the switches come from.** The renderer's table (`disable-quic`,
   `disable-gpu-shader-disk-cache`, `use-angle`=`d3d11`, `disable-kill-after-bad-ipc`,
   `disable-features`=`SpareRendererForSitePerProcess`, `disable-pinch`, `disable-popup-blocking`)
   is Epic's. `--in-process-gpu --use-gl=angle`, seen on every crashing command line, are not in
   Epic's binaries. They come from libcef's own switch table, so Chromium adds them itself.
   EOSOVH builds only the `--eos-*` arguments.
2. **run1-base** (gpu + compositing + no ANGLE): the patched exe launches, so EOSOVH does not
   check the renderer's signature. It crashed the same way at 13.3 s, and **the libcef call stack
   is byte-identical to 096 run 1** (`logs/stack-*.txt`, 32 frames).
3. **run2-single** (+ `single-process`): still 4 renderer processes, same crash at 12.4 s. CEF
   ignores `single-process` in release builds, so this cannot show whether the table patch reaches
   Chromium at all. Neither crashing command line ever shows Epic's table switches, even
   unpatched, so argv cannot settle that either.
4. **run3-single-fonts** (+ Obelisk's font fix: `FontSubstitutes` `sans`, `sans-serif`,
   `Segoe UI`, `Tahoma` → Arial in the bottle): same crash at 12.3 s. CrossOver's own font dir
   carries only Bitstream Vera plus bitmap fonts. Mac system fonts reach Wine through the Mac
   driver, so the font crash Obelisk hit is not this one.
5. Restored: font substitutes deleted (0 left), overlay disabled (0 `OverlayPath`), clone deleted.

## Results

**INVALIDATED.** None of Obelisk's renderer fixes changes the crash on CrossOver/D3DMetal. The
stack stays identical with GPU drawing disabled, so the `NOTREACHED` is very likely not in the
GPU/ANGLE path that the flags control. Obelisk's renderer crash (font recursion) was a different
bug, and their remaining fix lived in their own D3D11 layer, which CrossOver's closed D3DMetal
does not offer.

What's still unknown: where the `NOTREACHED` is. The consistent 11-13 s delay suggests a timeout
or watchdog rather than a startup failure. Answering it needs symbols. libcef is a stock CEF build
(`D:\dev\cef\…\Release_GN_x64\libcef.dll.pdb`, GUID `531AEB03376E40294C4C44205044422E`, age 1,
lld), so the matching CEF 128.4.13 `release_symbols` archive should resolve the 32 frames. That
needs a several-hundred-MB symbol download plus an LLVM PDB symbolizer, neither installed here.

Signal for the build: unchanged from 096. Do not ship the macOS per-game switch. Do not ship a
patched Epic binary: it does not help, and it would mean modifying Epic's code on users' machines.
