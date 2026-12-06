---
spike: 096
idea: eos-overlay-macos
name: eos-overlay-crossover-render
type: standard
validates: "Given the EOS overlay enabled in a game's CrossOver bottle (095), when Trash Goblin launches the way GameLib launches it, then the game loads EOSOVH-Win64-Shipping.dll and Shift+F3 draws the overlay"
verdict: INVALIDATED
related: [095, 062, 063, 064]
tags: [epic, legendary, eos-overlay, crossover, d3dmetal, dxvk, wined3d, cef, shared-texture, macos, live]
---

# Spike 096: does the EOS overlay draw under CrossOver?

## What This Validates

With 095's key in the bottle, does the overlay actually work in game? The Steam overlay draws
under both CrossOver paths (062 DXVK→MoltenVK, 063/064 D3DMetal), but it injects Mac dylibs.
The EOS overlay is all Windows code: a D3D hook DLL in the game, plus a separate Chromium (CEF)
renderer process that draws into a texture shared with the game.

## Research

Done after the runs (2026-12-06), at the operator's request.

- **No Epic or CodeWeavers documentation** covers the EOS overlay under Wine or CrossOver. Epic's
  docs describe the overlay only for Windows rendering APIs. Heroic installs it by default
  (2.12.0) but documents no macOS behaviour; Heroic #1516 (2022) said it did not work on any Wine.
- **Closest prior art: Obelisk PR #54** (github.com/Zagrios/Obelisk/pull/54, open draft,
  Oct 2026). Obelisk is another macOS Wine launcher, using its own "Voile" runtime and DXMT, so
  neither CrossOver, D3DMetal nor DXVK. Per a third-party comment (CoryJah, 2026-11-26; not a
  maintainer result, and the PR body says no playtest exists) the overlay failed in two places:
  1. *Renderer crash:* Wine's DirectWrite listed only one font, so Chromium's
     `gfx::SystemFonts::Initialize()` recursed on the `"sans"` fallback and crashed. Fixed by
     bundling Arial/Tahoma or mapping `FontSubstitutes`.
  2. *Invisible overlay:* EOSOVH creates a `D3D11_RESOURCE_MISC_SHARED` texture and calls
     `IDXGIResource::GetSharedHandle`. Their backend returned `E_INVALIDARG`, so EOSOVH bailed
     before drawing. Fixed in their own D3D11 layer (Neptune) by faking the handle and resolving
     `OpenSharedResource` locally.
  They also binary-patched `EOSOverlayRenderer-Win64-Shipping.exe` to `--disable-gpu
  --disable-gpu-compositing --single-process` and skip `use-angle=d3d11`. The comment claims
  "100% working": Shift+F3, input and invites.
- **Checked locally against overlay 1.3.8:** the shared-texture setting names that comment quotes
  (`TryEnableSharedTextures`, `IsSharedTexturesEnabled`, `shared_texture_enabled`) appear in no
  overlay binary or config, so they are Obelisk/Neptune names, not an EOS switch. The renderer
  does carry its own fallback (`"Failed to duplicate handle for host process: disabling shared
  texture updates!"`). `use-angle` is a string inside the exe, which matches the comment's need to
  patch it. The CrossOver bottle has no fonts in `windows/Fonts` (CrossOver supplies them), so the
  font-recursion crash is possible here but unconfirmed. Our CEF log shows `NOTREACHED`, not a
  recursion.
- **What this means for 096:** both failure points have a demonstrated workaround on macOS Wine,
  but each needs either a patched Epic binary or a D3D11 shim GameLib does not own. CrossOver's
  D3DMetal is closed source, so the Neptune-style handle fix is not available. A renderer-flag
  patch alone (CPU paint) might get past the crash on D3DMetal, where the hook already attaches
  (`GraphicsReady=1`); that is untested.

## How to Run

```sh
./run.sh <label> [dxvk|d3dmetal|wined3d]    # empty = CrossOver's default for the title
```

`run.sh` repeats GameLib's logged launch (2026-11-30 `launch.log`): `legendary launch <app>
--wine <CrossOver wine>` with `CX_BOTTLE` and the same env, plus `CX_GRAPHICS_BACKEND` when
given. CrossOver's `wine` detaches, so `WINEDEBUG` output never reaches `wine.log`. Read loaded
modules with `lsof -p <game pid>` instead. Evidence lives in the bottle:
`AppData/Local/Epic Games/EOSOverlay/{cef.log,CrashReports/}` and the game's `Player.log`
(`AppData/LocalLow/Spilt Milk Studios/TrashGoblin/`).

## Investigation Trail

1. **Run 1, CrossOver default = D3DMetal** (`logs/run1-default/`). `lsof`: `EOSSDK-Win64-Shipping.dll`,
   then `EOSOVH-Win64-Shipping.dll` from the registered path; `d3d11`/`dxgi` from `apple_gptk`.
   `EOSOverlayRenderer-Win64-Shipping.exe` started with network and storage utility children.
   **Operator: Shift+F3 does nothing; no toast seen.** Player.log shows `GraphicsReady=1` (the
   hook attached to D3DMetal) but the renderer died. The SDK reopened it five times, then gave up
   (`RenderProcess=0`). `cef.log`: `FATAL:check.cc(376) Check failed: false (NOTREACHED)` on a
   non-main thread about 13 s after start; CrashContext shows exception 0x80000003, stack all in
   libcef (no symbols). Renderer flags: `--in-process-gpu --use-gl=angle --eos-dxgi-luid=1009`.
   That is an ANGLE-on-D3D11 device on the game's adapter and a texture shared with the game, so
   cross-process shared textures are the likely gap (063 run 1 logged `VK_KHR_EXTERNAL_MEMORY_WIN32
   not supported` on CrossOver's DXVK). This is inferred, not symbolised.
2. **Run 2, forced DXVK** (`logs/run2-dxvk/`). DXVK `d3d11` loaded (with Wine's `dxgi`; DXVK logs
   `Adapter is not a DXVK adapter`) and `EOSOVH` loaded, but the hook never attached:
   `GraphicsReady=0, WidgetManager=0`, and the renderer was never started. Worse than D3DMetal.
3. **Run 3, wined3d** (`logs/run3-wined3d/`), to separate "D3DMetal/DXVK sharing" from "CEF
   under Wine". The renderer started and **crashed with the same code** (`Render process closed
   with exit code 2147483651`), twice, before the game quit cleanly at ~2 min. So the renderer
   crash does not depend on the backend.
4. Bottle restored: `legendary eos-overlay disable --prefix` with no server running; 0
   `OverlayPath` lines.

## Results

**INVALIDATED** on CrossOver 26.3.0 with overlay 1.3.8 (EOS SDK 1.19 in Trash Goblin):

| Backend | Hook attaches | Renderer | Overlay |
|---|---|---|---|
| D3DMetal (default) | yes (`GraphicsReady=1`) | crashes ~13 s, NOTREACHED, 5 retries | no (operator: Shift+F3 nothing) |
| DXVK (forced) | no (`GraphicsReady=0`) | never started | no |
| wined3d (forced) | started | crashes, same code | no |

Only the D3DMetal run had the operator press Shift+F3. On the other two backends the logs alone
rule the overlay out. n=1 title. A game on a newer EOS SDK, or a later CrossOver, could differ.

Signal for the build:
- **Do not ship the per-game EOS overlay switch on macOS.** The plumbing works (095), but the
  overlay cannot draw. Showing the switch would promise a feature that silently does nothing.
- **The macOS install panel is a 625 MiB download that can do nothing.** Hiding or declining the
  install/update on darwin is a follow-up decision, not made here.
- Re-test only if a CrossOver release notes D3D11 shared-resource / keyed-mutex support across
  processes, or an EOS overlay update changes its renderer. `run.sh` reproduces in ~1 min.
