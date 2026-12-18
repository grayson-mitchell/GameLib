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
  type SettingsWriteCase
} from '../harness'

/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const CASE_FLOOR = 6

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

const CASES: SettingsWriteCase[] = [...globalCases()]

describe('settings write oracle (98.1-01)', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    writeOrCompareSettingsGolden(c.id, await runSettingsWriteCase(c))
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
