/**
 * The bottle-title settings oracle (98.1-07): what the TypeScript `getBottleGameSettings` answers, recorded for the
 * Rust port that serves `requestGameSettings` and `getGameSettings`. The recorder is `../harness.ts`.
 */
import {
  assertBottleGameSettingsManifest,
  expectEmptyBottleGameSettingsCasesToFail,
  runBottleGameSettingsCase,
  type BottleGameSettingsCase
} from '../harness'
import { getBottleGameSettings } from 'backend/storeManagers/steam/bridge/bottleGameSettings'

/** The count of goldens in this family; lowering the committed MANIFEST alone cannot weaken the guard. */
const CASE_FLOOR = 18

/** A Steam title's app name is its numeric app id. */
const APP = '1245620'

/** A bottle settings object as `getSteamBottleSettings` composes it: global values plus the bottle's engine. */
const BASE = {
  launcherArgs: '--global',
  showFps: true,
  showMangohud: false,
  language: 'en',
  verboseLogs: false,
  targetExe: '',
  enviromentOptions: [{ key: 'GLOBAL', value: '1' }],
  wrapperOptions: [],
  winePrefix: '/global/prefix',
  wineCrossoverBottle: 'GameLibSteam',
  wineVersion: {
    bin: '/crossover/bin/wine',
    name: 'CrossOver (Steam bottle runtime)',
    type: 'crossover'
  }
}

const titled = (
  id: string,
  description: string,
  entry: unknown
): BottleGameSettingsCase => ({
  id,
  description,
  base: BASE,
  document: { [APP]: entry, version: 'v0' }
})

const ALL_TITLE_KEYS = {
  launcherArgs: '-title',
  targetExe: 'game.exe',
  enviromentOptions: [{ key: 'TITLE', value: '2' }],
  wrapperOptions: [{ exe: 'mangohud', args: '' }],
  beforeLaunchScriptPath: '/before.sh',
  afterLaunchScriptPath: '/after.sh',
  language: 'de',
  verboseLogs: true,
  showFps: false,
  showMangohud: true,
  lastUsedLaunchOption: { type: 'basic', name: 'Play', parameters: '' },
  launchWithoutSteam: true
}

const CASES: BottleGameSettingsCase[] = [
  {
    id: 'no-title-file',
    description: 'a title with no document gets the bottle settings unchanged',
    base: BASE
  },
  {
    id: 'no-entry-for-the-title',
    description: 'a document without the title leaves the bottle settings',
    base: BASE,
    document: { version: 'v0' }
  },
  titled('entry-not-an-object', 'an entry that is an array is no entry', [
    'launcherArgs'
  ]),
  titled(
    'some-title-keys',
    'title keys win; a key off the list, bottle-shaped ones included, is not taken',
    {
      launcherArgs: '-windowed',
      showFps: false,
      wrapperOptions: [],
      language: '',
      winePrefix: '/stale/prefix',
      wineCrossoverBottle: 'StaleBottle',
      wineVersion: { bin: '/stale/wine', name: 'Stale', type: 'wine' },
      enableEsync: false
    }
  ),
  titled('all-title-keys', 'every title key is taken', ALL_TITLE_KEYS),
  titled('title-key-undefined', 'a title key set to undefined is dropped', {
    launcherArgs: undefined,
    showFps: false
  }),
  titled('title-key-null', 'a title key set to null is kept', {
    targetExe: null
  }),
  titled('engine-override', 'a string engine override sets both keys', {
    engineOverride: 'crossover'
  }),
  titled('steam-engine-override-only', 'the older key is the fallback', {
    steamEngineOverride: 'legacy:Wine'
  }),
  titled('engine-override-wins', 'the generic key wins over the older one', {
    engineOverride: 'crossover',
    steamEngineOverride: 'legacy:Wine'
  }),
  titled(
    'engine-override-not-a-string',
    'a generic override that is no string falls back to the older key',
    { engineOverride: 7, steamEngineOverride: 'crossover' }
  ),
  titled('engine-override-neither-a-string', 'no string, no override', {
    engineOverride: null,
    steamEngineOverride: false
  }),
  titled('overlay-on', "an overlay override of 'on' is kept", {
    steamOverlayOverride: 'on'
  }),
  titled('overlay-off', "an overlay override of 'off' is kept", {
    steamOverlayOverride: 'off'
  }),
  titled('overlay-automatic', "'automatic' is the absent value", {
    steamOverlayOverride: 'automatic'
  }),
  titled('overlay-not-a-word', 'any other overlay value is dropped', {
    steamOverlayOverride: true
  }),
  titled('title-keys-engine-and-overlay', 'all three together', {
    ...ALL_TITLE_KEYS,
    engineOverride: 'crossover',
    steamOverlayOverride: 'off'
  }),
  titled('empty-entry', 'an empty entry leaves the bottle settings', {})
]

describe('bottle-title settings oracle (98.1-07)', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    await runBottleGameSettingsCase(getBottleGameSettings, APP, c)
  })

  it('has the vacuous-pass guards', () => {
    assertBottleGameSettingsManifest(
      CASES.map((c) => c.id),
      CASE_FLOOR
    )
  })

  it('an empty case list fails the floor', () => {
    expectEmptyBottleGameSettingsCasesToFail(CASE_FLOOR)
  })
})
