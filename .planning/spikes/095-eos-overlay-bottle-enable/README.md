---
spike: 095
idea: eos-overlay-macos
name: eos-overlay-bottle-enable
type: standard
validates: "Given the EOS overlay installed through GameLib's legendary, when `legendary eos-overlay enable --prefix <CrossOver bottle>` runs, then the bottle's user.reg carries the overlay key, Wine reads it back and `info --prefix` reports it enabled; `disable` removes it"
verdict: VALIDATED
related: [096]
tags: [epic, legendary, eos-overlay, crossover, bottle, wine-registry, wineserver, macos]
---

# Spike 095: enabling the EOS overlay in a CrossOver bottle

## What This Validates

Todo `2026-11-27-eos-overlay-in-game-on-macos-wine-prefixes`: on macOS GameLib can install the
EOS overlay but `getWinePrefixFolder` (`eos_overlay.ts:311`) returns null off Linux, so nothing
enables it per game. This spike checks the enable step itself against a real CrossOver bottle,
before 096 asks whether the overlay draws.

Test game: Trash Goblin (`54f7949350c949c6a2c47f12e7b15636`), bottle
`GameLib-legendary-54f7949350c949c6a2c47f12e7b15636`, CrossOver 26.3.0.

## Research

- **The game's prefix is the bottle, not `winePrefix`.** Trash Goblin's GamesConfig has
  `wineCrossoverBottle: GameLib-legendary-<appName>` and a stale `winePrefix` of
  `~/Games/GameLib/Prefixes/shared`. GameLib launches with `CX_BOTTLE=<bottle>` and
  `legendary launch … --wine <CrossOver>/bin/wine`, so the real prefix is
  `~/Library/Application Support/CrossOver/Bottles/<bottle>`. Porting `getWinePrefixFolder` by
  reading `winePrefix` on darwin would enable the overlay in the wrong prefix.
- **Bundled legendary (0.21.0 fork, `public/bin/arm64/darwin/legendary`) already has
  `--bottle <name>`** beside `--prefix` and `--app`; it resolves to the CrossOver Bottles path.
- What `enable` writes: one HKCU value, `Software\Epic Games\EOS\OverlayPath`, as a Z: path with
  forward slashes. It edits `user.reg` as a text file (no timestamp, upper-case `SOFTWARE`). It
  adds no Vulkan implicit-layer keys off Windows (`info`: "No enabled Vulkan layers").

| Approach | How | Pros | Cons |
|---|---|---|---|
| `enable --prefix <bottle path>` | legendary edits user.reg | what the TS code already calls on Linux | file edit races a running wineserver (below) |
| `enable --bottle <name>` | same, legendary resolves the path | GameLib has the name in settings | same race; CrossOver-only |
| `wine reg add` with `CX_BOTTLE` | through the wineserver | correct whether or not the bottle is running | GameLib would own the key shape instead of legendary |

## How to Run

```sh
export LEGENDARY_CONFIG_PATH="$HOME/Library/Application Support/GameLib/legendaryConfig/legendary"
LGD=public/bin/arm64/darwin/legendary/legendary
B="$HOME/Library/Application Support/CrossOver/Bottles/GameLib-legendary-54f7949350c949c6a2c47f12e7b15636"
$LGD -y eos-overlay install --path "$HOME/Library/Application Support/GameLib/tools/eos_overlay"
$LGD -y eos-overlay enable --prefix "$B"      # or: --bottle GameLib-legendary-<appName>
CX_BOTTLE=GameLib-legendary-<appName> /Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin/wine \
  reg query "HKCU\\Software\\Epic Games\\EOS"
```

## What to Expect

`info` flips from "Overlay enabled: No" to "Yes"; Wine's `reg query` shows `OverlayPath REG_SZ
Z:/…/tools/eos_overlay`; `disable` leaves no `OverlayPath` in user.reg.

## Investigation Trail

1. **Install** (`logs/install.log`): overlay 1.3.8 (CL-59787405), 247 MiB download, 625 MiB on
   disk, to GameLib's tools path. Contains `EOSOVH-Win64-Shipping.dll`,
   `EOSOverlayRenderer-Win64-Shipping.exe` and `EOSOverlayVkLayer-Win64.json`.
2. **Enable with no wineserver running** (`logs/user.reg.enable.diff`, `logs/wine-reg-query.log`):
   two lines appended to user.reg; Wine reads the value back despite the missing timestamp and
   forward slashes.
3. **Toggle while the bottle's wineserver runs** (`logs/live-server-*.log`,
   `logs/stale-server-exit.log`): the running server never sees legendary's edit (its `reg query`
   shows the key empty), and when the server exits it rewrites user.reg from memory, **erasing
   the enable**. Harness gotcha found on the way: CrossOver's bare `bin/wineserver` ignores
   `CX_BOTTLE` (it tried `~/.wine`), so `-k` silently killed nothing; use
   `WINEPREFIX=<bottle path> wineserver -k`.
4. **Clean round trip** (`logs/roundtrip.log`): enable `--prefix` → Wine reads it; disable →
   0 `OverlayPath` lines; enable `--bottle` → same path, Wine reads it; enable again → still one
   value (idempotent); `info` with no prefix only reports the install.

## Results

**VALIDATED, with a caveat for the build.** `legendary eos-overlay enable --prefix|--bottle`
against the CrossOver bottle produces a key Wine reads, and `disable` removes it. The Linux code
path works on macOS once the prefix resolves to the bottle.

Signal for the build:
- Resolve the prefix from `wineCrossoverBottle` (CrossOver), not `winePrefix`. Staging-fallback
  games use a plain prefix; not tested here.
- **Do not toggle while the game's bottle is running.** The edit is lost silently when the
  wineserver exits. Either disable the per-game switch while the game runs, or write the key
  through `wine reg add` with `CX_BOTTLE` set.
- Whether the overlay actually loads and draws is spike 096.
