/**
 * The protected-roots oracle (98.2-03): drives the real `protectedRootsFor` through each case and records, or compares, the golden
 * the Rust port (`gamelib_safety::protected_roots_for`) replays. `GAMELIB_WRITE_PROTECTED_ROOTS_GOLDEN=1` records; the default run
 * compares, so a hand edit of a golden or a change in the TypeScript fails here.
 */
import {
  assertProtectedRootsManifest,
  runProtectedRootsCase,
  syncProtectedRootsManifest,
  writeOrCompareProtectedRootsGolden,
  type ProtectedRootsCase
} from '../harness'

const HOME = '/home/me'
const CONFIG = '/home/me/.config'

const oneCase = (
  id: string,
  description: string,
  settings: ProtectedRootsCase['settings'],
  userHome = HOME
): ProtectedRootsCase => ({
  id,
  description,
  userHome,
  configRoot: CONFIG,
  settings
})

const CASES: ProtectedRootsCase[] = [
  oneCase('no-settings', 'neither setting is there', {}),
  oneCase('both-settings', 'both settings name a folder of their own', {
    defaultInstallPath: '/mnt/games/install',
    sharedWinePrefix: '/mnt/games/prefix'
  }),
  oneCase('default-install-only', 'only the default install path is set', {
    defaultInstallPath: '/mnt/games/install'
  }),
  oneCase('shared-prefix-only', 'only the shared Wine prefix is set', {
    sharedWinePrefix: '/mnt/games/prefix'
  }),
  oneCase(
    'settings-equal-app-paths',
    'each setting equals a path already listed: it stays in that first position',
    {
      defaultInstallPath: '/home/me/Games/GameLib',
      sharedWinePrefix: '/home/me/Games/GameLib/Prefixes/shared'
    }
  ),
  oneCase(
    'setting-equals-user-folder',
    'a setting naming a user folder takes the position of the setting, before the user folders',
    { sharedWinePrefix: '/home/me/Desktop' }
  ),
  oneCase('settings-equal-each-other', 'both settings name one folder', {
    defaultInstallPath: '/mnt/games',
    sharedWinePrefix: '/mnt/games'
  }),
  oneCase('empty-settings', 'empty-string settings are dropped', {
    defaultInstallPath: '',
    sharedWinePrefix: ''
  }),
  oneCase('settings-inside-home', 'settings pointing inside the home folder', {
    defaultInstallPath: '/home/me/Documents/My Games',
    sharedWinePrefix: '/home/me/.wine'
  }),
  oneCase(
    'settings-kept-verbatim',
    'a setting is not normalised: a trailing separator makes it a different entry',
    { defaultInstallPath: '/home/me/Downloads/' }
  ),
  oneCase(
    'empty-user-home',
    'without a home folder there are no home or user-folder entries, and the derived game folders stay relative',
    {
      defaultInstallPath: '/mnt/games/install',
      sharedWinePrefix: ''
    },
    ''
  )
]

/** The fewest cases the family may hold: lowering the manifest's floor alone cannot weaken this. */
const CASE_FLOOR = 11

const ids = CASES.map((c) => c.id)

describe('protected-roots oracle', () => {
  afterAll(() => syncProtectedRootsManifest(ids, CASE_FLOOR))

  it.each(CASES)('records $id', (testCase) => {
    writeOrCompareProtectedRootsGolden(
      testCase.id,
      runProtectedRootsCase(testCase)
    )
  })

  it('holds one golden per case, at or above the floor', () => {
    assertProtectedRootsManifest(ids, CASE_FLOOR)
  })

  it('the floor guard refuses an empty case list', () => {
    expect(() => assertProtectedRootsManifest([], CASE_FLOOR)).toThrow()
  })
})
