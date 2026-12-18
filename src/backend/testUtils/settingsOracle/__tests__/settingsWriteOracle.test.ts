/**
 * The settings write oracle (98.1-01): what the TypeScript settings writers put on disk, recorded before
 * the Rust writer replaces them. The recorder is `../harness.ts`.
 */
import {
  assertSettingsManifest,
  expectEmptySettingsCasesToFail,
  runSettingsWriteCase,
  syncSettingsManifest,
  writeOrCompareSettingsGolden,
  type RecorderSeams,
  type SettingsWriteCase
} from '../harness'
import { answerFunnelHook } from 'backend/launchrust/funnelHooks'
import * as compatibilityLayers from 'backend/utils/compatibility_layers'

/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const CASE_FLOOR = 34

const STORED_GLOBAL = {
  language: 'fr',
  enableEsync: false,
  maxWorkers: 4,
  winePrefix: '~/Games/Prefixes/global',
  unknownOracleKey: 'kept'
}

/** A mirror that drifted: an older value and a key only the mirror holds. */
const STORED_MIRROR = {
  language: 'es',
  mirrorOnlyKey: 'kept'
}

/** A global `setSetting`, with and without a `store/config.json` settings mirror. */
function globalCases(): SettingsWriteCase[] {
  const settings: Array<[string, string, unknown]> = [
    ['language', 'language', 'de'],
    ['disable-gog-presence', 'disableGOGPresence', true],
    ['tray-icon-variant', 'trayIconVariant', 'dark']
  ]
  return settings.flatMap(([what, key, value]) => {
    const calls: SettingsWriteCase['calls'] = [
      { op: 'setSetting', appName: 'default', key, value }
    ]
    return [
      {
        id: `global-${what}-mirror`,
        description: `setSetting ${key} with a settings mirror`,
        platform: 'mac',
        globalDoc: STORED_GLOBAL,
        mirror: STORED_MIRROR,
        calls
      },
      {
        id: `global-${what}-no-mirror`,
        description: `setSetting ${key} with no settings mirror`,
        platform: 'mac',
        globalDoc: STORED_GLOBAL,
        calls
      }
    ]
  })
}

const APP = 'oracle-app'
/** A Steam title's app name is its numeric app id. */
const STEAM_APP = '1245620'

const PROTON = {
  bin: '/opt/oracle/proton/proton',
  name: 'Proton 9',
  type: 'proton'
}

const WINE_GE = {
  bin: '/opt/oracle/wine-ge/bin/wine',
  name: 'Wine GE',
  type: 'wine'
}

/** A game's `setSetting`. The TypeScript flushes the inherited globals into the game's document. */
function gameCases(): SettingsWriteCase[] {
  const set = (
    appName: string,
    key: string,
    value: unknown
  ): SettingsWriteCase['calls'][number] => ({
    op: 'setSetting',
    appName,
    key,
    value
  })
  const base = { platform: 'mac' as const, globalDoc: STORED_GLOBAL }
  return [
    {
      ...base,
      id: 'game-no-document',
      description: 'the first setSetting of a game with no document',
      calls: [set(APP, 'showFps', true)]
    },
    {
      ...base,
      id: 'game-existing-entry',
      description: 'setSetting on a game with a stored entry',
      gameDocs: { [APP]: { showFps: true } },
      calls: [set(APP, 'language', 'de')]
    },
    {
      ...base,
      id: 'game-second-key',
      description: 'two setSetting calls on the same game',
      gameDocs: { [APP]: { showFps: true } },
      calls: [set(APP, 'language', 'de'), set(APP, 'autoSyncSaves', true)]
    },
    {
      ...base,
      id: 'game-steam-app-id',
      description: 'setSetting on a Steam app id',
      calls: [set(STEAM_APP, 'winePrefix', '~/Games/Prefixes/steam-game')]
    },
    {
      ...base,
      id: 'game-engine-override',
      description: 'setSetting of a writable engine id',
      gameDocs: { [APP]: { language: 'de' } },
      calls: [set(APP, 'engineOverride', 'crossover')]
    }
  ]
}

/** `writeConfig` for a game: the TypeScript replaces the entry with the payload. */
function configCases(): SettingsWriteCase[] {
  const payload = {
    wineVersion: PROTON,
    winePrefix: '/opt/oracle/prefixes/dialog'
  }
  const base = { platform: 'mac' as const, globalDoc: STORED_GLOBAL }
  return [
    {
      ...base,
      id: 'config-no-document',
      description: 'writeConfig for a game with no document',
      calls: [{ op: 'writeConfig', appName: APP, config: payload }]
    },
    {
      ...base,
      id: 'config-existing-entry',
      description: 'writeConfig over a stored entry',
      gameDocs: { [APP]: { showFps: true } },
      calls: [{ op: 'writeConfig', appName: APP, config: payload }]
    },
    {
      ...base,
      id: 'config-empty-payload',
      description: 'writeConfig with an empty payload over a stored entry',
      gameDocs: { [APP]: { showFps: true } },
      calls: [{ op: 'writeConfig', appName: APP, config: {} }]
    }
  ]
}

/** The boot's writes: a fresh profile, a first game load, the mirror resync. */
function bootCases(): SettingsWriteCase[] {
  const fresh = (platform: SettingsWriteCase['platform']) => ({
    id: `fresh-${platform}`,
    description: `the first config.json of a ${platform} profile`,
    platform,
    calls: [{ op: 'freshProfile' as const }]
  })
  const firstLoad = { platform: 'mac' as const, globalDoc: STORED_GLOBAL }
  const resynced = {
    platform: 'mac' as const,
    globalDoc: STORED_GLOBAL,
    calls: [{ op: 'resyncMirror' as const }]
  }
  return [
    fresh('mac'),
    fresh('linux'),
    fresh('windows'),
    {
      ...firstLoad,
      id: 'first-load-no-game-document',
      description: 'a first game load with no global and no game document',
      calls: [{ op: 'firstGameLoad', appName: APP }]
    },
    {
      ...firstLoad,
      id: 'first-load-existing-game-document',
      description: 'a first game load with no global document over a game one',
      gameDocs: { [APP]: { showFps: true, language: 'de' } },
      calls: [{ op: 'firstGameLoad', appName: APP }]
    },
    {
      ...resynced,
      id: 'resync-mirror-absent',
      description: 'mirror resync with no mirror'
    },
    {
      ...resynced,
      id: 'resync-mirror-stale',
      description: 'mirror resync over a drifted mirror',
      mirror: STORED_MIRROR
    },
    {
      ...resynced,
      id: 'resync-mirror-equal',
      description: 'mirror resync over a mirror that already agrees',
      presynced: true
    }
  ]
}

/** The launch funnel's `wine_settings_write`. */
function hookCases(): SettingsWriteCase[] {
  const hook = (
    id: string,
    description: string,
    wines: { global?: unknown; game?: unknown }
  ): SettingsWriteCase => ({
    id: `hook-${id}`,
    description,
    platform: 'mac',
    globalDoc: STORED_GLOBAL,
    gameDocs: { [APP]: { showFps: true } },
    calls: [{ op: 'wineSettingsWrite', appName: APP, ...wines }]
  })
  return [
    hook('global-wine', 'the hook writes the global wine', { global: PROTON }),
    hook('game-wine', "the hook writes the game's wine", { game: WINE_GE }),
    hook('both-wines', 'the hook writes both wines', {
      global: PROTON,
      game: WINE_GE
    }),
    hook('refused-wine', 'a wine without a bin is refused, nothing written', {
      global: PROTON,
      game: { name: 'Wine GE', type: 'wine' }
    })
  ]
}

/** What the renderer's channel guards refuse, through the real `registerSettingsFlows`. */
function refuseCases(): SettingsWriteCase[] {
  const refuse = (
    id: string,
    description: string,
    call: SettingsWriteCase['calls'][number]
  ): SettingsWriteCase => ({
    id: `refuse-${id}`,
    description,
    platform: 'mac',
    globalDoc: STORED_GLOBAL,
    gameDocs: { [APP]: { showFps: true } },
    guarded: true,
    calls: [call]
  })
  const set = (appName: string, key: string, value: unknown) =>
    ({ op: 'setSetting', appName, key, value }) as const
  return [
    refuse(
      'app-name-dot-dot',
      'setSetting of the app name ..',
      set('..', 'showFps', false)
    ),
    refuse(
      'app-name-dot-dot-run',
      'setSetting of an app name holding ..',
      set('a..b', 'showFps', false)
    ),
    refuse(
      'app-name-slash',
      'setSetting of an app name holding a slash',
      set('x/y', 'showFps', false)
    ),
    refuse(
      'app-name-parent-path',
      'setSetting of an app name that reaches the global document',
      set('../config', 'language', 'de')
    ),
    refuse('write-config-app-name', 'writeConfig of a parent path app name', {
      op: 'writeConfig',
      appName: '../config',
      config: { language: 'de' }
    }),
    refuse(
      'engine-override-game',
      'setSetting of an engine id outside the grammar',
      set(APP, 'engineOverride', '/opt/oracle/evil/wine')
    ),
    refuse(
      'engine-override-global',
      'setSetting of a global engine id outside the grammar',
      set('default', 'engineOverride', 'wine-manager:gptk')
    ),
    refuse(
      'engine-override-write-config',
      'writeConfig carrying an engine id outside the grammar',
      {
        op: 'writeConfig',
        appName: APP,
        config: { engineOverride: 'bogus', language: 'de' }
      }
    )
  ]
}

const CASES: SettingsWriteCase[] = [
  ...globalCases(),
  ...gameCases(),
  ...configCases(),
  ...bootCases(),
  ...hookCases(),
  ...refuseCases()
]

const SEAMS: RecorderSeams = {
  injectDefaultWine: (answer) => {
    const spy = jest
      .spyOn(compatibilityLayers, 'getDefaultWineBinary')
      .mockImplementation(answer)
    return () => spy.mockRestore()
  },
  wineSettingsWrite: (writers, wines) =>
    answerFunnelHook(writers as never, ['wine_settings_write', wines] as never)
}

describe('settings write oracle (98.1-01)', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    const golden = await runSettingsWriteCase(c, SEAMS)
    writeOrCompareSettingsGolden(c.id, golden)
  })

  it('has the vacuous-pass guards', () => {
    const ids = CASES.map((c) => c.id)
    syncSettingsManifest(ids, CASE_FLOOR)
    assertSettingsManifest(ids, CASE_FLOOR)
  })

  it('an empty case list fails the floor', () => {
    expectEmptySettingsCasesToFail(CASE_FLOOR)
  })
})
