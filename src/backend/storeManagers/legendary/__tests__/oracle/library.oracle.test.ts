/**
 * The legendary library oracle, the on-disk readers (91-08, D-13): the real `LegendaryLibraryManager` and
 * `thirdParty` module recorded from the TypeScript over seeded legendary config trees, before any Rust disk
 * reader exists. The library is parsed from legendary's JSON files, not from its stdout (RESEARCH Pattern 2),
 * so the Rust readers are held to the exact `LegendaryGameInfo` the renderer reads.
 *
 * Every case is a golden `library/<case>.json`: the calls it made with their results (or the text they
 * threw), the store writes, the frontend messages, the log lines and the in-memory library state afterwards
 * (see `libraryRig.ts`). A case names the seed it ran over, `library/seed/<seed>/`, a config tree of synthetic
 * `metadata/<app>.json`, `installed.json` and `third-party-installed.json` files shaped like legendary's own.
 * No file of an account's library is copied into a seed (D-03); the 91-03 leak scan walks the seeds.
 *
 * Case ids are `library--<function>--<branch>`. A recorded answer that looks wrong is kept as recorded (D-15,
 * D-20); the SUMMARY lists those. `GAMELIB_WRITE_LEGENDARY_GOLDEN=1` writes goldens and seeds; the default
 * compares, so a hand edit of either fails. Deleted with the TS in 91.1; the goldens and seeds stay.
 *
 * The cases are grouped by function under test:
 *   - `loadfile`: every branch of the private `loadFile`, reached through `getGameInfo`;
 *   - `getgameinfo`, `loadgamesinaccount`, `refreshinstalled`, `installstate`, `init`: the readers around it;
 *   - `getlaunchoptions`: the launch options, from a cached install info so no runner call is made;
 *   - `thirdparty`: the module that keeps `third-party-installed.json`, with the file's bytes after each write;
 *   - `staleness`: one case per title of `getGameInfoForceReloadStaleness.test.ts` (its slug, which is longer
 *     than a file name may be, is covered through `STALENESS_TITLES`).
 */
import { mkdirSync, readFileSync, rmSync, writeFileSync } from 'fs'
import { join } from 'path'
import { legendaryGameInfoSchema } from 'common/types/ipc/gameInfoSchema'
import {
  assertCasesCoverTitles,
  slug,
  tsTestTitles
} from 'backend/testUtils/launchOracle/census'
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  syncSeeds,
  writeOrCheckSeed,
  writeOrCompareGolden
} from 'backend/testUtils/legendaryOracle/harness'
import {
  attribute,
  installedEntry,
  installedFile,
  metadataFile,
  withLibraryRig,
  type LibraryRig,
  type LibraryRigOptions
} from 'backend/testUtils/legendaryOracle/libraryRig'
import type { ProcessRunStep } from 'backend/testUtils/legendaryOracle/scriptedRunner'
import * as environment from 'backend/constants/environment'
import * as macArchUtils from 'backend/utils/macArch'
import thirdParty from '../../thirdParty'
import { applyLegendaryMacArch } from '../../library'

const SLICE = 'library'
/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const LIBRARY_FLOOR = 97

const STALENESS_TEST_FILE = join(
  __dirname,
  '..',
  'getGameInfoForceReloadStaleness.test.ts'
)

type Json = Record<string, unknown>
type Seed = Record<string, string>

/** A case runs over one seed and returns what it wants recorded beyond the rig's own record. */
interface LibraryCase {
  id: string
  /** The function under test, for a reader of the golden. */
  fn: string
  seed: string
  options?: Pick<
    LibraryRigOptions,
    'setup' | 'online' | 'epicOffline' | 'processRunner'
  >
  run: (rig: LibraryRig) => Promise<Record<string, unknown> | void>
}

// ---------------------------------------------------------------------------------------------
// Seed builders
// ---------------------------------------------------------------------------------------------

const md = (app: string, title: string, override: Json = {}): Seed => ({
  [`metadata/${app}.json`]: metadataFile(app, title, override)
})
const installed = (...entries: Json[]): Seed => ({
  'installed.json': installedFile(entries)
})
const files = (...parts: Seed[]): Seed => Object.assign({}, ...parts) as Seed
const thirdPartyFile = (...entries: [string, string][]): Seed => ({
  'third-party-installed.json': JSON.stringify(entries)
})
const release = (app: string, ...names: string[]): Json => ({
  releaseInfo: [{ appId: app, id: `${app}-release-id`, platform: names }]
})
const keyImage = (type: string, name: string): Json => ({
  height: 1,
  md5: 'oracle',
  size: 1,
  type,
  uploadedDate: '2020-01-01T00:00:00.000Z',
  url: `https://cdn.oracle.invalid/${name}.jpg`,
  width: 1
})
const mac = (app: string, title: string, override: Json = {}): Json =>
  installedEntry(app, title, {
    platform: 'Mac',
    executable: `${app}.app`,
    install_path: `/Applications/Oracle Games/${title}`,
    ...override
  })

// ---------------------------------------------------------------------------------------------
// The Mac arch cases (91.1-14)
// ---------------------------------------------------------------------------------------------

/** What the stored `library` list holds before an `applyLegendaryMacArch` case: two entries, as a refresh wrote them. */
function seedLibraryStore(rig: LibraryRig): void {
  rig.deps.stores.legendary.libraryStore.set('library', [
    {
      app_name: 'OracleOther',
      runner: 'legendary',
      title: 'Oracle Other',
      is_installed: false
    },
    {
      app_name: 'OracleArch',
      runner: 'legendary',
      title: 'Oracle Arch Stored',
      is_installed: true
    }
  ] as never)
}

/** The stores before the sweep case: a stored library list with the two titles that get a verdict, and one recorded verdict. */
function seedSweepStores(rig: LibraryRig): void {
  rig.deps.stores.legendary.libraryStore.set('library', [
    { app_name: 'SweepA', runner: 'legendary', title: 'Sweep A' },
    { app_name: 'SweepB', runner: 'legendary', title: 'Sweep B' }
  ] as never)
  rig.deps.stores.macArch.macArchStore.set('verdicts', {
    'legendary:SweepRecorded': { mac_arch: '64', checkedAt: 1 }
  })
}

/** `lipo -archs` on the made-up binary of `app` answers `archs` (an empty answer is an inconclusive probe, and so is the `file` fallback). */
function probeStep(app: string, archs: string): ProcessRunStep {
  const binary = `/Applications/Oracle Games/${app.replace(/^Sweep/, 'Sweep ')}/Contents/MacOS/${app}.app`
  return {
    command: 'lipo',
    argv: ['-archs', binary],
    result: { stdout: archs }
  }
}

// ---------------------------------------------------------------------------------------------
// Seeds
// ---------------------------------------------------------------------------------------------

const STALE_SAVE = '/qop/OLD-stale-save-path'
const FRESH_SAVE = '/qop/NEW-fresh-save-path'

/** The Phoenix Point shaped record the staleness test uses: a Mac and Windows title with a Mac save folder. */
const stalenessMetadata = (override: Json = {}): Seed =>
  md('Iris', 'Phoenix Point', {
    ...release('Iris', 'Mac', 'Windows'),
    customAttributes: {
      CloudSaveFolder_MAC: attribute(
        '~/Library/Application Support/PhoenixPoint'
      )
    },
    ...override
  })

const BASE_RELEASE = {
  appId: 'OracleBase',
  id: 'OracleBase-release-id',
  platform: ['Mac']
}

const SEEDS: Record<string, Seed> = {
  'normal-game': files(
    md(
      'OracleNormal',
      'Oracle Normal',
      release('OracleNormal', 'Mac', 'Windows')
    ),
    installed(mac('OracleNormal', 'Oracle Normal'))
  ),
  'not-installed-windows': md('OracleWin', 'Oracle Win'),
  'installed-windows': files(
    md('OracleWin', 'Oracle Win'),
    installed(
      installedEntry('OracleWin', 'Oracle Win', {
        install_path: 'C:\\Games\\Oracle\\Oracle Win',
        save_path: '{AppData}/OracleWin/Saved'
      })
    )
  ),
  'install-size-zero': files(
    md('OracleWin', 'Oracle Win'),
    installed(installedEntry('OracleWin', 'Oracle Win', { install_size: 0 }))
  ),
  'mac-release': files(
    md('OracleMac', 'Oracle Mac', release('OracleMac', 'Mac', 'Windows')),
    md(
      'OracleMacWin',
      'Oracle Mac Win',
      release('OracleMacWin', 'Mac', 'Windows')
    ),
    installed(
      installedEntry('OracleMacWin', 'Oracle Mac Win', { platform: 'Windows' })
    )
  ),
  dlc: files(
    md('OracleBase', 'Oracle Base', release('OracleBase', 'Mac', 'Windows')),
    md('OracleDlc', 'Oracle Dlc', {
      releaseInfo: [{ appId: 'OracleDlc', id: 'OracleDlc-release-id' }],
      mainGameItem: {
        id: 'OracleBase-catalog-id',
        releaseInfo: [BASE_RELEASE]
      }
    }),
    md('OracleDlcOwn', 'Oracle Dlc Own', {
      ...release('OracleDlcOwn', 'Windows'),
      mainGameItem: {
        id: 'OracleBase-catalog-id',
        releaseInfo: [BASE_RELEASE]
      }
    }),
    md('OracleDlcNoBasePlatform', 'Oracle Dlc No Base Platform', {
      releaseInfo: [{ appId: 'OracleDlcNoBasePlatform', id: 'x-release' }],
      mainGameItem: {
        id: 'OracleBase-catalog-id',
        releaseInfo: [{ appId: 'OracleBase', id: 'OracleBase-release-id' }]
      }
    }),
    md('OracleDlcBaseNoReleaseInfo', 'Oracle Dlc Base No Release Info', {
      releaseInfo: [{ appId: 'OracleDlcBaseNoReleaseInfo', id: 'x-release' }],
      mainGameItem: { id: 'OracleBase-catalog-id' }
    })
  ),
  'ue-skipped': files(
    md('UeNamespace', 'Ue Namespace', { namespace: 'ue' }),
    md('UeAssets', 'Ue Assets', { categories: [{ path: 'assets' }] }),
    md('UeAssetFormat', 'Ue Asset Format', {
      categories: [{ path: 'asset-format' }]
    }),
    md('UePlugins', 'Ue Plugins', { categories: [{ path: 'plugins' }] }),
    md('UeProjects', 'Ue Projects', { categories: [{ path: 'projects' }] })
  ),
  'mods-skipped': files(
    md('OracleMod', 'Oracle Mod', { categories: [{ path: 'mods' }] }),
    md('OracleGame', 'Oracle Game')
  ),
  mobile: files(
    md('MobileAndroid', 'Mobile Android', release('MobileAndroid', 'Android')),
    md('MobileIos', 'Mobile Ios', release('MobileIos', 'iOS')),
    md('MobileBoth', 'Mobile Both', release('MobileBoth', 'Android', 'iOS')),
    md(
      'MobileMixed',
      'Mobile Mixed',
      release('MobileMixed', 'Android', 'Windows')
    ),
    md('MobileEmptyRelease', 'Mobile Empty Release', { releaseInfo: [] }),
    md('MobileNoPlatform', 'Mobile No Platform', {
      releaseInfo: [{ appId: 'MobileNoPlatform', id: 'x-release' }]
    })
  ),
  'custom-attributes-missing': md('OracleBare', 'Oracle Bare', {
    customAttributes: undefined
  }),
  'can-run-offline': files(
    md('OfflineTrue', 'Offline True', {
      customAttributes: { CanRunOffline: attribute('true') }
    }),
    md('OfflineFalse', 'Offline False', {
      customAttributes: { CanRunOffline: attribute('false') }
    }),
    md('OfflineCapitalised', 'Offline Capitalised', {
      customAttributes: { CanRunOffline: attribute('True') }
    })
  ),
  'third-party-managed': files(
    md('ManagedOrigin', 'Managed Origin', {
      customAttributes: { ThirdPartyManagedApp: attribute('Origin') }
    }),
    md('ManagedEaApp', 'Managed Ea App', {
      customAttributes: { ThirdPartyManagedApp: attribute('The EA App') }
    }),
    md('ManagedUbisoft', 'Managed Ubisoft', {
      customAttributes: { ThirdPartyManagedApp: attribute('ubisoftconnect') }
    }),
    md('ManagedUbisoftCased', 'Managed Ubisoft Cased', {
      customAttributes: { ThirdPartyManagedApp: attribute('UbisoftConnect') }
    }),
    md('ManagedProvider', 'Managed Provider', {
      customAttributes: { ThirdPartyManagedProvider: attribute('Origin') }
    }),
    md('ManagedBoth', 'Managed Both', {
      customAttributes: {
        ThirdPartyManagedApp: attribute('ubisoftconnect'),
        ThirdPartyManagedProvider: attribute('Origin')
      }
    }),
    md('ManagedEmptyApp', 'Managed Empty App', {
      customAttributes: {
        ThirdPartyManagedApp: attribute(''),
        ThirdPartyManagedProvider: attribute('The EA App')
      }
    }),
    md('ManagedOther', 'Managed Other', {
      customAttributes: { ThirdPartyManagedApp: attribute('Steam') }
    })
  ),
  'cloud-save': files(
    md('CloudWindows', 'Cloud Windows', {
      customAttributes: { CloudSaveFolder: attribute('{AppData}/Oracle/Saved') }
    }),
    md('CloudMacInstalledMac', 'Cloud Mac Installed Mac', {
      customAttributes: {
        CloudSaveFolder: attribute('{AppData}/Oracle/Saved'),
        CloudSaveFolder_MAC: attribute('~/Library/Application Support/Oracle')
      }
    }),
    md(
      'CloudMacAttributeInstalledWindows',
      'Cloud Mac Attribute Installed Windows',
      {
        customAttributes: {
          CloudSaveFolder_MAC: attribute('~/Library/Application Support/Oracle')
        }
      }
    ),
    md('CloudMacAttributeNotInstalled', 'Cloud Mac Attribute Not Installed', {
      customAttributes: {
        CloudSaveFolder_MAC: attribute('~/Library/Application Support/Oracle')
      }
    }),
    md('CloudNone', 'Cloud None'),
    installed(
      mac('CloudMacInstalledMac', 'Cloud Mac Installed Mac'),
      installedEntry(
        'CloudMacAttributeInstalledWindows',
        'Cloud Mac Attribute Installed Windows'
      )
    )
  ),
  'folder-name': files(
    md('FolderCustom', 'Folder Custom', {
      customAttributes: { FolderName: attribute('Custom Folder') }
    }),
    md('FolderDefault', 'Folder Default')
  ),
  'art-all-types': md('ArtAll', 'Art All', {
    keyImages: [
      keyImage('DieselGameBox', 'wide'),
      keyImage('DieselGameBoxTall', 'tall'),
      keyImage('DieselStoreFrontTall', 'store-front'),
      keyImage('DieselGameBoxLogo', 'logo')
    ]
  }),
  'art-offer-images': md('ArtOffer', 'Art Offer', {
    keyImages: [
      keyImage('OfferImageWide', 'offer-wide'),
      keyImage('OfferImageTall', 'offer-tall')
    ]
  }),
  'art-cover-only': md('ArtCover', 'Art Cover', {
    keyImages: [keyImage('DieselGameBox', 'wide')]
  }),
  'art-square-only': md('ArtSquare', 'Art Square', {
    keyImages: [keyImage('DieselGameBoxTall', 'tall')]
  }),
  'art-store-front-only': md('ArtStore', 'Art Store', {
    keyImages: [keyImage('DieselStoreFrontTall', 'store-front')]
  }),
  'art-logo-only': md('ArtLogo', 'Art Logo', {
    keyImages: [keyImage('DieselGameBoxLogo', 'logo')]
  }),
  'art-none': md('ArtNone', 'Art None', { keyImages: [] }),
  'art-key-images-missing': md('ArtMissing', 'Art Missing', {
    keyImages: undefined
  }),
  'art-first-match-wins': md('ArtFirst', 'Art First', {
    keyImages: [
      keyImage('OfferImageWide', 'first-wide'),
      keyImage('DieselGameBox', 'second-wide'),
      keyImage('DieselGameBoxTall', 'first-tall'),
      keyImage('OfferImageTall', 'second-tall'),
      keyImage('DieselGameBoxLogo', 'first-logo'),
      keyImage('DieselGameBoxLogo', 'second-logo')
    ]
  }),
  descriptions: files(
    md('DescriptionNull', 'Description Null', {
      description: null,
      shortDescription: null
    }),
    md('DescriptionMissing', 'Description Missing', {
      description: undefined,
      shortDescription: undefined
    }),
    md('DescriptionBoth', 'Description Both', {
      description: 'The long text.',
      shortDescription: 'The short text.'
    })
  ),
  'dlc-item-list': md('OracleWithDlc', 'Oracle With Dlc', {
    dlcItemList: [
      { releaseInfo: [{ appId: 'DlcOne' }] },
      { releaseInfo: [{ appId: 'DlcTwo' }, { appId: 'DlcTwoSecond' }] },
      { releaseInfo: [] },
      {}
    ]
  }),
  'mac-arch': files(
    md('OracleArch', 'Oracle Arch', release('OracleArch', 'Mac', 'Windows')),
    installed(mac('OracleArch', 'Oracle Arch'))
  ),
  'mac-arch-sweep': files(
    md('SweepA', 'Sweep A', release('SweepA', 'Mac', 'Windows')),
    md('SweepB', 'Sweep B', release('SweepB', 'Mac', 'Windows')),
    md('SweepNone', 'Sweep None', release('SweepNone', 'Mac', 'Windows')),
    md(
      'SweepRecorded',
      'Sweep Recorded',
      release('SweepRecorded', 'Mac', 'Windows')
    ),
    md('SweepWin', 'Sweep Win', release('SweepWin', 'Mac', 'Windows')),
    installed(
      mac('SweepA', 'Sweep A'),
      mac('SweepWin', 'Sweep Win', { platform: 'Windows' }),
      mac('SweepNone', 'Sweep None'),
      mac('SweepRecorded', 'Sweep Recorded'),
      mac('SweepB', 'Sweep B')
    )
  ),
  'metadata-unusable': {
    'metadata/OracleBroken.json': '{ "app_name": "OracleBroken", ',
    'metadata/OracleNoMetadataKey.json': `${JSON.stringify({
      app_name: 'OracleNoMetadataKey',
      app_title: 'Oracle No Metadata Key'
    })}\n`,
    'metadata/OracleNoCategories.json': `${JSON.stringify({
      app_name: 'OracleNoCategories',
      app_title: 'Oracle No Categories',
      metadata: { namespace: 'oracle-namespace', title: 'Oracle No Categories' }
    })}\n`,
    'metadata/OracleNoRelease.json': `${JSON.stringify({
      app_name: 'OracleNoRelease',
      app_title: 'Oracle No Release',
      metadata: {
        namespace: 'oracle-namespace',
        title: 'Oracle No Release',
        categories: [{ path: 'games' }]
      }
    })}\n`
  },
  'metadata-dir-files': {
    'metadata/OracleA.json': '{}\n',
    'metadata/OracleB.json': '{}\n',
    'metadata/notes.txt': 'not metadata\n',
    'metadata/dotted.app.name.json': '{}\n',
    'metadata/.json': '{}\n'
  },
  'init-two-games': files(
    md('OracleOne', 'Oracle One', release('OracleOne', 'Windows')),
    md('OracleTwo', 'Oracle Two', release('OracleTwo', 'Mac', 'Windows')),
    installed(installedEntry('OracleOne', 'Oracle One'))
  ),
  'installed-two-apps': installed(
    installedEntry('InstalledA', 'Installed A'),
    mac('InstalledB', 'Installed B')
  ),
  'installed-corrupted': files(
    { 'installed.json': '{ "InstalledA": { "app_name": ' },
    md('InstalledA', 'Installed A')
  ),
  'installed-absent': md('InstalledA', 'Installed A'),
  'installed-null': { 'installed.json': 'null\n' },
  'installed-array': { 'installed.json': '[1, "two"]\n' },
  'third-party-appended': files(
    installed(
      installedEntry('InstalledA', 'Installed A'),
      mac('InstalledB', 'Installed B')
    ),
    thirdPartyFile(['InstalledB', 'Linux'], ['ThirdC', 'Windows'])
  ),
  'third-party-only': thirdPartyFile(['ThirdOnly', 'Windows']),
  'third-party-corrupt': files(
    installed(installedEntry('InstalledA', 'Installed A')),
    { 'third-party-installed.json': '[["ThirdA", ' }
  ),
  'third-party-not-array': files(
    installed(installedEntry('InstalledA', 'Installed A')),
    { 'third-party-installed.json': '{"ThirdA": "Windows"}\n' }
  ),
  'third-party-one': thirdPartyFile(['ThirdA', 'Windows']),
  'third-party-two': thirdPartyFile(['ThirdA', 'Windows'], ['ThirdB', 'Mac']),
  'third-party-three': thirdPartyFile(
    ['ThirdA', 'Windows'],
    ['ThirdB', 'Mac'],
    ['ThirdC', 'Linux']
  ),
  'install-state': md(
    'OracleState',
    'Oracle State',
    release('OracleState', 'Mac', 'Windows')
  ),
  'launch-options': files(
    md('LaunchBase', 'Launch Base'),
    md('LaunchNotInstalled', 'Launch Not Installed'),
    md('LaunchManaged', 'Launch Managed', {
      customAttributes: { ThirdPartyManagedApp: attribute('Origin') }
    }),
    md('DlcArgs', 'Dlc Args', {
      customAttributes: { AdditionalCommandLine: attribute('-dlcmode') }
    }),
    md('DlcExecWithArgs', 'Dlc Exec With Args', {
      customAttributes: { AdditionalCommandLine: attribute('-ignored') }
    }),
    md('DlcPlain', 'Dlc Plain'),
    installed(
      installedEntry('LaunchBase', 'Launch Base'),
      installedEntry('LaunchManaged', 'Launch Managed'),
      installedEntry('DlcExec', 'Dlc Exec', { executable: 'Editor.exe' }),
      installedEntry('DlcExecWithArgs', 'Dlc Exec With Args', {
        executable: 'Editor.exe'
      }),
      installedEntry('DlcArgs', 'Dlc Args', { executable: '' }),
      installedEntry('DlcPlain', 'Dlc Plain', { executable: '' }),
      installedEntry('DlcNoMetadata', 'Dlc No Metadata', { executable: '' })
    )
  ),
  'staleness-save-path': files(
    stalenessMetadata(),
    installed(mac('Iris', 'Phoenix Point', { save_path: STALE_SAVE }))
  ),
  'staleness-description-omitted': files(
    stalenessMetadata({ description: undefined }),
    installed(mac('Iris', 'Phoenix Point', { save_path: STALE_SAVE }))
  ),
  'staleness-description-null': files(
    stalenessMetadata({ description: null, shortDescription: null }),
    installed(mac('Iris', 'Phoenix Point', { save_path: STALE_SAVE }))
  )
}

// ---------------------------------------------------------------------------------------------
// Helpers for cases
// ---------------------------------------------------------------------------------------------

const configFile = (rig: LibraryRig, rel: string): string =>
  join(rig.profile.legendaryConfigPath, ...rel.split('/'))

/** A config file's text, or `null` when it does not exist. */
function readConfig(rig: LibraryRig, rel: string): string | null {
  try {
    return readFileSync(configFile(rig, rel), 'utf8')
  } catch {
    return null
  }
}

function writeConfig(rig: LibraryRig, rel: string, text: string): void {
  const target = configFile(rig, rel)
  mkdirSync(join(target, '..'), { recursive: true })
  writeFileSync(target, text)
}

/** Boots the manager as the sidecar does, then reads each app through `getGameInfo` (and so `loadFile`). */
const loadFileCase = (
  branch: string,
  seed: string,
  apps: readonly string[]
): LibraryCase => ({
  id: `library--loadfile--${branch}`,
  fn: 'getGameInfo (loadFile)',
  seed,
  run: async (rig) => {
    await rig.boot()
    for (const app of apps) {
      await rig.call(`getGameInfo(${JSON.stringify(app)})`, () =>
        rig.manager.getGameInfo(app)
      )
    }
  }
})

/** The two steps `init()` runs, without its Mac arch sweep. */
const loadAccountAndInstalled = (rig: LibraryRig): void => {
  rig.manager.loadGamesInAccount()
  rig.manager.refreshInstalled()
}

const refreshInstalledCase = (branch: string, seed: string): LibraryCase => ({
  id: `library--refreshinstalled--${branch}`,
  fn: 'refreshInstalled',
  seed,
  run: async (rig) => {
    await rig.call('refreshInstalled()', () => rig.manager.refreshInstalled())
  }
})

// ---------------------------------------------------------------------------------------------
// Install infos seeded into the install store (synthetic, minimal: what getLaunchOptions reads)
// ---------------------------------------------------------------------------------------------

const installInfo = (
  launchOptions: Json[],
  ownedDlc: { app_name: string; title: string }[]
): unknown => ({
  game: { launch_options: launchOptions, owned_dlc: ownedDlc },
  manifest: { app_name: 'synthetic', disk_size: 1, download_size: 1 }
})

const SAFE_MODE = { name: 'Safe Mode', parameters: '-safe' }
const DLC_EXEC = { app_name: 'DlcExec', title: 'Dlc Exec Title' }
const DLC_ARGS = { app_name: 'DlcArgs', title: 'Dlc Args Title' }
const DLC_PLAIN = { app_name: 'DlcPlain', title: 'Dlc Plain Title' }
const DLC_NO_METADATA = {
  app_name: 'DlcNoMetadata',
  title: 'Dlc No Metadata Title'
}
const DLC_NOT_INSTALLED = {
  app_name: 'DlcNotInstalled',
  title: 'Dlc Not Installed Title'
}
const DLC_EXEC_WITH_ARGS = {
  app_name: 'DlcExecWithArgs',
  title: 'Dlc Exec With Args Title'
}

const launchOptionsCase = (
  branch: string,
  app: string,
  info?: unknown
): LibraryCase => ({
  id: `library--getlaunchoptions--${branch}`,
  fn: 'getLaunchOptions',
  seed: 'launch-options',
  options: {
    setup: (rig) => {
      if (info !== undefined) {
        rig.deps.stores.legendary.installStore.set(app, info as never)
      }
    }
  },
  run: async (rig) => {
    await rig.boot()
    await rig.call(`getLaunchOptions(${JSON.stringify(app)})`, () =>
      rig.manager.getLaunchOptions(app)
    )
  }
})

// ---------------------------------------------------------------------------------------------
// Staleness: one case per title of getGameInfoForceReloadStaleness.test.ts
// ---------------------------------------------------------------------------------------------

/**
 * The titles of the TS staleness test and the cases that cover them. `slug(title)` of the first is 309
 * characters, past a file name's limit, so the case ids are short and `assertCasesCoverTitles` is handed the
 * slugs of the covered titles next to the real ids (after this table is checked against the real titles).
 */
const STALENESS_TITLES: ReadonlyArray<{
  /** A fragment that identifies the title in the test file. */
  match: string
  cases: readonly string[]
}> = [
  {
    match: 'save_path from getGameInfo(appName, true) is STALE',
    cases: ['library--staleness--save-path-stale-until-refresh-installed']
  },
  {
    match: "defaults extra.about.description to '' when %s",
    cases: [
      'library--staleness--description-omitted-defaults-to-empty',
      'library--staleness--description-null-defaults-to-empty'
    ]
  }
]

const descriptionCase = (id: string, seed: string): LibraryCase => ({
  id,
  fn: 'getGameInfo (description default)',
  seed,
  run: async (rig) => {
    loadAccountAndInstalled(rig)
    const info = await rig.call('getGameInfo("Iris", true)', () =>
      rig.manager.getGameInfo('Iris', true)
    )
    return {
      extraAcceptedByLegendaryExtraSchema:
        legendaryGameInfoSchema.shape.extra.safeParse(info?.extra).success
    }
  }
})

const thirdPartyCase = (
  branch: string,
  seed: string,
  steps: (rig: LibraryRig) => Promise<void>
): LibraryCase => ({
  id: `library--thirdparty--${branch}`,
  fn: 'thirdParty',
  seed,
  run: async (rig) => {
    await steps(rig)
    return {
      files: {
        'third-party-installed.json': readConfig(
          rig,
          'third-party-installed.json'
        )
      }
    }
  }
})

const addThirdParty = (rig: LibraryRig, app: string, platform: string) =>
  rig.call(`addInstalledGame(${app}, ${platform})`, () =>
    thirdParty.addInstalledGame(rig.deps.paths, app, platform)
  )

const removeThirdParty = (rig: LibraryRig, app: string) =>
  rig.call(`removeInstalledGame(${app})`, () =>
    thirdParty.removeInstalledGame(rig.deps.paths, app)
  )

// ---------------------------------------------------------------------------------------------
// Cases
// ---------------------------------------------------------------------------------------------

const CASES: readonly LibraryCase[] = [
  // --- loadFile ---------------------------------------------------------------------------
  {
    id: 'library--loadfile--normal-installed-mac',
    fn: 'init, getGameInfo',
    seed: 'normal-game',
    run: async (rig) => {
      await rig.boot()
      await rig.call('getGameInfo("OracleNormal")', () =>
        rig.manager.getGameInfo('OracleNormal')
      )
    }
  },
  loadFileCase('normal-not-installed', 'not-installed-windows', ['OracleWin']),
  loadFileCase('installed-windows', 'installed-windows', ['OracleWin']),
  loadFileCase('install-size-zero', 'install-size-zero', ['OracleWin']),
  loadFileCase('mac-release-not-installed-is-mac-native', 'mac-release', [
    'OracleMac'
  ]),
  loadFileCase(
    'mac-release-installed-windows-is-not-mac-native',
    'mac-release',
    ['OracleMacWin']
  ),
  loadFileCase('dlc-platform-from-base-game', 'dlc', ['OracleDlc']),
  loadFileCase('dlc-own-platform', 'dlc', ['OracleDlcOwn']),
  loadFileCase('dlc-base-game-has-no-platform', 'dlc', [
    'OracleDlcNoBasePlatform'
  ]),
  loadFileCase('dlc-main-game-without-release-info-throws', 'dlc', [
    'OracleDlcBaseNoReleaseInfo'
  ]),
  loadFileCase('ue-skipped', 'ue-skipped', [
    'UeNamespace',
    'UeAssets',
    'UeAssetFormat',
    'UePlugins',
    'UeProjects'
  ]),
  loadFileCase('mods-skipped', 'mods-skipped', ['OracleMod', 'OracleGame']),
  loadFileCase('mobile-only-skipped', 'mobile', [
    'MobileAndroid',
    'MobileIos',
    'MobileBoth'
  ]),
  loadFileCase('mobile-mixed-kept', 'mobile', ['MobileMixed']),
  loadFileCase('mobile-empty-release-info-skipped', 'mobile', [
    'MobileEmptyRelease'
  ]),
  loadFileCase('release-info-without-platform-warns', 'mobile', [
    'MobileNoPlatform'
  ]),
  loadFileCase('custom-attributes-missing-warns', 'custom-attributes-missing', [
    'OracleBare'
  ]),
  loadFileCase('can-run-offline', 'can-run-offline', [
    'OfflineTrue',
    'OfflineFalse',
    'OfflineCapitalised'
  ]),
  loadFileCase('third-party-ea-managed', 'third-party-managed', [
    'ManagedOrigin',
    'ManagedEaApp'
  ]),
  loadFileCase('third-party-ubisoft-managed', 'third-party-managed', [
    'ManagedUbisoft',
    'ManagedUbisoftCased'
  ]),
  loadFileCase('third-party-provider-fallback', 'third-party-managed', [
    'ManagedProvider',
    'ManagedEmptyApp'
  ]),
  loadFileCase('third-party-app-wins-over-provider', 'third-party-managed', [
    'ManagedBoth'
  ]),
  loadFileCase(
    'third-party-other-is-neither-ea-nor-ubisoft',
    'third-party-managed',
    ['ManagedOther']
  ),
  loadFileCase('cloud-save-folder-not-installed', 'cloud-save', [
    'CloudWindows'
  ]),
  loadFileCase('cloud-save-folder-mac-when-installed-on-mac', 'cloud-save', [
    'CloudMacInstalledMac'
  ]),
  loadFileCase(
    'cloud-save-folder-mac-ignored-when-installed-windows',
    'cloud-save',
    ['CloudMacAttributeInstalledWindows']
  ),
  loadFileCase(
    'cloud-save-folder-mac-ignored-when-not-installed',
    'cloud-save',
    ['CloudMacAttributeNotInstalled']
  ),
  loadFileCase('cloud-save-folder-none', 'cloud-save', ['CloudNone']),
  loadFileCase('folder-name', 'folder-name', ['FolderCustom', 'FolderDefault']),
  loadFileCase('art-all-types', 'art-all-types', ['ArtAll']),
  loadFileCase('art-offer-image-types', 'art-offer-images', ['ArtOffer']),
  loadFileCase('art-cover-only', 'art-cover-only', ['ArtCover']),
  loadFileCase('art-square-only', 'art-square-only', ['ArtSquare']),
  loadFileCase('art-store-front-only', 'art-store-front-only', ['ArtStore']),
  loadFileCase('art-logo-only', 'art-logo-only', ['ArtLogo']),
  loadFileCase('art-none-is-fallback', 'art-none', ['ArtNone']),
  loadFileCase('art-key-images-missing', 'art-key-images-missing', [
    'ArtMissing'
  ]),
  loadFileCase('art-first-match-wins', 'art-first-match-wins', ['ArtFirst']),
  loadFileCase('description-null', 'descriptions', ['DescriptionNull']),
  loadFileCase('description-missing', 'descriptions', ['DescriptionMissing']),
  loadFileCase('description-and-short-description', 'descriptions', [
    'DescriptionBoth'
  ]),
  loadFileCase('dlc-item-list-passed-through', 'dlc-item-list', [
    'OracleWithDlc'
  ]),
  {
    id: 'library--loadfile--mac-arch-verdict-recorded',
    fn: 'getGameInfo (loadFile)',
    seed: 'mac-arch',
    options: {
      setup: (rig) => {
        rig.deps.stores.macArch.macArchStore.set('verdicts', {
          'legendary:OracleArch': { mac_arch: '32', checkedAt: 1 }
        })
      }
    },
    run: async (rig) => {
      await rig.boot()
      await rig.call('getGameInfo("OracleArch")', () =>
        rig.manager.getGameInfo('OracleArch')
      )
    }
  },
  loadFileCase('metadata-unparsable-logs-and-skips', 'metadata-unusable', [
    'OracleBroken'
  ]),
  loadFileCase('metadata-key-missing-throws', 'metadata-unusable', [
    'OracleNoMetadataKey'
  ]),
  loadFileCase('categories-missing-throws', 'metadata-unusable', [
    'OracleNoCategories'
  ]),
  loadFileCase('release-info-missing-throws', 'metadata-unusable', [
    'OracleNoRelease'
  ]),

  // --- getGameInfo ------------------------------------------------------------------------
  {
    id: 'library--getgameinfo--not-in-account-warns',
    fn: 'getGameInfo',
    seed: 'normal-game',
    run: async (rig) => {
      await rig.boot()
      await rig.call('getGameInfo("NotInAccount")', () =>
        rig.manager.getGameInfo('NotInAccount')
      )
    }
  },
  {
    id: 'library--getgameinfo--cached-until-force-reload',
    fn: 'getGameInfo',
    seed: 'normal-game',
    run: async (rig) => {
      await rig.boot()
      await rig.call(
        'getGameInfo("OracleNormal")',
        () => rig.manager.getGameInfo('OracleNormal')?.title
      )
      writeConfig(
        rig,
        'metadata/OracleNormal.json',
        metadataFile(
          'OracleNormal',
          'Oracle Normal Renamed',
          release('OracleNormal', 'Mac')
        )
      )
      await rig.call(
        'getGameInfo("OracleNormal") after the file changed',
        () => rig.manager.getGameInfo('OracleNormal')?.title
      )
      await rig.call(
        'getGameInfo("OracleNormal", true)',
        () => rig.manager.getGameInfo('OracleNormal', true)?.title
      )
    }
  },
  {
    id: 'library--getgameinfo--force-reload-of-unreadable-file-keeps-old-entry',
    fn: 'getGameInfo',
    seed: 'normal-game',
    run: async (rig) => {
      await rig.boot()
      await rig.call(
        'getGameInfo("OracleNormal")',
        () => rig.manager.getGameInfo('OracleNormal')?.title
      )
      rmSync(configFile(rig, 'metadata/OracleNormal.json'))
      await rig.call(
        'getGameInfo("OracleNormal", true)',
        () => rig.manager.getGameInfo('OracleNormal', true)?.title
      )
    }
  },
  {
    id: 'library--getgameinfo--force-reload-of-skipped-title-keeps-old-entry',
    fn: 'getGameInfo',
    seed: 'normal-game',
    run: async (rig) => {
      await rig.boot()
      await rig.call(
        'getGameInfo("OracleNormal")',
        () => rig.manager.getGameInfo('OracleNormal')?.title
      )
      writeConfig(
        rig,
        'metadata/OracleNormal.json',
        metadataFile('OracleNormal', 'Oracle Normal', { namespace: 'ue' })
      )
      await rig.call(
        'getGameInfo("OracleNormal", true)',
        () => rig.manager.getGameInfo('OracleNormal', true)?.title
      )
    }
  },

  // --- init, loadGamesInAccount, refreshInstalled -------------------------------------------
  {
    id: 'library--init--loads-account-and-installed-lazily',
    fn: 'init',
    seed: 'init-two-games',
    run: async (rig) => {
      await rig.call('init()', () => rig.boot())
    }
  },
  // --- applyLegendaryMacArch and the Mac arch sweep (91.1-14) ------------------------------------
  {
    id: 'library--applymacarch--cached-and-stored',
    fn: 'applyLegendaryMacArch',
    seed: 'mac-arch',
    options: { setup: seedLibraryStore },
    run: async (rig) => {
      await rig.boot()
      // Loaded into memory, so both the in-memory entry and the stored list are patched, and the push is the
      // in-memory entry. The second verdict replaces the first in place.
      await rig.call('getGameInfo("OracleArch")', () =>
        rig.manager.getGameInfo('OracleArch')
      )
      await rig.call('applyLegendaryMacArch("OracleArch", "32")', () =>
        applyLegendaryMacArch(rig.deps, 'OracleArch', '32')
      )
      await rig.call('applyLegendaryMacArch("OracleArch", "64")', () =>
        applyLegendaryMacArch(rig.deps, 'OracleArch', '64')
      )
    }
  },
  {
    id: 'library--applymacarch--stored-only-pushes-the-old-entry',
    fn: 'applyLegendaryMacArch',
    seed: 'mac-arch',
    options: { setup: seedLibraryStore },
    run: async (rig) => {
      // Not loaded into memory: the stored list is patched and the TS pushes the entry it read BEFORE the
      // patch, so the renderer's copy has no verdict (kept as recorded, D-15).
      await rig.call('applyLegendaryMacArch("OracleArch", "32")', () =>
        applyLegendaryMacArch(rig.deps, 'OracleArch', '32')
      )
    }
  },
  {
    id: 'library--applymacarch--not-in-library',
    fn: 'applyLegendaryMacArch',
    seed: 'mac-arch',
    options: { setup: seedLibraryStore },
    run: async (rig) => {
      await rig.boot()
      // Neither in memory nor stored: nothing is written and nothing is pushed.
      await rig.call('applyLegendaryMacArch("NotThere", "64")', () =>
        applyLegendaryMacArch(rig.deps, 'NotThere', '64')
      )
    }
  },
  {
    id: 'library--init--mac-arch-sweep-applies-verdicts',
    fn: 'init (Mac arch sweep)',
    seed: 'mac-arch-sweep',
    options: {
      setup: (rig) => {
        seedSweepStores(rig)
      },
      processRunner: [
        probeStep('SweepA', 'x86_64 arm64'),
        probeStep('SweepNone', ''),
        probeStep('SweepB', 'x86_64')
      ]
    },
    run: async (rig) => {
      // `init()` schedules the sweep 20 s later on an unref'd timer; run it on a Mac and let it finish. Only
      // the located binary is made up: the probes themselves go through the scripted process runner.
      const mac = jest.replaceProperty(environment, 'isMac', true)
      const locate = jest
        .spyOn(macArchUtils, 'locateMachOCandidates')
        .mockImplementation((installPath, executable) => [
          `${installPath}/Contents/MacOS/${executable ?? 'none'}`
        ])
      jest.useFakeTimers()
      try {
        await rig.call('init()', () => rig.manager.init())
        await jest.advanceTimersByTimeAsync(60_000)
      } finally {
        jest.clearAllTimers()
        jest.useRealTimers()
        locate.mockRestore()
        mac.restore()
      }
      // The verdict the sweep recorded is what a load reads back.
      await rig.call('getGameInfo("SweepA")', () =>
        rig.manager.getGameInfo('SweepA')
      )
      const verdicts = rig.deps.stores.macArch.macArchStore.get('verdicts', {})
      return {
        verdicts: Object.fromEntries(
          Object.entries(verdicts).map(([key, v]) => [key, v.mac_arch])
        )
      }
    }
  },

  {
    id: 'library--loadgamesinaccount--filenames',
    fn: 'loadGamesInAccount',
    seed: 'metadata-dir-files',
    run: async (rig) => {
      await rig.call('loadGamesInAccount()', () =>
        rig.manager.loadGamesInAccount()
      )
    }
  },
  {
    id: 'library--loadgamesinaccount--no-metadata-folder',
    fn: 'loadGamesInAccount',
    seed: 'installed-two-apps',
    run: async (rig) => {
      await rig.call('loadGamesInAccount()', () =>
        rig.manager.loadGamesInAccount()
      )
    }
  },
  refreshInstalledCase('valid-file-keeps-file-order', 'installed-two-apps'),
  refreshInstalledCase('absent-file-is-empty', 'installed-absent'),
  refreshInstalledCase(
    'corrupted-file-logs-and-is-empty',
    'installed-corrupted'
  ),
  refreshInstalledCase('null-json-logs-and-is-empty', 'installed-null'),
  refreshInstalledCase('array-json-is-keyed-by-index', 'installed-array'),
  refreshInstalledCase(
    'third-party-appended-last-wins',
    'third-party-appended'
  ),
  refreshInstalledCase('third-party-only', 'third-party-only'),
  refreshInstalledCase('third-party-corrupt-warns', 'third-party-corrupt'),
  refreshInstalledCase(
    'third-party-not-an-array-warns',
    'third-party-not-array'
  ),
  {
    id: 'library--refreshinstalled--corrupted-after-valid-empties-the-set',
    fn: 'refreshInstalled',
    seed: 'installed-two-apps',
    run: async (rig) => {
      await rig.call('refreshInstalled()', () => rig.manager.refreshInstalled())
      writeConfig(rig, 'installed.json', '{ not json')
      await rig.call('refreshInstalled() after the file was corrupted', () =>
        rig.manager.refreshInstalled()
      )
    }
  },

  // --- installState -------------------------------------------------------------------------
  {
    id: 'library--installstate--true-reloads-with-the-installed-entry',
    fn: 'installState',
    seed: 'install-state',
    run: async (rig) => {
      await rig.boot()
      await rig.call(
        'getGameInfo("OracleState")',
        () => rig.manager.getGameInfo('OracleState')?.is_installed
      )
      writeConfig(
        rig,
        'installed.json',
        installedFile([mac('OracleState', 'Oracle State')])
      )
      await rig.call('refreshInstalled()', () => rig.manager.refreshInstalled())
      await rig.call('installState("OracleState", true)', () =>
        rig.manager.installState('OracleState', true)
      )
      await rig.call('getGameInfo("OracleState")', () =>
        rig.manager.getGameInfo('OracleState')
      )
    }
  },
  {
    id: 'library--installstate--false-clears-the-install',
    fn: 'installState',
    seed: 'normal-game',
    run: async (rig) => {
      await rig.boot()
      await rig.call(
        'getGameInfo("OracleNormal")',
        () => rig.manager.getGameInfo('OracleNormal')?.is_installed
      )
      await rig.call('installState("OracleNormal", false)', () =>
        rig.manager.installState('OracleNormal', false)
      )
      await rig.call('getGameInfo("OracleNormal")', () =>
        rig.manager.getGameInfo('OracleNormal')
      )
    }
  },
  {
    id: 'library--installstate--false-for-an-unloaded-game-throws',
    fn: 'installState',
    seed: 'normal-game',
    run: async (rig) => {
      await rig.boot()
      await rig.call('installState("OracleNormal", false)', () =>
        rig.manager.installState('OracleNormal', false)
      )
    }
  },

  // --- getLaunchOptions ---------------------------------------------------------------------
  launchOptionsCase('not-installed-has-none', 'LaunchNotInstalled'),
  launchOptionsCase(
    'third-party-managed-has-none',
    'LaunchManaged',
    installInfo([SAFE_MODE], [])
  ),
  launchOptionsCase(
    'launch-options-from-cached-install-info',
    'LaunchBase',
    installInfo([SAFE_MODE], [])
  ),
  launchOptionsCase(
    'executable-dlc-is-a-dlc-option',
    'LaunchBase',
    installInfo([SAFE_MODE], [DLC_EXEC])
  ),
  launchOptionsCase(
    'executable-dlc-ignores-additional-command-line',
    'LaunchBase',
    installInfo([], [DLC_EXEC_WITH_ARGS])
  ),
  launchOptionsCase(
    'additional-command-line-dlc-is-a-basic-option',
    'LaunchBase',
    installInfo([], [DLC_ARGS])
  ),
  launchOptionsCase(
    'dlc-without-additional-command-line-is-skipped',
    'LaunchBase',
    installInfo([], [DLC_PLAIN])
  ),
  launchOptionsCase(
    'dlc-metadata-missing-warns-and-is-skipped',
    'LaunchBase',
    installInfo([], [DLC_NO_METADATA])
  ),
  launchOptionsCase(
    'dlc-not-installed-is-skipped',
    'LaunchBase',
    installInfo([SAFE_MODE], [DLC_NOT_INSTALLED])
  ),
  launchOptionsCase(
    'every-kind-of-dlc-in-owned-order',
    'LaunchBase',
    installInfo(
      [SAFE_MODE],
      [
        DLC_ARGS,
        DLC_NOT_INSTALLED,
        DLC_EXEC,
        DLC_PLAIN,
        DLC_NO_METADATA,
        DLC_EXEC_WITH_ARGS
      ]
    )
  ),

  // --- thirdParty ---------------------------------------------------------------------------
  thirdPartyCase('add-creates-the-file', 'normal-game', async (rig) => {
    await addThirdParty(rig, 'ThirdNew', 'Windows')
  }),
  thirdPartyCase('add-appends-to-the-file', 'third-party-two', async (rig) => {
    await addThirdParty(rig, 'ThirdC', 'Linux')
  }),
  thirdPartyCase(
    'add-twice-duplicates-the-entry',
    'third-party-one',
    async (rig) => {
      await addThirdParty(rig, 'ThirdA', 'Windows')
      await addThirdParty(rig, 'ThirdA', 'Windows')
    }
  ),
  thirdPartyCase(
    'add-to-a-corrupt-file-overwrites-it',
    'third-party-corrupt',
    async (rig) => {
      await addThirdParty(rig, 'ThirdNew', 'Mac')
    }
  ),
  thirdPartyCase(
    'remove-the-middle-entry',
    'third-party-three',
    async (rig) => {
      await removeThirdParty(rig, 'ThirdB')
    }
  ),
  thirdPartyCase('remove-the-first-entry', 'third-party-three', async (rig) => {
    await removeThirdParty(rig, 'ThirdA')
  }),
  thirdPartyCase('remove-the-last-entry', 'third-party-three', async (rig) => {
    await removeThirdParty(rig, 'ThirdC')
  }),
  thirdPartyCase('remove-the-only-entry', 'third-party-one', async (rig) => {
    await removeThirdParty(rig, 'ThirdA')
  }),
  thirdPartyCase(
    'remove-an-absent-app-drops-the-last-entry',
    'third-party-two',
    async (rig) => {
      await removeThirdParty(rig, 'NotThere')
    }
  ),
  thirdPartyCase(
    'remove-from-an-absent-file-writes-an-empty-list',
    'normal-game',
    async (rig) => {
      await removeThirdParty(rig, 'ThirdA')
    }
  ),
  thirdPartyCase(
    'remove-from-a-corrupt-file-empties-it',
    'third-party-corrupt',
    async (rig) => {
      await removeThirdParty(rig, 'ThirdA')
    }
  ),
  thirdPartyCase(
    'get-installed-games-shape',
    'third-party-two',
    async (rig) => {
      await rig.call('getInstalledGames()', () =>
        thirdParty.getInstalledGames(rig.deps.paths)
      )
    }
  ),
  thirdPartyCase(
    'add-then-refresh-installed-lists-it',
    'installed-two-apps',
    async (rig) => {
      await addThirdParty(rig, 'ThirdNew', 'Windows')
      await rig.call('refreshInstalled()', () => rig.manager.refreshInstalled())
    }
  ),

  // --- staleness (getGameInfoForceReloadStaleness.test.ts) -----------------------------------
  {
    id: 'library--staleness--save-path-stale-until-refresh-installed',
    fn: 'getGameInfo (forceReload)',
    seed: 'staleness-save-path',
    run: async (rig) => {
      loadAccountAndInstalled(rig)
      writeConfig(
        rig,
        'installed.json',
        installedFile([mac('Iris', 'Phoenix Point', { save_path: FRESH_SAVE })])
      )
      await rig.call(
        'getGameInfo("Iris", true) after installed.json changed',
        () => rig.manager.getGameInfo('Iris', true)?.save_path
      )
      await rig.call('refreshInstalled()', () => rig.manager.refreshInstalled())
      await rig.call(
        'getGameInfo("Iris", true) after refreshInstalled',
        () => rig.manager.getGameInfo('Iris', true)?.save_path
      )
    }
  },
  descriptionCase(
    'library--staleness--description-omitted-defaults-to-empty',
    'staleness-description-omitted'
  ),
  descriptionCase(
    'library--staleness--description-null-defaults-to-empty',
    'staleness-description-null'
  )
]

const runCase = async (c: LibraryCase) => {
  const seedDir = writeOrCheckSeed(SLICE, c.seed, SEEDS[c.seed] ?? {})
  await withLibraryRig({ ...c.options, seedDir }, async (rig) => {
    const extra = (await c.run(rig)) ?? {}
    writeOrCompareGolden(SLICE, c.id, {
      case: c.id,
      fn: c.fn,
      seed: c.seed,
      ...rig.record(extra)
    })
  })
}

describe('legendary library oracle (disk readers)', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    await runCase(c)
  })

  it('the tracer case records an installed Mac game', async () => {
    await withLibraryRig(
      {
        seedDir: writeOrCheckSeed(
          SLICE,
          'normal-game',
          SEEDS['normal-game'] ?? {}
        )
      },
      async (rig) => {
        await rig.boot()
        const info = rig.manager.getGameInfo('OracleNormal')
        expect(info?.is_installed).toBe(true)
        expect(info?.is_mac_native).toBe(true)
        expect(info?.install.install_path).toBe(
          '/Applications/Oracle Games/Oracle Normal'
        )
      }
    )
  })

  it('the removal of an absent third-party app drops the last entry (D-20)', async () => {
    await withLibraryRig(
      {
        seedDir: writeOrCheckSeed(
          SLICE,
          'third-party-two',
          SEEDS['third-party-two'] ?? {}
        )
      },
      async (rig) => {
        await thirdParty.removeInstalledGame(rig.deps.paths, 'NotThere')
        expect(
          JSON.parse(readConfig(rig, 'third-party-installed.json') ?? 'null')
        ).toEqual([['ThirdA', 'Windows']])
      }
    )
  })

  it('has the vacuous-pass guards', () => {
    const ids = CASES.map((c) => c.id)
    syncManifest(SLICE, ids, LIBRARY_FLOOR)
    syncSeeds(
      SLICE,
      CASES.map((c) => c.seed)
    )
    assertManifest(SLICE, ids, LIBRARY_FLOOR)
  })

  it('an empty case list fails the floor', () => {
    expectEmptyCasesToFail(SLICE, LIBRARY_FLOOR)
  })

  it('every case runs over a seed this file builds, and every seed has a case', () => {
    for (const c of CASES) expect(SEEDS[c.seed]).toBeDefined()
    expect(
      Object.keys(SEEDS).filter((id) => !CASES.some((c) => c.seed === id))
    ).toEqual([])
  })

  it('every title of getGameInfoForceReloadStaleness.test.ts has a named case', () => {
    const titles = tsTestTitles(STALENESS_TEST_FILE)
    const ids = new Set(CASES.map((c) => c.id))
    const covered: string[] = []
    for (const title of titles) {
      const rows = STALENESS_TITLES.filter((row) => title.includes(row.match))
      // One row per title, and every case it names exists.
      expect(rows).toHaveLength(1)
      for (const id of rows[0]?.cases ?? []) expect(ids.has(id)).toBe(true)
      covered.push(slug(title))
    }
    // A row that matches no title would hide a rename.
    for (const row of STALENESS_TITLES) {
      expect(titles.some((title) => title.includes(row.match))).toBe(true)
    }
    assertCasesCoverTitles([...ids, ...covered], titles, {})
  })
})
