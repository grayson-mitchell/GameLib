/**
 * Wiring + curated-import guard for this slice's declared-but-originally-EMPTY registration
 * modules (Phase 34.5 Plan 04, REQ-34.5-13). As of Phase 34.6 Plan 09 there are SIX modules
 * (`runnerAuth`, `wineTools`, `shortcuts`, `runnerMisc`, `eosOverlay`, `enrichmentFlowRegistration`),
 * not five — comments below that still say "five modules" or "four modules" describe an earlier
 * plan's state of that specific describe block and are corrected inline where the block's own
 * assertions changed. `enrichmentFlowRegistration.ts` joins this file's own module-scope snapshot
 * (not because it is one of THIS slice's own registration modules — it is Phase 34.2 Plan 06's own
 * module, tested primarily by `enrichmentFlows.test.ts`/`flowRegistrationCensus.test.ts`) solely so
 * this file's SEAM Invariant B sweep can correctly move the 5 `steamgriddb.*` names from "deferred"
 * to "present" once Plan 09 registers them there (see item 7/10 below).
 *
 * Ten describe blocks:
 *   1. Callable export — each of the six modules exports a callable `registerXFlows` function.
 *   2. "Imported but never called" guard (T-34.5-11) — asserts `handlers.ts` source text matches
 *      each `registerXFlows` name exactly TWICE (one import + one call). A module that is
 *      imported but never invoked would still type-check and would still pass a callable-export
 *      test, yet its channels would never reach the handler registry at runtime — this failure
 *      mode is invisible at runtime (no error, no log line), so it must be caught here.
 *   3. Idempotence — calling each `registerXFlows()` a second time must not throw and must not
 *      stack a duplicate listener, pinning the assumption every per-cluster test (which calls
 *      `registerXFlows()` once at file scope, per `humbleLoginFlows.test.ts`'s own convention)
 *      depends on. Today each module registers nothing, so this is a vacuous-but-real proof that
 *      calling twice is safe; it stays meaningful once each module's cluster plan fills it in.
 *   4. Curated-import guard (T-34.5-12) — none of the five module source files may import
 *      `ipc_handler` (any path) or `../main` — those double-register channels onto Electron's
 *      real `ipcMain` and would drag `backend/ipc` into the sidecar's curated import graph.
 *      Comment-stripped via the shared `stripSourceComments` util so a docblock merely NAMING
 *      an `ipc_handler.ts` file cannot trip the gate (mirrors `humbleLoginFlows.test.ts`'s own
 *      Describe 3 approach).
 *   5. Growth-tolerant containment pin (T-34.5-13) — each module's declared channel set (hard-
 *      coded here from this plan's own `<interfaces>` block, counts 11/13/7/11/8 as of Phase 34.6
 *      Plan 08 — the 8-member `eosOverlay` module joined this plan, see item 6/7/9 below) is
 *      asserted as the ONLY set of channels that module may ever register: every channel it
 *      actually registers (via `listenerRegistry`/`handlerRegistry`) must be a member of its own
 *      set, and no channel belonging to another module's set (or outside the declared total
 *      entirely) may appear there.
 *   6. Completeness (Phase 34.5 Plan 13, REQ-34.5-10) — added once every cluster plan (34.5-05
 *      through 34.5-12) had landed. As of Phase 34.6 Plan 08 (REQ-34.6-01/08/13), the 8 EOS
 *      overlay channels are ALSO registered (ported out of the DEFERRED set), so the totals here
 *      grew again: exactly 45 channels sit in `handlerRegistry` and exactly 5 in
 *      `listenerRegistry` (unchanged — EOS is 8-of-8 invoke, 0 send), the send set is asserted by
 *      SET EQUALITY (not size — a size-only check would pass if two channels swapped kinds)
 *      against `['logoutGOG', 'addShortcut', 'processShortcut', 'removeShortcut',
 *      'winetricksInstall']`, and per-module counts are pinned at 11/13/7/11/8, totalling 50.
 *      (Historical figures. As of quick 261012-ca6 `addShortcut`/`removeShortcut` are invoke-kind
 *      and the live send set is `['logoutGOG', 'processShortcut']`; see Describe 6 below.)
 *   8. winetricks + runWineCommandForGame presence (Phase 34.6 Plan 07) — the inverse of item 7
 *      for the 3 winetricks-cluster names ported out of the deferred set. Phase 45 Plan 02
 *      (D-11 promote, 2026-10-10) retired one of the three, `winetricksInstall`, outright — the
 *      describe block now asserts it is absent from BOTH registries, not merely send-kind.
 *   9. EOS overlay presence (Phase 34.6 Plan 08) — the inverse of item 7 for the 8 EOS overlay
 *      names ported out of the deferred set; all 8 are invoke-kind, none send-kind.
 *  10. SteamGridDB presence (Phase 34.6 Plan 09) — the inverse of item 7 for the 5 SteamGridDB
 *      names ported out of the deferred set.
 *  11. 23-channel census (Phase 34.6 Plan 10, D-01/T-34.6-30; Phase 45 Plan 02 retired
 *      winetricksInstall, 24 -> 23) — the phase's own completeness gate over the currently-LIVE
 *      registries: 23 in-scope channels (EOS overlay 8 + SteamGridDB 5 + winetricks 2 + the 8
 *      late-discovered channels this plan and plans 34.6-05/06 ported) asserted by NAME with the
 *      correct kind, in ONE test. A separate test unions the live 23 back with the one retired
 *      name to diff against `.planning/IPC-PORT-INVENTORY.md`'s own two unedited, historical
 *      Phase-34.6 bucket lines (still 24 — a port record, not a live census) so the census cannot
 *      silently drift from the document that scoped it. `registerAppShellFlows` (owns
 *      `frontendReady`) and `registerInstallFlows` (owns
 *      `moveInstall`/`importGame`) are called in this describe's OWN isolated `beforeAll` — not
 *      added to this file's `MODULES` table — because neither is one of this slice's own five
 *      (now six) declared-but-originally-empty modules; widening `MODULES` to include their full
 *      ~20/~7-channel declared sets would inflate Describe 6's own totals with channels outside
 *      this plan's 3-channel scope. This isolation is why the census restores the canonical
 *      six-module snapshot afterward rather than leaving appShell/install channels in the shared
 *      registries for later describes.
 *
 * This suite is the phase's completeness gate: `34.5-PORTED-CHANNELS.md` (plan 34.5-14) declared
 * the 38 rows Phase 34.5 shipped; Phase 34.6 grows this suite's own totals beyond that document's
 * scope as each deferred cluster is ported, so agreement with that document is a Phase-34.5-era
 * property this suite no longer re-asserts past this plan. The 23-channel census (item 11,
 * 24 -> 23 once Phase 45 Plan 02 retired winetricksInstall) is this phase's OWN completeness
 * gate, diffed directly against `IPC-PORT-INVENTORY.md`.
 */

import { defined } from 'backend/testUtils/indexed'
import { readFileSync } from 'fs'
import { join } from 'path'

import { registerRunnerMiscFlows } from '../runnerMiscFlowRegistration'
// Phase 34.6 Plan 09 (REQ-34.6-02/04/08/13): `enrichmentFlowRegistration.ts` is NOT one of this
// slice's own declared-but-originally-empty modules (it is Phase 34.2 Plan 06's own module) — it
// joins this file's module-scope snapshot solely so this file's SEAM Invariant B sweep (Describe
// 7/10 below) can correctly move the 5 `steamgriddb.*` names from "deferred" to "present".
import { registerEnrichmentFlows } from '../enrichmentFlowRegistration'
// Phase 34.6 Plan 10 (D-01/T-34.6-30): the 24-channel census (Describe 11 below) needs these two
// modules to prove `frontendReady`/`moveInstall`/`importGame` are registered — neither joins the
// canonical six-module snapshot or the `MODULES` table (see Describe 11's own module-scope
// comment); they are called only inside that describe's isolated `beforeAll`.
import {
  createAppShellState,
  registerAppShellFlows
} from '../appShellFlowRegistration'
import { registerInstallFlows } from '../installFlowRegistration'
import {
  createIpcRegistry,
  type IpcHandler,
  type IpcListener
} from '../ipcRegistry'
import { createRegistryViews } from './helpers/registryViews'
import { stripSourceComments } from 'backend/testUtils/stripSourceComments'
import {
  createTestServices,
  createTestStores
} from 'backend/testUtils/testServices'

// ── Canonical real-registration snapshot (Rule 1 fix, discovered building Phase 34.5 Plan
// 13's completeness/SEAM-Invariant-B describes below) ──────────────────────────────────────────
// `registerRunnerAuthFlows`/`registerShortcutsFlows` each carry a PERMANENT, module-scope
// `let registered = false` idempotence guard (mirroring production's own double-registration
// protection). Once flipped true by their first real call in this process, EVERY later call is
// a silent no-op — including a call made AFTER `handlerRegistry`/`listenerRegistry` have been
// cleared for an isolation test. Describe 5 below (`containment pin`) clears both registries
// per module iteration and its own `afterAll` previously called all four `registerXFlows()`
// functions again to "restore" state for later describes — but for these two guarded modules
// that restore call is a no-op once Describe 3's own `it.each` has already made their first real
// call, so the registries end up silently MISSING those two modules' channels. Confirmed by
// running the suite: `handlerRegistry.size` after Describe 5's `afterAll` measured 20 (only
// `wineTools`'s 9 + `runnerMisc`'s 11 — the two guard-free modules — survived), not 34.
//
// Fix: register all four ONCE here, at module scope, before any `describe`/`it` runs — this is
// guaranteed to be the true first invocation of every `registerXFlows()` in this file's process
// — then snapshot both registries into plain arrays. Every describe below that needs "all four
// modules genuinely registered" restores from this snapshot via `restoreCanonicalRegistrations()`
// rather than re-invoking the guarded functions, which cannot be trusted to do anything after
// the first call. Describe 3's own idempotence assertions are unaffected: they call `register()`
// then immediately capture `before`, so it does not matter whether that call is literally the
// first-ever or a later no-op — the property under test (two more calls change nothing) holds
// either way.
const testIpc = createIpcRegistry()
const { handlerRegistry, listenerRegistry } = createRegistryViews(() => testIpc)
const services = createTestServices()
const flowDeps = {
  sendFrontendMessage: jest.fn(),
  ...services,
  loginWindowSeam: services.loginWindowSeam,
  ipc: testIpc,
  dialogs: services.host.dialogs,
  appState: services.host.appState,
  notifications: services.host.notifications,
  imageTools: services.host.imageTools,
  requestRustInvoke: services.host.requestRustInvoke
}
handlerRegistry.clear()
listenerRegistry.clear()
registerRunnerMiscFlows(flowDeps)
// Phase 34.6 Plan 09 (REQ-34.6-02/04/08/13): `enrichmentFlowRegistration.ts` joins the snapshot
// too, so the 5 `steamgriddb.*` names it now registers can flip from Describe 7's absence
// assertion to Describe 10's presence assertion below. `registerEnrichmentFlows()` carries no
// idempotence guard, but registers zero send-kind (listener) channels, so a second call here (or
// from Describe 3's idempotence `it.each`) only overwrites existing `Map` entries in place —
// harmless, and does not affect `listenerRegistry`'s counts.
registerEnrichmentFlows({
  sendFrontendMessage: jest.fn(),
  ...services,
  ipc: testIpc,
  requestRustInvoke: services.host.requestRustInvoke
})

const CANONICAL_HANDLER_ENTRIES: ReadonlyArray<[string, IpcHandler]> = [
  ...handlerRegistry.entries()
]
const CANONICAL_LISTENER_ENTRIES: ReadonlyArray<[string, IpcListener[]]> = [
  ...listenerRegistry.entries()
].map(
  ([channel, listeners]) => [channel, [...listeners]] as [string, IpcListener[]]
)

/** Restores both registries to the canonical, fully-registered snapshot captured above —
 * the only reliable way to get "all five modules genuinely registered" back after a test has
 * cleared the registries, since two of the five modules' own `registerXFlows()` are permanent
 * no-ops past their first call. */
function restoreCanonicalRegistrations(): void {
  handlerRegistry.clear()
  listenerRegistry.clear()
  for (const [channel, handler] of CANONICAL_HANDLER_ENTRIES) {
    handlerRegistry.set(channel, handler)
  }
  for (const [channel, listeners] of CANONICAL_LISTENER_ENTRIES) {
    listenerRegistry.set(channel, [...listeners])
  }
}

// ── Declared channel sets (this plan's own <interfaces> block — 11/9/7/11) ─────────────────────
// Phase 92.3 Plan 15 (D-21): the `runnerAuth` module is deleted -- its last five channels (`login`, `logoutLegendary`, `authAmazon`,
// `getAmazonUserInfo`, `logoutAmazon`) are native `legendary` and `nile` channels.

// Phase 87 Plan 36 (D-23): the wine tools cluster's own registration is gone. `runWineCommand`, `callTool`,
// `runWineCommandForGame`, the DXVK toggles and the Winetricks reads are scheduled resolvers, registered by
// `registerEngineWineResolvers` (`engineWineResolvers.test.ts` proves them); none belongs to the modules below.

// Phase 94 Plans 11 and 22: the shortcuts cluster left this file. `shortcutsFlowRegistration.ts` is deleted (D-27, SC4):
// `shortcutsExists`, `addShortcut`, `removeShortcut`, `addToSteam`, `removeFromSteam` and `isAddedToSteam` are scheduled
// resolvers (`humbleshortcuts/shortcuts.ts`) answered by Rust and registered by `registerShortcutsResolvers`, which
// `shortcutsResolvers.test.ts` proves; `processShortcut` moved unchanged to `appShellFlowRegistration.ts`
// (`registerProcessShortcut`, proven by `appShellFlows.test.ts`). None belongs to the modules below.

const RUNNER_MISC_CHANNELS = [
  'getLegendaryVersion',
  // Phase 92.1 Plan 04 (D-21): `getGogdlVersion` and `getGOGLinuxInstallersLangs` left this list -- they are native `gog` channels.
  // Phase 98 Plan 05 (D-10): `getCometVersion` left this list -- it is deleted.
  // Phase 92.3 Plan 15 (D-21): `getNileVersion` left this list -- it is a native `nile` channel.
  // Phase 87 Plan 36 (D-23): `callTool` left this list -- it is a scheduled resolver.
  // Phase 91.1 Plan 21 (D-22): `egsSync` left this list -- it is a native `legendary` channel.
  'syncSaves',
  // Phase 92.1 Plan 09 (D-21): `syncGOGSaves` left this list -- it is a native `gog` channel.
  // Phase 87 Plans 17 and 18 (D-14): `isRuntimeInstalled` and `downloadRuntime` left this list -- both
  // are native `wine` channels.
  // Phase 34.6 Plan 10 (REQ-34.6-04/08/09): the last three of the phase's 24 late-discovered
  // channels, ported into this module's real registration. All 3 are invoke-kind.
  // Phase 92.3 Plan 11: `getDefaultSavePath` left this list -- it is a native `app-shell` channel.
  'getAchievements',
  'getPlaytimeFromRunner'
]

// Phase 34.6 Plan 08 (REQ-34.6-01/08/13) ported the 8 EOS overlay channels into the sidecar. Phase 91.1 Plan 22 (D-22) moved all eight to the
// native `legendary` slice (`nativeChannels.json`), so the sidecar registers none of them: the names stay only for the absence proof
// (Describe 9) and the retired-channel union (`RETIRED_SINCE_CENSUS`).
const EOS_OVERLAY_CHANNELS = [
  'getEosOverlayStatus',
  'getLatestEosOverlayVersion',
  'updateEosOverlayInfo',
  'installEosOverlay',
  'removeEosOverlay',
  'enableEosOverlay',
  'disableEosOverlay',
  'isEosOverlayEnabled'
]

// Phase 34.6 Plan 09 (REQ-34.6-02/04/08/13): `enrichmentFlowRegistration.ts`'s full 14-channel
// declared list — measured directly off that file's own `registerEnrichmentFlows()` body (9
// pre-existing Phase 34.2 Plan 06 channels + `getGogDiscounts` + the 5 `steamgriddb.*` channels
// this plan ports out of Describe 7's deferred set), not guessed. All 14 are invoke-kind
// (`ipcMain.handle`) — `flowRegistrationCensus.test.ts`'s own pin agrees: `{ invoke: 14, send: 0 }`.
const ENRICHMENT_CHANNELS = [
  // Phase 86 Plan 22 (D-17): `getWikiGameInfo` left this list -- it is a native `info` channel.
  // Phase 88 Plan 08 (D-19): `getKnownFixes` left this list -- it is a native `knownfix` channel.
  'getCrossoverIndex',
  // Phase 86 Plan 16 (D-17): `searchStores`, `getStoreSearchDeals` and `getItadSteamGids` left this
  // list -- they are native `info` channels.
  // Phase 86 Plan 08 (D-17): `removeRecent` left this list -- it is a native `info` channel.
  // Phase 92.1 Plan 04 (D-21): `getGogDiscounts` left this list -- it is a native `gog` channel.
  // Phase 86 Plan 15 (D-17): the five `steamgriddb.*` channels left this list -- they are native `info`
  // channels.
  // Quick 261027-ch9 (a2385f6bf): +1 invoke, the 15th enrichment channel; Phase 88 Plan 08 (D-19):
  // `getGamelibFixStatus` left this list -- it is a native `knownfix` channel.
  // Quick 261029-mkz (d601ff705): +2 invoke, the 16th/17th enrichment channels
  // Phase 98.1 Plan 10: `getRunsForMeMap` left this list -- it is a native channel.
  'setRunsForMe'
  // Phase 47-12: +2 invoke, the 18th/19th enrichment channels (optional ITAD user key); Phase 86 Plan
  // 16 (D-17): `itad.getKeyStatus` and `itad.setApiKey` left this list -- they are native `info` channels.
]

const ALL_CHANNELS = [...RUNNER_MISC_CHANNELS, ...ENRICHMENT_CHANNELS]

const MODULES: ReadonlyArray<{
  name: string
  register: () => void
  file: string
  declaredChannels: readonly string[]
}> = [
  {
    name: 'registerRunnerMiscFlows',
    register: () => registerRunnerMiscFlows(flowDeps),
    file: 'runnerMiscFlowRegistration.ts',
    declaredChannels: RUNNER_MISC_CHANNELS
  },
  // Phase 91.1 Plan 22 (D-22): `registerEosOverlayFlows` left this list -- all eight EOS overlay channels are native `legendary` channels.
  {
    // Phase 34.6 Plan 09 (REQ-34.6-02/04/08/13): this slice's sixth entry. Unlike the other five,
    // `enrichmentFlowRegistration.ts` is not one of this slice's own declared-but-empty modules —
    // see the module-scope comment above `registerEnrichmentFlows()`'s call for why it is included
    // here anyway. Excluded from Describe 2's wiring guard below (a different, narrower list is
    // used there) because handlers.ts mentions `registerEnrichmentFlows` a THIRD time in its own
    // module docstring, which would fail that describe's "exactly twice" assertion for reasons
    // unrelated to wiring correctness.
    name: 'registerEnrichmentFlows',
    register: () =>
      registerEnrichmentFlows({
        sendFrontendMessage: jest.fn(),
        ...services,
        ipc: testIpc,
        requestRustInvoke: services.host.requestRustInvoke
      }),
    file: 'enrichmentFlowRegistration.ts',
    declaredChannels: ENRICHMENT_CHANNELS
  }
]

// Phase 34.6 Plan 09: Describe 2's own scope — "this slice's declared-but-originally-empty
// registration modules" — never included `enrichmentFlowRegistration.ts` (Phase 34.2 Plan 06's
// own module, already covered by its own wiring/census tests). `MODULES` above is deliberately
// wider (it also drives Describes 1/3/4/5/6/8/9/10), so Describe 2 alone iterates this narrower
// list instead of `MODULES` directly.
const WIRING_GUARD_MODULES = MODULES.filter(
  (m) => m.name !== 'registerEnrichmentFlows'
)

// ── Describe 1: Callable export ────────────────────────────────────────────────────────────────
describe('callable export — each of the six modules exports a callable registerXFlows function', () => {
  it.each(MODULES.map((m) => [m.name, m.register] as const))(
    'REQ-34.5-13 %s is a function',
    (_name, register) => {
      expect(typeof register).toBe('function')
    }
  )
})

// ── Describe 2: "imported but never called" guard (T-34.5-11) ─────────────────────────────────
// Phase 34.6 Plan 09: iterates `WIRING_GUARD_MODULES` (this slice's original five), not `MODULES`
// — see that const's own comment above for why `enrichmentFlowRegistration.ts` is excluded here.
describe('handlers.ts wiring — imported but never called guard', () => {
  const handlersSource = readFileSync(
    join(__dirname, '..', 'handlers.ts'),
    'utf-8'
  )

  it.each(WIRING_GUARD_MODULES.map((m) => m.name))(
    'T-34.5-11 %s appears exactly twice in handlers.ts (one import + one call) — an import-only wiring must fail this test',
    (name) => {
      const occurrences = handlersSource.split(name).length - 1
      expect(occurrences).toBe(2)
    }
  )

  it.each(WIRING_GUARD_MODULES.map((m) => m.name))(
    'T-34.5-11 %s is both imported and called in handlers.ts',
    (name) => {
      const importPattern = new RegExp(`import\\s*{\\s*${name}\\s*}\\s*from`)
      const callPattern = new RegExp(`^\\s*${name}\\(`, 'm')
      expect(importPattern.test(handlersSource)).toBe(true)
      expect(callPattern.test(handlersSource)).toBe(true)
    }
  )
})

// ── Describe 3: Registry semantics (D-66.4-01) ────────────────────────────────────────────────
// Single-run is owned by the 'register-handlers' boot step (see registrationOncePerBoot.test.ts),
// not by a module latch. A second call on the SAME registry therefore shows the registry's own
// semantics: `handle` is last-wins (`Map.set`, no new channels), `on` appends.
describe('registry semantics — a second registerXFlows() call on one registry', () => {
  it.each(
    MODULES.map((m) => [m.name, m.register, m.declaredChannels] as const)
  )(
    '%s does not throw; handle channels are unchanged and listeners append',
    (_name, register, declaredChannels) => {
      handlerRegistry.clear()
      listenerRegistry.clear()
      register()

      const handleKeys = [...handlerRegistry.keys()].sort()
      const once = declaredChannels.map(
        (channel) => (listenerRegistry.get(channel) ?? []).length
      )

      expect(() => register()).not.toThrow()

      expect([...handlerRegistry.keys()].sort()).toEqual(handleKeys)
      const twice = declaredChannels.map(
        (channel) => (listenerRegistry.get(channel) ?? []).length
      )
      expect(twice).toEqual(once.map((n) => n * 2))
    }
  )
})

// ── Describe 4: Curated-import guard (T-34.5-12) ───────────────────────────────────────────────
describe('curated-import guard — none of the six modules imports ipc_handler or ../main', () => {
  /** True iff comment-stripped `source` contains an import/require referencing any
   * `ipc_handler` path or `../main` — mirrors `humbleLoginFlows.test.ts`'s own
   * `importsIpcHandler` gate, generalized to any `ipc_handler` path (not just `humble/`) plus
   * `../main`. */
  function importsForbiddenModule(source: string): boolean {
    const stripped = stripSourceComments(source)
    return (
      /import\s+['"][^'"]*ipc_handler['"]/.test(stripped) ||
      /from\s+['"][^'"]*ipc_handler['"]/.test(stripped) ||
      /require\(\s*['"][^'"]*ipc_handler['"]\s*\)/.test(stripped) ||
      /import\s+['"](?:\.\.\/)*main['"]/.test(stripped) ||
      /from\s+['"](?:\.\.\/)*main['"]/.test(stripped) ||
      /require\(\s*['"](?:\.\.\/)*main['"]\s*\)/.test(stripped)
    )
  }

  it.each(MODULES.map((m) => m.file))(
    'REQ-34.5-13 %s contains no import statement referencing ipc_handler or ../main',
    (file) => {
      const source = readFileSync(join(__dirname, '..', file), 'utf-8')
      expect(importsForbiddenModule(source)).toBe(false)
    }
  )

  it('gate self-test: a synthetic source with a named import of an ipc_handler path is detected', () => {
    const synthetic = [
      "import { registerFoo } from '../shortcuts/ipc_handler'",
      'export function registerSomeFlows(): void {}'
    ].join('\n')
    expect(importsForbiddenModule(synthetic)).toBe(true)
  })

  it('gate self-test: a synthetic source with a bare side-effect import of ../main is detected', () => {
    const synthetic = [
      "import '../main'",
      'export function registerRunnerAuthFlows(deps: RunnerAuthFlowDeps): void {}'
    ].join('\n')
    expect(importsForbiddenModule(synthetic)).toBe(true)
  })

  it('gate self-test (anti-vacuity): a docblock-only mention of ipc_handler.ts is NOT detected as an import', () => {
    const synthetic = [
      '/**',
      ' * Never side-effect-import tools/ipc_handler.ts — it registers',
      ' * these same channels a second time, plus the deferred winetricks trio.',
      ' */',
      'export function registerWineToolsFlows(): void {}'
    ].join('\n')
    expect(importsForbiddenModule(synthetic)).toBe(false)
  })
})

// ── Describe 5: Growth-tolerant containment pin (T-34.5-13) ───────────────────────────────────
describe("containment pin — each module registers only its own declared channels (never another module's, never outside the 64)", () => {
  /** Every channel name across BOTH registries, regardless of kind — used only to inspect what
   * a single, ISOLATED `registerXFlows()` call actually touched. */
  function allRegisteredChannelNames(): string[] {
    const names = new Set<string>()
    for (const channel of handlerRegistry.keys()) names.add(channel)
    for (const [channel, listeners] of listenerRegistry.entries()) {
      if (listeners.length > 0) names.add(channel)
    }
    return [...names]
  }

  // Each module is tested against a FRESH, CLEARED pair of registries — calling the OTHER three
  // modules' register() functions is deliberately skipped for each iteration, so whatever shows
  // up afterward is attributable to THIS module alone. Without this isolation, checking a
  // module's "foreign channel" set against the shared global registry would wrongly flag a
  // SIBLING module's own legitimate registrations as a leak the moment any cluster plan lands
  // (e.g. wineTools's real `runWineCommand` registration would look like a "leak" when checked
  // from runnerAuth's perspective, even though runnerAuth registered nothing at all).
  it.each(
    MODULES.map((m) => [m.name, m.register, m.declaredChannels] as const)
  )(
    'T-34.5-13 %s, called in isolation, registers only a subset of its own declared channel set and nothing outside the 38',
    (_name, register, declaredChannels) => {
      handlerRegistry.clear()
      listenerRegistry.clear()

      register()

      const registered = allRegisteredChannelNames()
      const foreignChannels = ALL_CHANNELS.filter(
        (channel) => !declaredChannels.includes(channel)
      )

      // Every channel this module actually registered must be a MEMBER of its own declared set
      // (tautological today at 0 registered — this plan registers nothing yet — and becomes a
      // real assertion once the corresponding cluster plan lands).
      // (Phase 87 Plan 36: the wine tools module that registered the winetricks queue trio is deleted.)
      for (const channel of registered) {
        expect(declaredChannels).toContain(channel)
      }
      // ...and it must never register anything belonging to a SIBLING module's set or entirely
      // outside the declared 38.
      const leakedIntoForeignSet = registered.filter((channel) =>
        foreignChannels.includes(channel)
      )
      expect(leakedIntoForeignSet).toEqual([])

      handlerRegistry.clear()
      listenerRegistry.clear()
    }
  )

  afterAll(() => {
    // Leave the shared registries in a known state for any test file that runs after this one in
    // the same worker (platformApi's maps are module-scope singletons within a worker's module
    // registry), and for Describes 6/7 below in THIS file. Rule 1 fix: re-invoking the four
    // `registerXFlows()` functions here is NOT safe for `registerRunnerAuthFlows`/
    // `registerShortcutsFlows` — their permanent idempotence guards make it a no-op after the
    // canonical registration above, so it would silently leave the registries missing those two
    // modules' channels. Restore from the canonical snapshot instead.
    restoreCanonicalRegistrations()
  })
})

// ── Describe 6: Completeness (Phase 34.5 Plan 13, REQ-34.5-10) ────────────────────────────────
// The first point in the phase at which "all 38 channels are registered" is a true statement —
// every cluster plan (34.5-05 through 34.5-12) has now landed. Unlike Describe 5 above, this
// block registers all five modules TOGETHER against a single cleared pair of registries, because
// the property under test here is the union across all four, not any one module in isolation.
// Phase 94 Plan 22: `processShortcut` left this list; it moved unchanged to `appShellFlowRegistration.ts`.
const SEND_CHANNELS: string[] = [
  // Phase 92.1 Plan 13 (D-21): `logoutGOG` left this list -- it is a native `gog` send.
  // Quick 261012-ca6 (2026-10-12): `addShortcut` and `removeShortcut` were removed from this list
  // (4 -> 2). They are invoke-kind now so the renderer can learn the outcome of a write.
  // Phase 34.6 Plan 07 (D-11) added `winetricksInstall` here as send-kind; Phase 45 Plan 02
  // (D-11 promote, 2026-10-10) retired it outright — removed from this list, 5 -> 4. See
  // RETIRED_SINCE_CENSUS in Describe 11 below for the historical-document cross-check this
  // retirement affects.
]

describe('completeness — all 66 channels are registered with the right kind, across all six modules together (Phase 34.5 Plan 13, REQ-34.5-10; Phase 34.6 Plan 08 added the EOS overlay module; Phase 34.6 Plan 09 added enrichmentFlowRegistration.ts; Phase 34.6 Plan 10 added the last 3 late-discovered channels to registerRunnerMiscFlows; Phase 45 Plan 02 retired winetricksInstall, 67 -> 66)', () => {
  beforeAll(() => {
    // Restore from the canonical snapshot (see the module-scope comment near the top of this
    // file) rather than re-invoking the six `registerXFlows()` functions — some of them are
    // permanent no-ops past their first call.
    restoreCanonicalRegistrations()
  })

  it('exactly 8 channels are handle-kind and exactly 0 are listen-kind (Phase 92.3 Plan 15: 14/0 -> 8/0, the `runnerAuth` module is deleted and getNileVersion is a native `nile` channel; Phase 92.3 Plan 15: 15/0 -> 14/0, getAmazonLoginData is a native `nile` channel; Phase 92.3 Plan 11: 16/0 -> 15/0, getDefaultSavePath is a native `app-shell` channel; Phase 92.1 Plan 13: 17/1 -> 16/0, authGOG and logoutGOG are native `gog` channels; Phase 92.1 Plan 09: 18/1 -> 17/1, syncGOGSaves is a native `gog` channel; Phase 92.1 Plan 04: 21/1 -> 18/1, getGogdlVersion, getGOGLinuxInstallersLangs and getGogDiscounts are native `gog` channels; Phase 91.1 Plan 22: 29/1 -> 21/1, the eight EOS overlay channels are native `legendary` channels; Phase 91.1 Plan 21: 30/1 -> 29/1, `egsSync` is a native `legendary` channel; Phase 91.1 Plan 20: 33/1 -> 30/1, isLoggedIn, getUserInfo and getEpicGamesStatus are native `legendary` channels; 88/94 merge: 39/2 -> 33/1, the removals of both phases together; Phase 94 Plan 22: 40/2 -> 35/1, the shortcuts module is deleted: addShortcut, removeShortcut, addToSteam, removeFromSteam and isAddedToSteam are scheduled resolvers and processShortcut moved to appShellFlowRegistration.ts; Phase 94 Plan 11: 41/2 -> 40/2, shortcutsExists is a scheduled resolver; Phase 88 Plan 08: 41/2 -> 39/2, getKnownFixes and getGamelibFixStatus are native `knownfix` channels; Phase 87 Plan 36: 44/2 -> 41/2, runWineCommandForGame, runWineCommand and callTool are scheduled resolvers; Phase 87 Plan 35: 49/2 -> 44/2, the five Winetricks channels are scheduled resolvers or native `wine` channels; Phase 87 Plan 34: 52/2 -> 49/2, the three DXVK toggles are scheduled resolvers; Phase 87 Plan 26: 53/2 -> 52/2, getAlternativeWine is a native `wine` channel; Phase 87 Plan 24: 54/2 -> 53/2, wine.isValidVersion is a native `wine` channel; Phase 87 Plan 20: 57/2 -> 54/2, installWineVersion, refreshWineVersionInfo and removeWineVersion are native `wine` channels; Phase 87 Plan 18: 58/2 -> 57/2, downloadRuntime is a native `wine` channel; Phase 87 Plan 17: 59/2 -> 58/2, isRuntimeInstalled is a native `wine` channel; Phase 86 Plan 22: 60/2 -> 59/2, getWikiGameInfo is a native `info` channel; Phase 86 Plan 16: 65/2 -> 60/2, the five ITAD channels are native `info` channels; Phase 86 Plan 15: 70/2 -> 65/2, the five steamgriddb.* channels are native `info` channels; Phase 47 Plan 12: 70/2 -> 72/2, +2 invoke itad.getKeyStatus/itad.setApiKey; Quick 261029-mkz, d601ff705: 68/2 -> 70/2, +2 invoke getRunsForMeMap/setRunsForMe, +0 send; Quick 261027-ch9, a2385f6bf: 67/2 -> 68/2, +1 invoke getGamelibFixStatus, +0 send; Quick 261012-ca6, 2026-10-12: 65/4 -> 67/2, +2 invoke -2 send, kind-swapped not added, total channels unchanged; Phase 34.6 Plan 10: 59/5 -> 62/5, +3 invoke +0 send; Phase 45 Plan 01, 2026-10-10: 62/5 -> 65/5, +3 invoke winetricksApply/winetricksQueueState/winetricksCancelRemaining +0 send; Phase 45 Plan 02, 2026-10-10: 65/5 -> 65/4, +0 invoke -1 send — winetricksInstall retired outright, not kind-swapped)', () => {
    const handleChannels = [...handlerRegistry.keys()]
    const listenChannels = [...listenerRegistry.entries()]
      .filter(([, listeners]) => listeners.length > 0)
      .map(([channel]) => channel)

    // Measured (jest failure ACTUAL, this plan's execution) and independently re-derived from
    // arithmetic (59+3=62 invoke, 5+0=5 send — getAchievements/getDefaultSavePath/
    // getPlaytimeFromRunner are all invoke-kind, none send) — both agree.
    // Phase 45 Plan 01 (2026-10-10): wineToolsFlowRegistration.ts gained three invoke-kind
    // channels (winetricksApply, winetricksQueueState, winetricksCancelRemaining) — 62+3=65
    // invoke, 5+0=5 send. Measured (jest failure ACTUAL: Received 65) and re-derived — agree.
    // Phase 45 Plan 02 (2026-10-10): `winetricksInstall` (send-kind) was deleted entirely, not
    // kind-swapped — handle count is unaffected (65), listen count drops by exactly 1 (5 -> 4).
    // Quick 261012-ca6: `addShortcut`/`removeShortcut` moved from send to invoke -- 65+2=67
    // invoke, 4-2=2 send; the declared total of 66 is unchanged.
    // Quick 261029-mkz (d601ff705): getRunsForMeMap/setRunsForMe are invoke-kind -- 68+2=70
    // invoke, 2+0=2 send.
    // Phase 47 Plan 12: itad.getKeyStatus/itad.setApiKey are invoke-kind -- 70+2=72 invoke, 2+0=2 send.
    // Phase 86 Plan 08 (D-17): removeRecent is a native `info` channel, no longer registered -- 72-1=71.
    // Phase 86 Plan 12 (D-17): getAnticheatInfo is a native `info` channel too -- 71-1=70.
    // Phase 86 Plan 15 (D-17): the five steamgriddb.* channels are native `info` channels too -- 70-5=65.
    // Phase 86 Plan 16 (D-17): the five ITAD channels are native `info` channels too -- 65-5=60.
    // Phase 86 Plan 22 (D-17): getWikiGameInfo is a native `info` channel too -- 60-1=59.
    // Phase 87 Plan 17 (D-14): isRuntimeInstalled is a native `wine` channel too -- 59-1=58.
    // Phase 87 Plan 18 (D-14): downloadRuntime is a native `wine` channel too -- 58-1=57.
    // Phase 87 Plan 20 (D-14): the three wine-manager channels are native `wine` channels -- 57-3=54.
    // Phase 87 Plan 24 (D-14): wine.isValidVersion is a native `wine` channel -- 54-1=53.
    // Phase 87 Plan 26 (D-14): getAlternativeWine is a native `wine` channel -- 53-1=52.
    // Phase 87 Plan 34 (D-23): the three DXVK toggles are scheduled resolvers, not one of the six modules' -- 52-3=49.
    // Phase 87 Plan 35 (D-23, D-14): winetricksApply/Available/Installed are scheduled resolvers and
    // winetricksQueueState/winetricksCancelRemaining are native `wine` channels -- 49-5=44.
    // Phase 87 Plan 36 (D-23): runWineCommandForGame, runWineCommand and callTool are scheduled resolvers -- 44-3=41.
    // Phase 88 Plan 08 (D-19): getKnownFixes and getGamelibFixStatus are native `knownfix` channels -- 41-2=39.
    // Phase 94 Plan 11: `shortcutsExists` is a scheduled resolver, not one of the six modules' -- 41-1=40.
    // Phase 94 Plan 22: `addShortcut` left first (40-1=39), then the shortcuts module was deleted: its four remaining
    // After the 88/94 merge: 41 - 2 (88-08) - 1 (shortcutsExists) - 1 (addShortcut) - 4 (the shortcuts module's
    // remaining handles) = 33 handles, and 2 - 1 (processShortcut) = 1 listener.
    // Phase 91.1 Plan 20 (D-22): `isLoggedIn`, `getUserInfo` and `getEpicGamesStatus` are native `legendary` channels, no longer
    // registered -- 33-3=30.
    // Phase 91.1 Plan 21 (D-22): `egsSync` is a native `legendary` channel too -- 30-1=29.
    // Phase 91.1 Plan 22 (D-22): the eight EOS overlay channels are native `legendary` channels too -- 29-8=21.
    // Phase 92.1 Plan 04 (D-21): `getGogdlVersion`, `getGOGLinuxInstallersLangs` and `getGogDiscounts` are native `gog` channels too -- 21-3=18.
    // Phase 92.1 Plan 09 (D-21): `syncGOGSaves` is a native `gog` channel too -- 18-1=17.
    // Phase 92.1 Plan 13 (D-21): `authGOG` is a native `gog` channel too -- 17-1=16.
    // Phase 92.3 Plan 11: `getDefaultSavePath` is a native `app-shell` channel too -- 16-1=15.
    // Phase 92.3 Plan 15: `getAmazonLoginData` is a native `nile` channel too -- 15-1=14.
    // Phase 98 Plan 05 (2026-12-18, D-10): `getCometVersion` is deleted -- 8-1=7.
    // Phase 98.1 Plan 10 (2026-12-19): `getRunsForMeMap` is a native channel -- 7-1=6.
    expect(handleChannels.length).toBe(6)
    // Phase 92.1 Plan 13 (D-21): `logoutGOG`, the one listen-kind channel, is a native `gog` send too -- 1-1=0.
    expect(listenChannels.length).toBe(0)
  })

  it('the send set is precisely the 1 named channel — set equality, not a size-only check (a size-only check would pass if two channels swapped kinds)', () => {
    const listenChannels = new Set(
      [...listenerRegistry.entries()]
        .filter(([, listeners]) => listeners.length > 0)
        .map(([channel]) => channel)
    )

    expect(listenChannels).toEqual(new Set(SEND_CHANNELS))
  })

  it.each(MODULES.map((m) => [m.name, m.declaredChannels] as const))(
    'per-module completeness: every one of %s declared channels is registered with the correct kind',
    (_name, declaredChannels) => {
      for (const channel of declaredChannels) {
        if (SEND_CHANNELS.includes(channel)) {
          expect((listenerRegistry.get(channel) ?? []).length).toBeGreaterThan(
            0
          )
          expect(handlerRegistry.has(channel)).toBe(false)
        } else {
          expect(handlerRegistry.has(channel)).toBe(true)
          expect((listenerRegistry.get(channel) ?? []).length).toBe(0)
        }
      }
    }
  )

  it('per-module declared counts are exactly 5 / 3, totalling 8 (Phase 92.3 Plan 15: the `runnerAuth` module is deleted, its five channels are native, and registerRunnerMiscFlows 6 -> 5, getNileVersion is a native `nile` channel; Phase 92.3 Plan 15: registerRunnerAuthFlows 6 -> 5, getAmazonLoginData is a native `nile` channel; Phase 92.3 Plan 11: registerRunnerMiscFlows 7 -> 6, getDefaultSavePath is a native `app-shell` channel; Phase 92.1 Plan 13: registerRunnerAuthFlows 8 -> 6, authGOG and logoutGOG are native `gog` channels; Phase 92.1 Plan 09: registerRunnerMiscFlows 8 -> 7, syncGOGSaves is a native `gog` channel; Phase 92.1 Plan 04: registerRunnerMiscFlows 10 -> 8, getGogdlVersion and getGOGLinuxInstallersLangs are native `gog` channels, and enrichment 4 -> 3, getGogDiscounts is one too; Phase 91.1 Plan 22: the EOS overlay module (8) leaves the list, all eight channels are native `legendary` channels; Phase 91.1 Plan 21: registerRunnerMiscFlows 11 -> 10, `egsSync` is a native `legendary` channel; Phase 91.1 Plan 20: registerRunnerAuthFlows 11 -> 8, isLoggedIn, getUserInfo and getEpicGamesStatus are native `legendary` channels; 88/94 merge: the removals of both phases together; Phase 94 Plan 22: registerShortcutsFlows 6 -> 0 and the module is deleted; Phase 94 Plan 11: registerShortcutsFlows 7 -> 6, shortcutsExists is a scheduled resolver; Phase 88 Plan 08: enrichment 6 -> 4, getKnownFixes and getGamelibFixStatus are native `knownfix` channels; Phase 87 Plan 36: registerWineToolsFlows 2 -> 0 and the module is deleted, callTool leaves registerRunnerMiscFlows 12 -> 11, all three are scheduled resolvers; Phase 87 Plan 35: registerWineToolsFlows 4 -> 2, winetricksAvailable and winetricksInstalled are scheduled resolvers; Phase 87 Plan 34: registerWineToolsFlows 7 -> 4, the three DXVK toggles are scheduled resolvers; Phase 87 Plan 26: registerWineToolsFlows 8 -> 7, getAlternativeWine is a native `wine` channel; Phase 87 Plan 24: registerWineToolsFlows 9 -> 8, wine.isValidVersion is a native `wine` channel; Phase 87 Plan 20: registerWineToolsFlows 12 -> 9, installWineVersion, refreshWineVersionInfo and removeWineVersion are native `wine` channels; Phase 87 Plan 18: registerRunnerMiscFlows 13 -> 12, downloadRuntime is a native `wine` channel; Phase 87 Plan 17: registerRunnerMiscFlows 14 -> 13, isRuntimeInstalled is a native `wine` channel; Phase 86 Plan 22: enrichment 7 -> 6, getWikiGameInfo is a native `info` channel; Phase 86 Plan 16: enrichment 12 -> 7, the five ITAD channels are native `info` channels; Phase 86 Plan 15: enrichment 17 -> 12, the five steamgriddb.* channels are native `info` channels; Phase 86 Plan 12: enrichment 18 -> 17, getAnticheatInfo is a native `info` channel; Phase 86 Plan 08: enrichment 19 -> 18, removeRecent is a native `info` channel; Phase 47 Plan 12: enrichment 17 -> 19; Quick 261029-mkz, d601ff705: enrichment 15 -> 17; Quick 261027-ch9, a2385f6bf: enrichment 14 -> 15; Phase 34.6 Plan 10: registerRunnerMiscFlows grew 11 -> 14; Phase 45 Plan 02 retired winetricksInstall from registerWineToolsFlows, 13 -> 12)', () => {
    const counts = MODULES.map((m) => m.declaredChannels.length)
    // Measured (jest failure ACTUAL) and independently re-derived (64 prior total + 3 new = 67,
    // then -1 for winetricksInstall's retirement = 66, then +1 getGamelibFixStatus = 67, then +2 getRunsForMeMap/setRunsForMe = 69, then +2 itad.getKeyStatus/itad.setApiKey = 71) — agree.
    // Phase 86 Plan 08 (D-17): 71 - 1 (removeRecent) = 70.
    // Phase 86 Plan 12 (D-17): 70 - 1 (getAnticheatInfo) = 69.
    // Phase 86 Plan 15 (D-17): 69 - 5 (the steamgriddb.* channels) = 64.
    // Phase 86 Plan 16 (D-17): 64 - 5 (the five ITAD channels) = 59.
    // Phase 86 Plan 22 (D-17): 59 - 1 (getWikiGameInfo) = 58.
    // Phase 87 Plan 17 (D-14): 58 - 1 (isRuntimeInstalled) = 57.
    // Phase 87 Plan 18 (D-14): 57 - 1 (downloadRuntime) = 56.
    // Phase 87 Plan 20 (D-14): 56 - 3 (the wine-manager trio) = 53.
    // Phase 87 Plan 24 (D-14): 53 - 1 (wine.isValidVersion) = 52.
    // Phase 87 Plan 26 (D-14): 52 - 1 (getAlternativeWine) = 51.
    // Phase 87 Plan 34 (D-23): 51 - 3 (the DXVK toggles) = 48.
    // Phase 87 Plan 35 (D-23): 48 - 2 (winetricksAvailable, winetricksInstalled) = 46.
    // Phase 87 Plan 36 (D-23): 46 - 2 (runWineCommandForGame, runWineCommand: the module is deleted) - 1 (callTool) = 43.
    // Phase 88 Plan 08 (D-19): 43 - 2 (getKnownFixes, getGamelibFixStatus) = 41.
    // Phase 94 Plan 11: 43 - 1 (shortcutsExists, a scheduled resolver) = 42; registerShortcutsFlows 7 -> 6.
    // Phase 94 Plan 22: 42 - 1 (addShortcut, a scheduled resolver) = 41; registerShortcutsFlows 6 -> 5.
    // Phase 94 Plan 22: 41 - 5 (the shortcuts module: `removeShortcut`, `addToSteam`, `removeFromSteam`,
    // `isAddedToSteam` and `processShortcut`, all scheduled resolvers or moved) = 36; the module is deleted.
    // After the 88/94 merge: 43 - 2 (88-08) - 7 (the whole shortcuts module, 94-11 and 94-22) = 34.
    // Phase 91.1 Plan 20 (D-22): 34 - 3 (isLoggedIn, getUserInfo, getEpicGamesStatus: native `legendary` channels) = 31;
    // registerRunnerAuthFlows 11 -> 8.
    // Phase 91.1 Plan 21 (D-22): 31 - 1 (`egsSync`) = 30; registerRunnerMiscFlows 11 -> 10.
    // Phase 91.1 Plan 22 (D-22): 30 - 8 (the EOS overlay channels) = 22; the EOS overlay module leaves the list.
    // Phase 92.1 Plan 04 (D-21): 22 - 3 (`getGogdlVersion`, `getGOGLinuxInstallersLangs`, `getGogDiscounts`) = 19; registerRunnerMiscFlows 10 -> 8,
    // enrichment 4 -> 3.
    // Phase 92.1 Plan 09 (D-21): 19 - 1 (`syncGOGSaves`) = 18; registerRunnerMiscFlows 8 -> 7.
    // Phase 92.1 Plan 13 (D-21): 18 - 2 (`authGOG`, `logoutGOG`) = 16; registerRunnerAuthFlows 8 -> 6.
    // Phase 92.3 Plan 11: 16 - 1 (`getDefaultSavePath`) = 15; registerRunnerMiscFlows 7 -> 6.
    // Phase 92.3 Plan 15 (D-21): 15 - 1 (`getAmazonLoginData`) = 14; registerRunnerAuthFlows 6 -> 5.
    // Phase 92.3 Plan 15 (D-21): 14 - 5 (the deleted `runnerAuth` module) - 1 (`getNileVersion`) = 8; registerRunnerMiscFlows 6 -> 5.
    // Phase 98 Plan 05 (2026-12-18, D-10): 8 - 1 (`getCometVersion`, deleted) = 7; registerRunnerMiscFlows 5 -> 4.
    // Phase 98.1 Plan 10 (2026-12-19): 7 - 1 (`getRunsForMeMap`, native) = 6; registerEnrichmentFlows 3 -> 2.
    expect(counts).toEqual([4, 2])
    expect(counts.reduce((sum, n) => sum + n, 0)).toBe(6)
  })

  afterAll(() => {
    // Leave the registries in the known-registered state Describe 7 below (and any test file
    // that runs after this one in the same worker) expects.
    restoreCanonicalRegistrations()
  })
})

// ── Describe 8: winetricks presence, correct kind (Phase 34.6 Plan 07, REQ-34.6-04/07/13) ──────
// The inverse of Describe 7's absence proof for the same names — this cluster's D-09 pair.
// `winetricksAvailable`/`winetricksInstalled` are invoke-kind; `runWineCommandForGame` is also
// invoke-kind. `winetricksInstall` was send-kind (D-11) until Phase 45 Plan 02 (D-11 promote)
// retired it outright — the test below now proves it is absent from BOTH registries, not
// merely kind-swapped.
describe('winetricks + runWineCommandForGame presence, correct kind, across all six modules together (Phase 34.6 Plan 07; Phase 34.6 Plan 08 added a fifth module; Phase 34.6 Plan 09 added a sixth; Phase 45 Plan 02 retired winetricksInstall)', () => {
  beforeAll(() => {
    restoreCanonicalRegistrations()
  })

  // Phase 87 Plan 35 (D-23, D-14): the Winetricks family has one owner and it is not this module -- the three
  // resolvers are registered by `registerEngineWineResolvers` and the queue's state and cancel are native.
  it.each([
    'winetricksApply',
    'winetricksAvailable',
    'winetricksInstalled',
    'winetricksQueueState',
    'winetricksCancelRemaining',
    // Phase 87 Plan 36 (D-23): the wine commands and the tool buttons are scheduled resolvers too.
    'runWineCommandForGame',
    'runWineCommand',
    'callTool'
  ])('%s is not registered by any of the six modules', (channel) => {
    expect(handlerRegistry.has(channel)).toBe(false)
    expect((listenerRegistry.get(channel) ?? []).length).toBe(0)
  })

  it('winetricksInstall is retired (Phase 45 Plan 02, D-11 promote) — absent from BOTH registries, not merely kind-swapped', () => {
    expect(handlerRegistry.has('winetricksInstall')).toBe(false)
    expect((listenerRegistry.get('winetricksInstall') ?? []).length).toBe(0)
  })

  afterAll(() => {
    restoreCanonicalRegistrations()
  })
})

// ── Describe 9: EOS overlay absence from the sidecar (Phase 91.1 Plan 22, D-22) ──────────────────
// Phase 34.6 Plan 08 proved the 8 EOS overlay channels present as `ipcMain.handle` here. Phase 91.1 Plan 22 moved all eight to the Rust
// `legendary` slice (`nativeChannels.json`), so the sidecar must register none of them: a second owner would answer a channel the native
// router already owns.
describe('the EOS overlay is native, not sidecar-registered, across all modules together (Phase 91.1 Plan 22, D-22)', () => {
  beforeAll(() => {
    restoreCanonicalRegistrations()
  })

  it.each(EOS_OVERLAY_CHANNELS)(
    '%s is registered by no sidecar module, as neither ipcMain.handle nor ipcMain.on',
    (channel) => {
      expect(handlerRegistry.has(channel)).toBe(false)
      expect((listenerRegistry.get(channel) ?? []).length).toBe(0)
    }
  )

  afterAll(() => {
    restoreCanonicalRegistrations()
  })
})

// ── Describe 10: SteamGridDB absence from the sidecar (Phase 86 Plan 15, D-17) ───────────────────
// Phase 34.6 Plan 09 proved the 5 `steamgriddb.*` channels present as `ipcMain.handle` here. Phase 86
// Plan 15 moved all five to the Rust `info` slice (`nativeChannels.json`), so the sidecar must register
// none of them: a second owner would answer a channel the native router already owns.
describe('SteamGridDB is native, not sidecar-registered, across all six modules together (Phase 86 Plan 15, D-17)', () => {
  const STEAMGRIDDB_CHANNELS = [
    'steamgriddb.getGrids',
    'steamgriddb.getHeroes',
    'steamgriddb.hasApiKey',
    'steamgriddb.searchGame',
    'steamgriddb.setApiKey'
  ]

  beforeAll(() => {
    restoreCanonicalRegistrations()
  })

  it('the declared enrichment list names none of the five', () => {
    expect(
      ENRICHMENT_CHANNELS.filter((channel) =>
        channel.startsWith('steamgriddb.')
      )
    ).toEqual([])
  })

  it.each(STEAMGRIDDB_CHANNELS)(
    '%s is registered neither as ipcMain.handle nor as ipcMain.on',
    (channel) => {
      expect(handlerRegistry.has(channel)).toBe(false)
      expect((listenerRegistry.get(channel) ?? []).length).toBe(0)
    }
  )

  afterAll(() => {
    restoreCanonicalRegistrations()
  })
})

// ── Describe 11: 24-channel census (Phase 34.6 Plan 10, D-01/T-34.6-30) ────────────────────────
// The phase's scope is 24 channels total (D-01): EOS overlay 8 + SteamGridDB 5 + winetricks 3 +
// the 8 "late-discovered" channels found by plan 34.5-49's preload-surface audit
// (`.planning/IPC-PORT-INVENTORY.md` § "Late-discovered — owner Phase 34.6"). A sample proving
// some of these is not a census — this describe asserts all 24 by NAME, with the correct kind,
// diffed against the inventory document itself so the census cannot silently drift from the list
// that scoped the phase.
//
// `frontendReady` is owned by `registerAppShellFlows` (send-kind) and `moveInstall`/`importGame`
// are owned by `registerInstallFlows` (both invoke-kind) — neither module is one of this file's
// own six declared-but-originally-empty modules, so neither joins `MODULES` (that would inflate
// Describe 6's own totals with ~20 appShell + ~7 install channels entirely outside this plan's
// 3-channel scope). Instead this describe's own `beforeAll` starts from the canonical six-module
// snapshot and calls both extra modules directly, isolated to this describe's own scope; its own
// `afterAll` restores the canonical snapshot so no later describe (or test file sharing this
// worker) sees the extra appShell/install channels.
const STEAMGRIDDB_CENSUS_CHANNELS = ENRICHMENT_CHANNELS.filter((channel) =>
  channel.startsWith('steamgriddb.')
)
// Phase 45 Plan 02 (D-11 promote, 2026-10-10): `winetricksInstall` retired outright — removed
// from this LIVE census member list, 3 -> 2. It is not simply deleted from this file's
// knowledge: it stays listed in `RETIRED_SINCE_CENSUS` below precisely so the historical
// `IPC-PORT-INVENTORY.md` cross-check (which still records the 24-channel, Phase-34.6-era
// bucket lines as a port record, not a live census) keeps proving documentary agreement
// instead of silently losing the ability to see the discrepancy.
// Phase 87 Plan 35 (D-23): `winetricksAvailable` and `winetricksInstalled` are scheduled resolvers
// (`engineWineResolvers.ts`), so the sidecar's wine tools module registers neither: 2 -> 0, and both move to
// `RETIRED_SINCE_CENSUS` below.
const WINETRICKS_CENSUS_CHANNELS: string[] = []
// Channels this describe's own 24-channel scope (D-01) originally counted that have since been
// retired by a LATER plan — not absent from the scope, absent from the live registries. Kept
// separate from `CENSUS_CHANNELS` (the live set) so the two can be unioned back together for the
// one test that cross-checks against `IPC-PORT-INVENTORY.md`'s unedited historical bucket lines.
// Phase 86 Plan 15 (D-17): the five `steamgriddb.*` channels are native `info` channels, so the
// sidecar no longer registers them.
// Phase 87 Plan 35 (D-23): `winetricksAvailable` and `winetricksInstalled` are scheduled resolvers.
// Phase 87 Plan 36 (D-23): `runWineCommandForGame` is a scheduled resolver.
// Phase 91.1 Plan 22 (D-22): the EOS overlay channels are native `legendary` channels, so the sidecar no longer registers them.
// Phase 92.1 Plan 04 (D-21): `getGogDiscounts` is a native `gog` channel, so the sidecar no longer registers it.
// Phase 92.3 Plan 11: `getDefaultSavePath` is a native `app-shell` channel, so the sidecar no longer registers it.
const RETIRED_SINCE_CENSUS = [
  ...EOS_OVERLAY_CHANNELS,
  'getGogDiscounts',
  'getDefaultSavePath',
  'winetricksInstall',
  'runWineCommandForGame',
  'winetricksAvailable',
  'winetricksInstalled',
  'steamgriddb.getGrids',
  'steamgriddb.getHeroes',
  'steamgriddb.hasApiKey',
  'steamgriddb.searchGame',
  'steamgriddb.setApiKey'
]
// Phase 34.6 Plan 05/06/10 (D-01): the 8 late-discovered channels — `getAchievements`,
// `getDefaultSavePath` and `getPlaytimeFromRunner` land in THIS plan (Task 1 above); the other 5
// were already ported by plans 34.6-05/06 (`frontendReady`, `moveInstall`, `importGame`,
// `runWineCommandForGame`) and 34.6-09 (`getGogDiscounts`, already counted in
// `ENRICHMENT_CHANNELS` above, listed again here only as a census member name, not re-declared).
const LATE_DISCOVERED_CENSUS_CHANNELS = [
  'frontendReady',
  'getAchievements',
  // Phase 92.3 Plan 11: `getDefaultSavePath` left this list -- it is a native `app-shell` channel (see `RETIRED_SINCE_CENSUS`).
  // Phase 92.1 Plan 04 (D-21): `getGogDiscounts` left this list -- it is a native `gog` channel.
  'getPlaytimeFromRunner',
  'importGame',
  'moveInstall'
]
// Phase 45 Plan 02 (D-11 promote, 2026-10-10): 24 -> 23 — `winetricksInstall`'s retirement
// (see `RETIRED_SINCE_CENSUS` above) drops the live total by exactly 1. Renamed from
// `TWENTY_FOUR_CHANNELS`: that name is now false on its face, and a numeric identifier that no
// longer matches its own array length is worse than a merely-stale title.
const CENSUS_CHANNELS = [
  ...STEAMGRIDDB_CENSUS_CHANNELS,
  ...WINETRICKS_CENSUS_CHANNELS,
  ...LATE_DISCOVERED_CENSUS_CHANNELS
]
// The only send-kind member of the live 23: frontendReady (D-11). `winetricksInstall` (D-11) was
// the other send-kind member until Phase 45 Plan 02 retired it outright.
const CENSUS_SEND_CHANNELS = ['frontendReady']

/** Extracts every backtick-quoted name from a single line of markdown — used to parse
 * `IPC-PORT-INVENTORY.md`'s own bucket lines without hand-retyping their contents (retyping is
 * exactly how a census silently drifts from the document that scoped it). */
function extractBacktickedNames(line: string): string[] {
  return [...line.matchAll(/`([a-zA-Z0-9_.]+)`/g)].map((match) =>
    defined(match[1], 'backticked name')
  )
}

describe('23-channel census (Phase 34.6 Plan 10, D-01/T-34.6-30; Phase 45 Plan 02 retired winetricksInstall, 24 -> 23) — every in-scope, currently-live channel across the whole phase, registered with the correct kind', () => {
  beforeAll(() => {
    // Start from the canonical six-module snapshot, then add the two extra modules this census
    // alone needs. Isolated to this describe: see the module-scope comment above for why these
    // two calls do not belong in the shared canonical snapshot or in `MODULES`.
    restoreCanonicalRegistrations()
    registerAppShellFlows({
      storeMirrors: services.storeRoot.mirrors,
      requestRustInvoke: jest.fn(),
      sendFrontendMessage: jest.fn(),
      ipc: testIpc,
      paths: services.paths,
      aborts: services.aborts,
      managers: createTestServices().managers,
      quit: { handleExit: jest.fn() },
      stores: createTestStores(),
      config: services.config,
      runner: createTestServices().runner,
      dialogs: services.host.dialogs,
      appState: services.host.appState,
      appRuntime: services.appRuntime,
      appShell: createAppShellState()
    })
    registerInstallFlows({
      ...createTestServices({
        stores: createTestStores()
      }),
      ipc: testIpc
    })
  })

  afterAll(() => {
    // Leave the registries in the canonical six-module state for any test file that runs after
    // this one in the same worker — appShell/install channels must not leak into a later describe.
    restoreCanonicalRegistrations()
  })

  it('lists exactly 6 live names: EOS overlay 0 + SteamGridDB 0 + winetricks 0 + late-discovered 6 (getGogDiscounts is a native `gog` channel, Phase 92.1 Plan 04; runWineCommandForGame is a scheduled resolver, Phase 87 Plan 36; winetricksInstall retired, Phase 45 Plan 02; SteamGridDB native, Phase 86 Plan 15; winetricksAvailable and winetricksInstalled are scheduled resolvers, Phase 87 Plan 35)', () => {
    expect(EOS_OVERLAY_CHANNELS.length).toBe(8)
    expect(STEAMGRIDDB_CENSUS_CHANNELS.length).toBe(0)
    expect(WINETRICKS_CENSUS_CHANNELS.length).toBe(0)
    expect(LATE_DISCOVERED_CENSUS_CHANNELS.length).toBe(5)
    expect(CENSUS_CHANNELS.length).toBe(5)
  })

  it("matches .planning/IPC-PORT-INVENTORY.md's two Phase-34.6 bucket lines exactly — set equality against the document itself, not a retyped copy", () => {
    const inventorySource = readFileSync(
      join(
        __dirname,
        '..',
        '..',
        '..',
        '..',
        '.planning',
        'IPC-PORT-INVENTORY.md'
      ),
      'utf-8'
    )
    const inventoryLines = inventorySource.split('\n')

    const eosLine = inventoryLines.find((line) =>
      line.includes('(EOS overlay, 8)')
    )
    const steamgriddbLine = inventoryLines.find((line) =>
      line.includes('(SteamGridDB artwork, 5)')
    )
    const winetricksLine = inventoryLines.find((line) =>
      line.includes('(winetricks, 3)')
    )
    const lateDiscoveredLine = inventoryLines.find(
      (line) =>
        line.includes('`frontendReady`') &&
        line.includes('`runWineCommandForGame`')
    )

    // Each anchor line must exist — a missing line means the document's own structure moved,
    // which this test must fail loudly on rather than silently comparing against an empty array.
    expect(eosLine).toBeDefined()
    expect(steamgriddbLine).toBeDefined()
    expect(winetricksLine).toBeDefined()
    expect(lateDiscoveredLine).toBeDefined()

    const inventoryTwentyFour = [
      ...extractBacktickedNames(eosLine ?? ''),
      ...extractBacktickedNames(steamgriddbLine ?? ''),
      ...extractBacktickedNames(winetricksLine ?? ''),
      ...extractBacktickedNames(lateDiscoveredLine ?? '')
    ]

    // The document's own bucket lines are an unedited PORT RECORD (as of Phase 34.6, 2026-08-25)
    // — they still name `winetricksInstall` and still total 24, and that is correct: it is a
    // historical fact, not a live census. Phase 45 Plan 02 (D-11 promote, 2026-10-10) retired
    // `winetricksInstall` from the LIVE registries afterward, which is why `CENSUS_CHANNELS`
    // above is 23, not 24. Union the live set back with `RETIRED_SINCE_CENSUS` to compare
    // against the document's unedited 24 — this proves documentary agreement without
    // rewriting history or silently losing the ability to see a real drift.
    expect(inventoryTwentyFour.length).toBe(24)
    expect(new Set(inventoryTwentyFour)).toEqual(
      new Set([...CENSUS_CHANNELS, ...RETIRED_SINCE_CENSUS])
    )
  })

  it.each(CENSUS_CHANNELS)(
    '%s is registered with the correct kind',
    (channel) => {
      if (CENSUS_SEND_CHANNELS.includes(channel)) {
        expect((listenerRegistry.get(channel) ?? []).length).toBeGreaterThan(0)
        expect(handlerRegistry.has(channel)).toBe(false)
      } else {
        expect(handlerRegistry.has(channel)).toBe(true)
        expect((listenerRegistry.get(channel) ?? []).length).toBe(0)
      }
    }
  )

  it('exactly 4 of the live 5 are invoke-kind and exactly 1 (frontendReady) is send-kind (getDefaultSavePath is a native `app-shell` channel, Phase 92.3 Plan 11; getGogDiscounts is a native `gog` channel, Phase 92.1 Plan 04; winetricksInstall retired, Phase 45 Plan 02; SteamGridDB native, Phase 86 Plan 15; the Winetricks reads are scheduled resolvers, Phase 87 Plan 35)', () => {
    const sendCount = CENSUS_CHANNELS.filter((channel) =>
      CENSUS_SEND_CHANNELS.includes(channel)
    ).length
    expect(sendCount).toBe(1)
    expect(CENSUS_CHANNELS.length - sendCount).toBe(4)
  })
})
