---
phase: quick-261206-bns
plan: 01
subsystem: macos-bundle-icon
tags: [macos, icon, icns, tauri-bundle]
status: complete
requires: []
provides:
  - "src-tauri/icons/icon-macos-1024.png: checked-in 1024 RGBA master for the macOS icon (variant C)"
  - "src-tauri/icons/icon.icns: rebuilt 10-entry iconset from the master"
affects:
  - "macOS Dock / Cmd-Tab icon (bundled builds and tauri dev via tauri-codegen)"
tech-stack:
  added: []
  patterns:
    - "macOS icns rebuilt from a checked-in master with sips + iconutil only (no Pillow in repo)"
key-files:
  created:
    - src-tauri/icons/icon-macos-1024.png
  modified:
    - src-tauri/icons/icon.icns
decisions:
  - "macOS icon is variant C: 824px rounded-square (radius 185) deep-blue gradient body on a 1024 canvas, cat centred; only icon.icns changes, all other platforms untouched"
metrics:
  duration: "~5 min"
  completed: 2026-12-06
actuals:
  tokens: 6000
  tasks: 1
  commits: 1
commits: 1
plan_head_before: d471d9ea20f38a93ec8393a81efd811a01f2fe37
plan_head_after: a5285861ffab7b36d34bbe27cd061c31da88c7d5
---

# Quick 261206-bns Plan 01: Deep-blue rounded-square macOS app icon Summary

The macOS bundle icon is now the approved variant C (deep-blue gradient squircle with the cat centred and clipped to it), packed into a full 10-entry `icon.icns` from a checked-in 1024 master, so macOS 26 stops drawing its light grey plate around the icon.

## What was done

**Task 1 (tracer), commit `a5285861f`:**
- Copied the approved render byte-for-byte to `src-tauri/icons/icon-macos-1024.png` (sha256 `49ab24c6b1acfa265d2a8cf4ede1ce036c56cbdbfc34cd8d7fe4328977f5c604`, 433,502 bytes). No re-encode.
- Built the iconset in the scratchpad (outside the repo) with `sips` downscales plus a verbatim copy for the 1024 entry, then packed it with `iconutil` over `src-tauri/icons/icon.icns`.

| icon.icns | sha256 | size |
|-----------|--------|------|
| old (d471d9ea2, last changed 83dc57a76) | `4bcfe56071ee5a121949abe73f84e78685b4285999478f4c5b48fa4058cebf2b` | 1,325,522 bytes |
| new (a5285861f) | `aa29ad7712ed8102c78265279862acbe4b96e16e23cba8b13dcc60d365bf51ee` | 987,191 bytes |

## Generator parameters (to regenerate the master if the scratchpad is gone)

The master was produced by a throwaway Pillow script (not in the repo; Pillow is not a repo dependency):
- Canvas 1024x1024 RGBA, transparent.
- Body: rounded square 824x824 (100px margin on each side), corner radius 185.
- Fill: vertical linear gradient, top rgb(40,92,200) to bottom rgb(12,36,110), masked to the rounded square.
- Cat: `src-tauri/icons/icon.png` cropped to its alpha>40 bounding box, LANCZOS-scaled so its longer side is int(824*0.76) = 626px, centred on the canvas, its alpha clipped to the rounded-square mask.
- Reference samples of the result: (0,0) = (0,0,0,0); (512,110) = (36,85,190,255); (512,912) = (15,42,119,255).

## Rebuild recipe (macOS built-ins only)

```sh
M=src-tauri/icons/icon-macos-1024.png
B=<scratch>/icon.iconset; rm -rf "$B"; mkdir -p "$B"
for spec in 16x16:16 16x16@2x:32 32x32:32 32x32@2x:64 128x128:128 \
            128x128@2x:256 256x256:256 256x256@2x:512 512x512:512; do
  n=${spec%%:*}; z=${spec##*:}
  sips -z $z $z "$M" --out "$B/icon_$n.png"
done
cp "$M" "$B/icon_512x512@2x.png"   # verbatim, never through sips
iconutil -c icns "$B" -o src-tauri/icons/icon.icns
```

## Verification

- ICON-VERIFY-OK: master sha256 matches; icns round-trips through `iconutil -c iconset` to 10 entries; the 1024 entry is 1024x1024 and pixel-identical to the master; corner transparent; (512,110) = (36,85,190,255); (512,912) = (15,42,119,255); 16px entry has a transparent corner. Printed "pixels ok".
- SCOPE-OK: versus d471d9ea2, the only changed/untracked paths under `src-tauri/icons`, `public` and the four `tauri*.conf.json` are `src-tauri/icons/icon-macos-1024.png` and `src-tauri/icons/icon.icns`.
- `npx jest src/backend/__tests__/tauriConf.test.ts -t 'icon set'`: 4 passed, 52 skipped (same as baseline).
- `git show --stat HEAD` lists exactly the two icon paths; no iconset, script or Pillow reference was added to the repo.
- Tracer gate: the end-to-end verify re-run passed; no expansion tasks follow.
- Formatter check omitted by design: both written paths are binary (prettier infers no parser).

## User's live check (pending, not automatable)

A bundled macOS build (`pnpm tauri build`, or the release artifact) should show the blue icon in the Dock and the Cmd-Tab switcher with no grey box. `pnpm tauri:dev` also embeds `icon.icns` as the Dock icon, but only when `src-tauri/src/main.rs` recompiles (`generate_context!` reads it at compile time): if dev still shows the old icon, touch `src-tauri/src/main.rs` and relaunch. For a bundled .app already pinned in the Dock, the Dock's icon cache may need `killall Dock`.

Result: not yet checked by the user.

## Deviations from Plan

None - plan executed exactly as written.

## Self-Check: PASSED

- FOUND: src-tauri/icons/icon-macos-1024.png
- FOUND: src-tauri/icons/icon.icns
- FOUND: commit a5285861f (ancestor of HEAD)
