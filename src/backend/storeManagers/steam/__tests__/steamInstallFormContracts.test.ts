/**
 * Contract gate for phase 34.13 plan 01: the install-form type declarations (D-17) in `src/common`, and one
 * deliberate absence (D-26). Every assertion is a compile-time literal check (the field or interface has the right
 * shape, enforced by `pnpm codecheck`) or a source-text check over a comment-stripped file (ts-jest is
 * transpile-only here, so the text checks are what fail under jest).
 *
 * 98.5-09 removed the pins on the deleted backend declarations (`SteamMetadataCacheEntry` in `stores.ts` and
 * `getFactoryDefaults()` in `config.ts`); the renderer-facing contracts below survive.
 */
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { stripSourceComments } from 'backend/testUtils/stripSourceComments'
import type { GameInfo, InstallArgs } from 'common/types'
import type { SteamBottleEligibilityVerdict } from 'common/types/steam'

const commonTypesSource = stripSourceComments(
  readFileSync(join(__dirname, '../../../../common/types.ts'), 'utf8')
)

const steamCommonTypesSource = stripSourceComments(
  readFileSync(join(__dirname, '../../../../common/types/steam.ts'), 'utf8')
)

describe('D-17: Windows-via-bottle install override', () => {
  it('accepts steamForceWindowsViaBottle: true on InstallArgs alongside platformToInstall', () => {
    const args: InstallArgs = {
      path: '/tmp/install-path',
      platformToInstall: 'Windows',
      steamForceWindowsViaBottle: true
    }
    expect(args.steamForceWindowsViaBottle).toBe(true)
  })

  it('treats an absent steamForceWindowsViaBottle as the legal legacy/no-override shape', () => {
    const args: InstallArgs = {
      path: '/tmp/install-path',
      platformToInstall: 'Windows'
    }
    expect(args.steamForceWindowsViaBottle).toBeUndefined()
  })

  it('leaves platformToInstall: InstallPlatform declared unchanged on InstallArgs — the override is additive, not a reinterpretation', () => {
    // Regression guard: a future "simplification" that folds the override
    // back into platformToInstall would route every mac-native install into
    // the bottle, because installSteamGame() hardcodes platformToInstall:
    // 'Windows' for every Steam install already.
    expect(commonTypesSource).toMatch(/platformToInstall:\s*InstallPlatform/)
  })

  it('declares InstallArgs.steamForceWindowsViaBottle?: boolean in common/types.ts source', () => {
    expect(commonTypesSource).toMatch(/steamForceWindowsViaBottle\?:\s*boolean/)
  })
})

describe('D-17: Windows depot-availability signal and forced-install verdict', () => {
  it('documents GameInfo.is_windows_native: true (the ENFORCING half is the source gate below -- 34.13 review A-07)', () => {
    // Renamed from "accepts …": a `Partial<GameInfo>` literal cannot measure
    // acceptance under ts-jest's transpile-only mode, and would pass even if
    // the field were deleted. The `toMatch` gate below is the load-bearing
    // half; this stays for editor/documentation value only.
    const info: Partial<GameInfo> = {
      app_name: 'test-app',
      is_windows_native: true
    }
    expect(info.is_windows_native).toBe(true)
  })

  it('declares GameInfo.is_windows_native?: boolean in common/types.ts source', () => {
    expect(commonTypesSource).toMatch(/is_windows_native\?:\s*boolean/)
  })
})

describe('D-26: the always-show setting is RETIRED, not declared', () => {
  // D-26 cut D-13's global always-show setting outright — the caret's
  // "Install with options…" affordance (D-21) replaces it, and plan
  // 34.13-04 (which would have built its UI/backend accessor) is deleted
  // from disk. This assertion is the guard against a future
  // executor reviving the key from `34.13-PATTERNS.md`'s retired trap
  // section. It is expected to be GREEN already, on the
  // pre-edit (RED) tree, because the key was never declared — this block
  // is a regression gate against revival, not a RED-proven declaration
  // gate, and is deliberately excluded from the four-identifier RED proof.
  it("D-26 cut the setting because D-21's caret puts the options dialog one click away on every surface — AppSettings declares no alwaysShowSteamInstallForm key", () => {
    expect(commonTypesSource).not.toMatch(/alwaysShowSteamInstallForm/)
  })
})

describe('isSteamBottleEligible verdict shape', () => {
  it('declares export interface SteamBottleEligibilityVerdict in common/types/steam.ts source', () => {
    expect(steamCommonTypesSource).toMatch(
      /export interface SteamBottleEligibilityVerdict/
    )
  })

  it('SteamBottleEligibilityVerdict requires eligible, hasWindowsDepot, hasMacDepot and platformsCaptured; wineVersion/bottleName stay optional', () => {
    const minimal: SteamBottleEligibilityVerdict = {
      eligible: true,
      hasWindowsDepot: false,
      hasMacDepot: false,
      platformsCaptured: false
    }
    expect(minimal.eligible).toBe(true)
  })

  it('documents that SteamBottleEligibilityVerdict carries eligible, hasWindowsDepot, hasMacDepot, platformsCaptured, wineVersion and bottleName (34.13 review A-07: the enforcing half is the compile pin below plus the source gate above)', () => {
    const full: SteamBottleEligibilityVerdict = {
      eligible: true,
      hasWindowsDepot: true,
      hasMacDepot: true,
      platformsCaptured: true,
      wineVersion: {
        bin: '/usr/bin/wine',
        name: 'GE-Proton',
        type: 'proton'
      },
      bottleName: 'GameLib'
    }
    expect(full.eligible).toBe(true)
    expect(full.bottleName).toBe('GameLib')
  })

  it('A-07 COMPILE PIN: eligible is REQUIRED on SteamBottleEligibilityVerdict', () => {
    // A-07: the old version of this spec was named "requires eligible:
    // boolean (minimal literal must supply it)" and asserted
    // `typeof minimal.eligible === 'boolean'` on a literal the test itself
    // wrote -- it would pass unchanged if `eligible` were made optional, so
    // it measured a different property than its name claimed. This
    // `@ts-expect-error` is the assertion that actually fails (at
    // `tsc --noEmit`) the moment `eligible` stops being required.
    // @ts-expect-error -- `eligible` is required
    const missingEligible: SteamBottleEligibilityVerdict = {}
    expect(missingEligible).toBeDefined()

    const minimal: SteamBottleEligibilityVerdict = {
      eligible: false,
      hasWindowsDepot: false,
      hasMacDepot: false,
      platformsCaptured: false
    }
    expect(minimal.eligible).toBe(false)
  })

  it('34.14 COMPILE PIN: hasWindowsDepot and platformsCaptured are REQUIRED — an optional pair would let a construction site silently reintroduce the undefined-vs-false collapse', () => {
    // @ts-expect-error -- `hasWindowsDepot`, `hasMacDepot` and `platformsCaptured` are required
    const missingDepotPair: SteamBottleEligibilityVerdict = { eligible: true }
    expect(missingDepotPair).toBeDefined()
  })

  it('34.15 D-12 COMPILE PIN: hasMacDepot is REQUIRED — mirrors the 34.14 pin above so the mac field cannot silently become optional', () => {
    // @ts-expect-error -- `hasMacDepot` is required
    const missingMacDepot: SteamBottleEligibilityVerdict = {
      eligible: true,
      hasWindowsDepot: false,
      platformsCaptured: false
    }
    expect(missingMacDepot).toBeDefined()
  })
})
