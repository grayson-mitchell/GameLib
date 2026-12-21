/**
 * Source-shape gates for the one-shot boot (Phase 66 D-08, D-16). This file boots nothing and
 * carries no jest.mock: it only reads source text, so it adds nothing to the mock ceilings.
 *
 * What it pins: bootstrap.ts holds exactly one top-level `let` (the latch), no per-block
 * once-guard booleans, no module-level i18nReady; the BOOT_STEP_NAMES literal keeps the ordering
 * anchors the boot comments record; and no sidecar test boots outside `bootFresh()`.
 */
import { readFileSync, readdirSync } from 'node:fs'
import { join } from 'node:path'
import { stripSourceComments } from 'backend/testUtils/stripSourceComments'

const BOOTSTRAP = join(__dirname, '..', 'bootstrap.ts')
const strippedBootstrap = stripSourceComments(readFileSync(BOOTSTRAP, 'utf-8'))

describe('bootstrap.ts source shape (D-08)', () => {
  it('has exactly one top-level let, the latch', () => {
    const topLevelLets = strippedBootstrap
      .split('\n')
      .filter((line) => /^let\s/.test(line))
    expect(topLevelLets).toEqual(['let booted = false'])
  })

  it('has no DXMT boot wiring: DXMT is Rust-owned, one owner (87-31, D-06)', () => {
    // The strip drops comment lines, so the prose that records the move does not count.
    expect(strippedBootstrap).not.toContain('registerDxmtListeners')
    expect(strippedBootstrap).not.toMatch(/from '\.\.\/tools\/dxmt'/)
  })

  it('has no *Initialized / *Registered once-guard and no module-level i18nReady', () => {
    expect(strippedBootstrap).not.toMatch(
      /\b[a-zA-Z]+(Initialized|Registered)\b/
    )
    expect(strippedBootstrap).not.toMatch(/^(let|var|const)\s+i18nReady\b/m)
  })

  it('lists the boot steps with the ordering anchors in strictly increasing order', () => {
    const match = /export const BOOT_STEP_NAMES = \[([\s\S]*?)\] as const/.exec(
      strippedBootstrap
    )
    expect(match).not.toBeNull()
    const names = [...(match?.[1] ?? '').matchAll(/'([a-z0-9-]+)'/g)].map(
      (m) => m[1]
    )
    const anchors = [
      'logger',
      'stores',
      'config',
      // 66.3-17: the secret-store choice and the Humble owners are built before any handler is
      // registered; the keyring touch (migration) stays in 'secret-stores' below. (The SteamGridDB
      // owner left with Phase 86 Plan 15 and the ITAD owner with Plan 17: Rust owns both keys.)
      'secret-vault',
      'command-runner',
      'online-monitor-owner',
      // 87-56c: 'engine-state' left the anchors with its boot step (the engine state is Rust's).
      'i18n',
      'register-handlers',
      'rpc-server',
      // T-28-10 / T-66-27: the keyring/dev-vault arm (the Humble store only since 90-17) runs after the RPC server
      // is bound. The orphaned-token cleanup is Rust's now.
      'secret-stores',
      'online-monitor',
      // Runs after the RPC server and transport are bound, before READY.
      'rosetta',
      // 92.3-14: the shell's sign-in owner starts the probe pass; no boot step does (`sign-in-probe` is gone).
      // 98.4-08: `startup-protocol-url` is deleted (every link is Rust's), so READY is the last step.
      'ready-sentinel'
    ]
    const positions = anchors.map((anchor) => names.indexOf(anchor))
    expect(positions.every((position) => position >= 0)).toBe(true)
    expect([...positions].sort((a, b) => a - b)).toEqual(positions)
    expect(new Set(names).size).toBe(names.length)
    // 91.2-28 (research Pitfall 3): Rust's legendary_watch is the only installed.json watcher, so no TS step opens one.
    expect(names).not.toContain('installed-json-watcher')
    expect(strippedBootstrap).not.toContain('createInstalledJsonWatcher')
    // 93-17 (D-10): the download queue is the Rust shell's actor, so no TS step builds one.
    expect(names).not.toContain('download-queue')
    expect(strippedBootstrap).not.toContain('createDownloadQueue')
    expect(strippedBootstrap).not.toContain('downloadmanager/downloadqueue')
    // 98.4-08: the 'store-managers' step was the last caller of `createRustQueueClient`, so no TS step builds a queue client.
    expect(strippedBootstrap).not.toContain('createRustQueueClient')
  })
})

describe('stores modules construct nothing at import (66.1-25, MH-1)', () => {
  const STORE_MODULES = [
    'constants/key_value_stores.ts',
    'macArch/stores.ts',
    // 92.3-20: stores/humbleConfigStore.ts, stores/gogConfigStore.ts and storeManagers/legendary/stores.ts are deleted (Rust owns those files)
    // 98.2-23: storeManagers/nile/stores.ts is deleted (the Rust Clear Cache owns the two Amazon caches)
    'storeManagers/sideload/stores.ts',
    'storeManagers/steam/stores.ts'
  ]

  it.each(STORE_MODULES)(
    '%s has no top-level store binding and exports one factory',
    (file) => {
      const stripped = stripSourceComments(
        readFileSync(join(__dirname, '..', '..', file), 'utf-8')
      )
      const lines = stripped.split('\n')
      expect(lines.filter((l) => /^(export\s+)?(let|const)\s/.test(l))).toEqual(
        []
      )
      expect(
        lines.filter((l) => /^export function create\w+Stores\(/.test(l))
      ).toHaveLength(1)
    }
  )

  it('the registry and the factory index construct nothing at import', () => {
    for (const file of ['storeRegistry.ts', 'createStores.ts']) {
      const stripped = stripSourceComments(
        readFileSync(join(__dirname, '..', '..', 'stores', file), 'utf-8')
      )
      expect(
        stripped.split('\n').filter((l) => /^(let|const)\s/.test(l))
      ).toEqual([])
    }
  })
})

describe('register-handlers and legacy-zoom-cleanup source shape (D-08, C-03)', () => {
  it('handlers.ts has no top-level registration statement', () => {
    const stripped = stripSourceComments(
      readFileSync(join(__dirname, '..', 'handlers.ts'), 'utf-8')
    )
    const bad = stripped
      .split('\n')
      .filter((l) => /^(ipcMain\.handle|register[A-Z]\w*\()/.test(l))
    expect(bad).toEqual([])
  })

  it('the legacy-zoom-cleanup step reads ctx.paths.userData, not getPath', () => {
    expect(readFileSync(BOOTSTRAP, 'utf-8')).toContain(
      'removeLegacyZoomData(ctx.paths.userData)'
    )
    expect(strippedBootstrap).not.toMatch(
      /removeLegacyZoomData\(platformApi\.app\.getPath/
    )
  })
})

describe('no sidecar test boots outside the harness (D-08)', () => {
  const EXEMPT = new Set(['bootSourceShape.test.ts'])
  const BOOT_CALL = /(?<![.\w])init\(|startSidecar\(/

  function withoutLiterals(source: string): string {
    return source
      .replace(/'(?:[^'\\\n]|\\.)*'/g, "''")
      .replace(/"(?:[^"\\\n]|\\.)*"/g, '""')
      .replace(/`(?:[^`\\]|\\[\s\S])*`/g, '``')
  }

  it('finds no init( or startSidecar( call in any sidecar test but the harness', () => {
    const files = readdirSync(__dirname).filter(
      (name) => name.endsWith('.test.ts') && !EXEMPT.has(name)
    )
    expect(files.length).toBeGreaterThanOrEqual(30)

    const offenders = files.filter((name) =>
      BOOT_CALL.test(
        withoutLiterals(
          stripSourceComments(readFileSync(join(__dirname, name), 'utf-8'))
        )
      )
    )
    expect(offenders).toEqual([])
  })

  it('catches a synthetic offender (self-test)', () => {
    expect(BOOT_CALL.test(withoutLiterals('init(input, output)'))).toBe(true)
    expect(
      BOOT_CALL.test(withoutLiterals("it('init() boots', () => {})"))
    ).toBe(false)
    expect(BOOT_CALL.test(withoutLiterals('x.init(a)'))).toBe(false)
  })
})

describe('66.1 MH-3: registrations take slices', () => {
  const SIDECAR_DIR = join(__dirname, '..')
  const BANNED_BINDINGS = [
    'libraryManagerMap',
    'storeLaunchHooks',
    'getGame',
    'spawnAsync',
    'handleExit',
    'callRunner',
    'runWineCommand'
  ]
  // 91.2-14: `installedJsonWatcher.ts` is deleted (Rust's legendary_watch is the only installed.json watcher), so the
  // scan is the `*Registration.ts` files alone.
  const allFiles = readdirSync(SIDECAR_DIR).filter((name) =>
    name.endsWith('Registration.ts')
  )
  const files = allFiles
  const sources = files.map((name) => ({
    name,
    source: stripSourceComments(readFileSync(join(SIDECAR_DIR, name), 'utf-8'))
  }))

  /** Every `import ... from '<path>'` that is not a type-only import: its clause and path. */
  function valueImports(source: string): { clause: string; path: string }[] {
    return [
      ...source.matchAll(/^import\s+(?!type\b)([\s\S]*?)\s+from\s+'([^']+)'/gm)
    ].map((m) => ({ clause: m[1] ?? '', path: m[2] ?? '' }))
  }

  it('no registration value-imports a singleton, a stores module or a legacy accessor', () => {
    // 25 -> 24 (Phase 87 Plan 36): `wineToolsFlowRegistration.ts` is deleted.
    // 24 -> 23 (Phase 87 Plan 53): `engineFlowRegistration.ts` is deleted.
    // 23 -> 22 (Phase 89 Plan 15): `steamPollEventRegistration.ts` is deleted.
    // 22 -> 21 (2026-12-04, Phase 90.1 Plan 26): `depotHostRegistration.ts` is deleted.
    // 21 -> 19 (2026-12-07, Phase 94 Plan 29): `humbleFlowRegistration.ts` and `humbleLoginFlowRegistration.ts` are deleted
    // (every Humble renderer channel is native); the scan reads 19.
    // 19 -> 18 (2026-12-09, Phase 91.1 Plan 22): `eosOverlayFlowRegistration.ts` is deleted (all eight EOS overlay channels are native).
    // 18 -> 17 (2026-12-10, Phase 91.2 Plan 15): `installedJsonWatcher.ts` is deleted (91.2-14), the one non-`Registration.ts` file in the scan.
    // 17 -> 16 (2026-12-17, Phase 92.3 Plan 15): `runnerAuthFlowRegistration.ts` is deleted (its last five channels are native).
    // 16 -> 15 (2026-12-17, Phase 93 Plan 17): `downloadQueueFlowRegistration.ts` is deleted (its five channels are native).
    // 15 -> 14 (2026-12-18, Phase 98 Plan 01): `clipboardFlowRegistration.ts` is deleted (both its channels are native).
    // 14 -> 13 (2026-12-18, Phase 98 Plan 05): `devEpicCookieSweepRegistration.ts` is deleted (the dev-only channel had no caller).
    // 13 -> 12 (2026-12-18, Phase 98 Plan 06): `dialogFlowRegistration.ts` is deleted (`openDialog` is native).
    // 12 -> 11 (2026-12-18, Phase 98 Plan 07): `storeEmbedFlowRegistration.ts` is deleted (its ten channels are native).
    // 11 -> 10 (2026-12-19, Phase 98.1 Plan 17 / 98.1-17): `settingsFlowRegistration.ts` is deleted (every settings channel is native).
    // 10 -> 9 (2026-12-19, Phase 98.1 plan 98.1-10): `enrichmentFlowRegistration.ts` is deleted (its last two channels are native).
    // 9 -> 8 at 98.1-11 (2026-12-19): `runnerMiscFlowRegistration.ts` is deleted; measured 8.
    // 8 -> 7 at 98.2-17 (2026-12-20): `steamFlowRegistration.ts` is deleted; measured 7.
    // 7 -> 6 at 98.2-22 (2026-12-20): `installFlowRegistration.ts` is deleted; measured 6.
    // 6 -> 5 at 98.2-24 (2026-12-20): `shellFilesFlowRegistration.ts` is deleted; measured 5.
    // 5 -> 4 at 98.3-03 (2026-12-21): `steamAuthFlowRegistration.ts` is deleted; measured 4.
    // 4 -> 3 at 98.3-10 (2026-12-21): `gameDetailsFlowRegistration.ts` is deleted; measured 3.
    // 3 -> 2 at 98.4-09 (2026-12-21): `appShellFlowRegistration.ts` is deleted; measured 2.
    // 2 -> 0 at 98.4-10 (2026-12-21): `oauthLoginFlowRegistration.ts` and `loginSeamRegistration.ts` are deleted; measured 0. The
    // sidecar registers no renderer channel, so no registration module remains: the scan below is over nothing by design, and a
    // `*Registration.ts` that appears again fails this equality and then has to pass the checks that follow.
    expect(allFiles).toEqual([])
    const offenders: string[] = []
    for (const { name, source } of sources) {
      for (const { clause, path } of valueImports(source)) {
        if (/(^|\/)(key_value_)?stores$/.test(path)) {
          offenders.push(`${name}: imports ${path}`)
        }
        for (const binding of BANNED_BINDINGS) {
          // Inline `type X` specifiers are fine; only a value binding counts.
          const withoutTypes = clause.replace(/\btype\s+\w+(\s+as\s+\w+)?/g, '')
          if (new RegExp(`\\b${binding}\\b`).test(withoutTypes)) {
            offenders.push(`${name}: imports ${binding}`)
          }
        }
      }
    }
    expect(offenders).toEqual([])
  })

  it('no registration require()s or dynamically import()s a stores module or a banned binding', () => {
    const offenders: string[] = []
    const callRe =
      /(?:\bawait\s+)?\b(?:require|import)\(\s*['"]([^'"]+)['"]\s*\)/g
    for (const { name, source } of sources) {
      for (const m of source.matchAll(callRe)) {
        const path = m[1] ?? ''
        if (/(^|\/)(key_value_)?stores$/.test(path)) {
          offenders.push(`${name}: loads ${path}`)
        }
        // The text before the call: `const { a, b } =` (destructure) or `x =`; after it: `.prop`.
        const before = source.slice(Math.max(0, m.index - 200), m.index)
        const after = source.slice(
          m.index + m[0].length,
          m.index + m[0].length + 80
        )
        const destructured =
          /\{([^{}]*)\}\s*(?::[^=]+)?=\s*$/.exec(before)?.[1] ?? ''
        const accessed = /^\)?\s*\.\s*(\w+)/.exec(after)?.[1] ?? ''
        for (const binding of BANNED_BINDINGS) {
          if (
            new RegExp(`\\b${binding}\\b`).test(destructured) ||
            accessed === binding
          ) {
            offenders.push(`${name}: loads ${binding} from ${path}`)
          }
        }
      }
    }
    expect(offenders).toEqual([])
  })

  it('the dynamic-load scan catches a destructured banned binding (self-test)', () => {
    const src =
      "const { spawnAsync } = await import('../utils')\nconst x = require('../stores')"
    const callRe =
      /(?:\bawait\s+)?\b(?:require|import)\(\s*['"]([^'"]+)['"]\s*\)/g
    const hits = [...src.matchAll(callRe)].map((m) => m[1])
    expect(hits).toEqual(['../utils', '../stores'])
  })

  it('no registration enters the storeManagers index for its side effects', () => {
    const offenders: string[] = []
    for (const { name, source: raw } of sources) {
      if (
        /^import\s+['"]\.\.\/storeManagers['"]/m.test(raw) ||
        /import\(\s*['"](?:\.\.\/|backend\/)storeManagers['"]\s*\)/.test(raw)
      ) {
        offenders.push(name)
      }
    }
    expect(offenders).toEqual([])
  })

  /**
   * Registrations that take no deps. Each one was read and is genuinely uncoupled from the
   * boot's stores and managers, OR is listed with the reason it is coupled and who removes it.
   * A new zero-param registration fails here until someone decides which it is.
   */
  const ZERO_PARAM_REGISTRATIONS: Record<string, string> = {
    // registerHumbleFlows left this list in 66.3-06 and registerDevEpicCookieSweepFlow,
    // registerDepotHostFlows and registerHumbleLoginFlows in 66.3-09, each as a rows-only change
    // that kept a COUPLED hidden holder (bindHumbleStores). 66.3-17 deleted that holder: both Humble
    // registrations now take a single injected deps object carrying `humble` (the boot's user,
    // library, seam slot and app info), and registerOAuthLoginFlows / registerDevEpicCookieSweepFlow
    // take the boot's seam slot. registerOAuthLoginFlows and registerStoreEmbedFlows left it in
    // 66.3-10 (each now takes `{ ipc, ... }`).
  }

  it('every exported register*Flows takes a single injected `deps` parameter unless it is on the explicit zero-param allowlist', () => {
    const offenders: string[] = []
    const zeroParam: string[] = []
    let checked = 0
    for (const { name, source } of sources) {
      for (const m of source.matchAll(
        /export (?:async )?function (register\w+Flows?)\(([^)]*)\)/g
      )) {
        const params = (m[2] ?? '').trim()
        if (params === '') {
          zeroParam.push(m[1] ?? '')
          if (!((m[1] ?? '') in ZERO_PARAM_REGISTRATIONS)) {
            offenders.push(
              `${name}: ${m[1]}() is not on the zero-param allowlist`
            )
          }
          continue
        }
        checked += 1
        if (!/^deps\s*:/.test(params)) {
          offenders.push(`${name}: ${m[1]}(${params})`)
        }
      }
    }
    // 98.4-10 (2026-12-21): no `*Registration.ts` remains, so none is checked (the first test above holds the directory empty).
    expect(checked).toBe(0)
    expect(offenders).toEqual([])
    // No stale entries: every allowlisted name still exists as a zero-param registration.
    expect(zeroParam.sort()).toEqual(
      Object.keys(ZERO_PARAM_REGISTRATIONS).sort()
    )
  })
})
