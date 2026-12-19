/**
 * The import oracle (98.2-12): drives the real `importGame` handler and the five routers through each case and records,
 * or compares, the golden the Rust port (`gamelib_app::import`) replays. `GAMELIB_WRITE_IMPORT_GOLDEN=1` records; the
 * default run compares, so a hand edit of a golden or a change in the TypeScript fails here.
 */
import type { WineInstallation } from 'common/types'
import { importEngineSettings } from 'backend/enginewine/twin'
import { registerInstallFlows } from 'backend/sidecar/installFlowRegistration'
import { GogRouterGame } from 'backend/storeManagers/gog/router/gogRouterGame'
import { LegendaryRouterGame } from 'backend/storeManagers/legendary/router/legendaryRouterGame'
import { NileRouterGame } from 'backend/storeManagers/nile/router/nileRouterGame'
import { SideloadRouterGame } from 'backend/storeManagers/sideload/router/sideloadRouterGame'
import { SteamRouterGame } from 'backend/storeManagers/steam/router/steamRouter'
import {
  assertImportManifest,
  caseId,
  FOLDER,
  Reject,
  runImportCase,
  syncImportManifest,
  writeOrCompareImportGolden,
  type ImportCase,
  type ImportGolden,
  type Wiring
} from '../harness'

/** The fewest cases the family may hold; the Rust replay carries the same number. */
const CASE_FLOOR = 47

const wiring: Wiring = {
  register: registerInstallFlows as unknown as Wiring['register'],
  routers: {
    legendary: LegendaryRouterGame,
    gog: GogRouterGame,
    nile: NileRouterGame,
    sideload: SideloadRouterGame,
    steam: SteamRouterGame as unknown as Wiring['routers']['steam']
  },
  engineSettings: importEngineSettings
}

const wineVersion: WineInstallation = {
  bin: '/gamelib-golden/wine/bin/wine64',
  name: 'Golden Wine',
  type: 'wine'
}
const winePrefix = '/gamelib-golden/prefixes/own'
const wineChoice = { winePrefix, wineVersion }

const redist = {
  type: 'update',
  params: { appName: 'gog-redist', runner: 'gog', gameInfo: {} }
}
const withRedist = { stdout: '', stderr: '', redistQueue: redist }

const one = (
  runner: ImportCase['runner'],
  name: string,
  fields: Omit<ImportCase, 'runner' | 'name'> = {}
): ImportCase => ({ runner, name, ...fields })

/** A runner with its own import op: every way the op can answer, with a choice that must then be left unwritten. */
const opCases = (runner: 'legendary' | 'gog' | 'nile'): ImportCase[] => [
  one(runner, 'success'),
  one(runner, 'abort', {
    ...wineChoice,
    reply: { stdout: '', stderr: '', abort: true }
  }),
  one(runner, 'error', {
    ...wineChoice,
    reply: { stdout: '', stderr: 'ERROR: nope', error: 'ERROR: nope' }
  }),
  one(runner, 'throws', {
    ...wineChoice,
    reply: new Reject(`${runner}_import:failed`)
  }),
  one(runner, 'shortcuts-fail', { shortcuts: new Reject('shortcuts:failed') })
]

const CASES: ImportCase[] = [
  one('gog', 'path-relative', { ...wineChoice, path: 'games/own' }),
  one('gog', 'path-traversal', { path: '/gamelib-golden/games/../own' }),
  one('gog', 'path-empty', { path: '' }),
  one('legendary', 'path-blank', { path: '   ' }),
  one('nile', 'path-nul', { path: '/gamelib-golden/ga\u0000mes' }),
  one('gog', 'path-double-slash', { path: '//gamelib-golden/share/own' }),
  one('gog', 'path-url-like', { path: '/gamelib-golden/a://b' }),
  one('gog', 'path-dots-name', { path: '/gamelib-golden/..hidden/own' }),
  one('legendary', 'epic-offline', { ...wineChoice, epic: true }),
  one('legendary', 'epic-check-fails', {
    epic: new Reject('launch_epic_service_offline:failed')
  }),
  ...opCases('legendary'),
  ...opCases('gog'),
  ...opCases('nile'),
  one('gog', 'answer-unreadable', { reply: { stdout: 1 } }),
  one('gog', 'redist-queued', { reply: withRedist }),
  one('gog', 'redist-already-queued', {
    reply: withRedist,
    queued: ['other', 'gog-redist']
  }),
  one('gog', 'redist-queue-unreadable', {
    reply: withRedist,
    queued: new Reject('downloads_info:failed')
  }),
  one('gog', 'redist-enqueue-fails', {
    reply: withRedist,
    enqueue: new Reject('downloads_enqueue:closed')
  }),
  one('gog', 'redist-on-error', {
    reply: { ...withRedist, error: 'ERROR: nope' }
  }),
  one('sideload', 'success'),
  one('steam', 'success'),
  one('gog', 'no-title', { titleless: true }),
  one('gog', 'engine-override', {
    ...wineChoice,
    engineOverride: 'crossover'
  }),
  one('legendary', 'engine-automatic', { engineOverride: 'automatic' }),
  one('sideload', 'engine-override', { engineOverride: 'automatic' }),
  one('steam', 'engine-override', { engineOverride: 'crossover' }),
  one('nile', 'engine-unwritable-with-wine', {
    ...wineChoice,
    engineOverride: 'legacy:x'
  }),
  one('nile', 'engine-unwritable-alone', { engineOverride: '/bin/sh' }),
  one('gog', 'wine-choice', wineChoice),
  one('gog', 'wine-choice-bottle', {
    ...wineChoice,
    wineCrossoverBottle: 'Shared'
  }),
  one('gog', 'wine-prefix-only', { winePrefix }),
  one('gog', 'wine-version-only', { wineVersion }),
  one('sideload', 'wine-choice', { ...wineChoice, platform: 'Mac' }),
  one('gog', 'write-fails-wine', {
    ...wineChoice,
    path: FOLDER,
    write: new Reject('settings_write_config: Io')
  }),
  one('legendary', 'write-fails-engine', {
    engineOverride: 'automatic',
    write: new Reject('settings_write_config: Io')
  })
]

const IDS = CASES.map(caseId)

describe('import goldens recorded from the TypeScript (98.2-12)', () => {
  const goldens = new Map<string, ImportGolden>()

  it.each(CASES.map((testCase) => [caseId(testCase), testCase]))(
    '%s',
    async (id, testCase) => {
      const golden = await runImportCase(testCase as ImportCase, wiring)
      goldens.set(id as string, golden)
      writeOrCompareImportGolden(id as string, golden)
    }
  )

  it('keeps a manifest at or above the floor', () => {
    syncImportManifest(IDS, CASE_FLOOR)
    assertImportManifest(IDS, CASE_FLOOR)
  })

  it('refuses an empty case list', () => {
    expect(() => assertImportManifest([], CASE_FLOOR)).toThrow(
      /below the floor|at or above/
    )
  })

  it('recorded a write only after a clean import, holding only chosen keys', () => {
    expect(goldens.size).toBe(CASES.length)
    for (const [id, { effects }] of goldens) {
      const writes = effects.filter((e) => e.rust === 'settings_write_config')
      if (/--(abort|error|throws|epic|path-rel|path-trav)/.test(id)) {
        expect([id, writes]).toEqual([id, []])
      }
    }
  })
})
