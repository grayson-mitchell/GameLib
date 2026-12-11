/**
 * The GOG install-family oracle (92-11, D-13, D-15, D-18): the real `GOGGame` install, update, repair, import, move and
 * uninstall, the real `setup` and the real redist element, recorded from the deployed TypeScript as `golden/install/<case>.json`
 * in the `gamelib-gog` fixtures. 92-16 replays `setup--` and `redist--`, 92-21 `install--` and `update--`, 92-23 the rest.
 *
 * Every case runs over `gogOracle/installRig.ts`: a fresh fake HOME, the scripted gogdl runner (real transcripts of 92-05 and
 * 92-07 where there are some, synthetic and labelled where there are not, D-05), the recorded HTTP exchange of 92-07 for the
 * builds call, and recording seams for `spawnAsync`, the process runner, the wine command runner, the dialogs, the notifications,
 * the download queue and the safety channels. Nothing is spawned and nothing leaves the profile (D-18).
 *
 * The case shape is the one 92-06 documents (`family`, `case`, `platform`, `entry`, `input`, `reply`, `runnerCalls`, `delivered`,
 * `result`, `rust`, `http`, `threw`, `replyNote`) plus the rig's fields: `spawns` (a batched elevated launch's decoded script
 * lines in `script`), `processRuns`, `wine`, `dialogs`, `notifications`, `queue`, `statusUpdates`, `bus`, `logs`, `storeWrites`,
 * `installed` (`before` and `after`), `disk` (relative file lists with sizes) and the ordered `timeline`.
 *
 * `input.hostPath: 'posix'` marks a win32 case: the TypeScript joins its paths with the host's `path`, so the recorded paths use
 * `/`; the Rust port compares after its own separator mapping.
 *
 * Quirks recorded as they are (D-15, D-20), owed to 92-21 and 92-23, each labelled `input.quirk`:
 *   (a) an aborted update answers `done`;
 *   (b) a `folder_name` of `''` is an error that follows a finished download and carries no error text;
 *   (c) the redist push is not awaited.
 *
 * `GAMELIB_WRITE_GOG_GOLDEN=1` writes the goldens and the manifest; the default compares.
 */
import { chmodSync, mkdirSync, readFileSync } from 'fs'
import { join } from 'path'
import {
  assertManifest,
  expectEmptyCasesToFail,
  loadTranscript,
  syncManifest,
  writeOrCompareGolden,
  type OraclePlatform
} from 'backend/testUtils/gogOracle/harness'
import type { RunnerScriptStep } from 'backend/testUtils/gogOracle/scriptedRunner'
import { loadRecordedExchanges } from 'backend/testUtils/gogOracle/scriptedHttp'
import {
  authStep,
  BRANCH_SENTINEL,
  guardInstallTokens,
  INSTALL_APP,
  withGogInstallRig,
  type InstallRig,
  type InstallRigOptions,
  type Layout
} from 'backend/testUtils/gogOracle/installRig'
import setup from 'backend/storeManagers/gog/setup'
import {
  checkForRedistUpdates,
  createRedistDMQueueElement
} from 'backend/storeManagers/gog/redist'
import {
  RUST_ENGINE_LAUNCH_END,
  RUST_ENGINE_LAUNCH_SELECT,
  RUST_ENGINE_LAUNCH_SETTINGS_GET
} from 'common/types/sidecarTransport'
import type { GogGameInfo } from 'common/types/gog'

const FAMILY = 'install'
/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const INSTALL_FLOOR = 72

const FIXTURES = join(
  __dirname,
  '..',
  '..',
  '..',
  '..',
  '..',
  '..',
  'src-tauri',
  'crates',
  'gamelib-gog',
  'tests',
  'fixtures'
)

const MAC_FOLDER = 'Hero_of_the_Kingdom_TLT3.app'
const WINDOWS_APP = '1542190742'
const WINDOWS_FOLDER = 'Bloody Hell'

interface InstallCase {
  /** `<flow>--<platform>--<variant>` */
  id: string
  platform: OraclePlatform
  entry: string
  /** What the case was given (path-normalised into the golden). */
  input: Record<string, unknown>
  rig: Omit<InstallRigOptions, 'platform'>
  runner?: readonly RunnerScriptStep[]
  http?: boolean
  prepare?: (rig: InstallRig) => void
  call: (rig: InstallRig) => unknown
  replyNote: string
  /** Runs after the golden is written, even when the case threw (a restored permission). */
  cleanup?: (rig: InstallRig) => void
}

// ---------------------------------------------------------------------------------------------
// Replies
// ---------------------------------------------------------------------------------------------

const REAL = 'real transcript of 92-05 / 92-07'
const SYNTHETIC = 'synthetic reply (D-05)'

const transcript = (subcommand: string, name: string): RunnerScriptStep => ({
  subcommand,
  reply: { transcript: name }
})

const exited = (
  subcommand: string,
  stdout: string,
  code = 0,
  stderr = ''
): RunnerScriptStep => ({
  subcommand,
  reply: {
    source: 'synthetic',
    chunks: [
      ...(stdout === '' ? [] : [{ pipe: 'stdout' as const, text: stdout }]),
      ...(stderr === '' ? [] : [{ pipe: 'stderr' as const, text: stderr }])
    ],
    exit: { code, signal: null }
  }
})

const aborted = (subcommand: string): RunnerScriptStep => ({
  subcommand,
  reply: { abort: true }
})

/** The real `info` stdout of a transcript, as an object. */
function infoOf(name: string): Record<string, unknown> {
  const text = loadTranscript(name)
    .chunks.filter((chunk) => chunk.pipe === 'stdout')
    .map((chunk) => chunk.text)
    .join('')
  return JSON.parse(text) as Record<string, unknown>
}

/** The capture title's real `info`, changed in one field (synthetic: D-05). */
const infoWith = (change: Record<string, unknown>): RunnerScriptStep =>
  exited(
    'info',
    `${JSON.stringify({ ...infoOf('info-capture-title'), ...change })}\n`
  )

const macInfo = (): RunnerScriptStep => transcript('info', 'info-capture-title')
const windowsInfo = (): RunnerScriptStep =>
  transcript('info', 'info-1542190742-windows')

const HTTP_BUILDS = loadRecordedExchanges(
  join(FIXTURES, 'recorded', 'real', 'builds-capture-title')
)

const MAC_GAME = { installFolder: MAC_FOLDER, folderName: MAC_FOLDER }
const WIN_GAME = {
  appName: WINDOWS_APP,
  title: 'Bloody Hell',
  installFolder: WINDOWS_FOLDER,
  folderName: WINDOWS_FOLDER
}

/** An installed Mac native record of the capture title. */
const INSTALLED_MAC = {
  platform: 'osx',
  version: '1.0.12',
  buildId: '59717408887793011',
  versionEtag: '"db527b50f7c94def6a59731f9d671e2e"'
} as const

const INSTALLED_WINDOWS = {
  platform: 'windows',
  appName: WINDOWS_APP,
  version: '1.0',
  buildId: '42'
} as const

const MAC_FILES = { 'Contents/Info.plist': 'plist', 'Contents/MacOS/game': 'x' }

const installArgs = (rig: InstallRig, extra: Record<string, unknown> = {}) => ({
  path: rig.gamesRoot,
  installDlcs: [],
  platformToInstall: 'Mac' as const,
  installLanguage: 'en-US',
  ...extra
})

const callCase = (
  id: string,
  platform: OraclePlatform,
  entry: string,
  body: Omit<InstallCase, 'id' | 'platform' | 'entry' | 'replyNote'> & {
    replyNote?: string
  }
): InstallCase => ({
  id,
  platform,
  entry,
  replyNote: REAL,
  ...body
})

// ---------------------------------------------------------------------------------------------
// install
// ---------------------------------------------------------------------------------------------

const installMac = (
  variant: string,
  body: Omit<InstallCase, 'id' | 'platform' | 'entry' | 'replyNote'> & {
    replyNote?: string
  }
): InstallCase =>
  callCase(`install--darwin--${variant}`, 'darwin', 'GOGGame.install', body)

const INSTALL_CASES: InstallCase[] = [
  installMac('capture-title', {
    input: { platformToInstall: 'Mac', installLanguage: 'en-US' },
    rig: { game: { installFolder: MAC_FOLDER } },
    runner: [
      authStep(),
      transcript('download', 'install-capture-title'),
      macInfo()
    ],
    prepare: (rig) =>
      rig.put(join(rig.installPath, 'Contents/Info.plist'), 'x'),
    call: (rig) => rig.game.install(installArgs(rig))
  }),
  installMac('interrupted', {
    // The download was killed at about 20 %: gogdl exits 241 and the parser had folded the percent.
    input: { platformToInstall: 'Mac', installLanguage: 'en-US' },
    rig: { game: { installFolder: MAC_FOLDER } },
    runner: [authStep(), transcript('download', 'install-interrupted')],
    call: (rig) => rig.game.install(installArgs(rig))
  }),
  installMac('resumed', {
    input: { platformToInstall: 'Mac', installLanguage: 'en-US' },
    rig: { game: { installFolder: MAC_FOLDER } },
    runner: [authStep(), transcript('download', 'install-resumed'), macInfo()],
    prepare: (rig) =>
      rig.put(join(rig.installPath, 'Contents/Info.plist'), 'x'),
    call: (rig) => rig.game.install(installArgs(rig))
  }),
  installMac('folder-name-empty', {
    // Quirk (b): the download finished and the answer is an error with no text.
    input: {
      platformToInstall: 'Mac',
      installLanguage: 'en-US',
      quirk:
        'b: folder_name is empty, error after a finished download, no error text'
    },
    rig: { game: { installFolder: MAC_FOLDER } },
    runner: [
      authStep(),
      transcript('download', 'install-capture-title'),
      infoWith({ folder_name: '' })
    ],
    replyNote: 'real download, synthetic info with folder_name empty (D-05)',
    call: (rig) => rig.game.install(installArgs(rig))
  }),
  installMac('private-branch-password', {
    input: {
      platformToInstall: 'Mac',
      installLanguage: 'en-US',
      branch: 'testing',
      build: '1234',
      branchPassword: 'stored'
    },
    rig: { game: { installFolder: MAC_FOLDER }, branchPassword: true },
    runner: [
      authStep(),
      transcript('download', 'install-capture-title'),
      macInfo()
    ],
    prepare: (rig) =>
      rig.put(join(rig.installPath, 'Contents/Info.plist'), 'x'),
    call: (rig) =>
      rig.game.install(installArgs(rig, { branch: 'testing', build: '1234' }))
  }),
  installMac('abort', {
    input: { platformToInstall: 'Mac', installLanguage: 'en-US' },
    rig: { game: { installFolder: MAC_FOLDER } },
    runner: [authStep(), aborted('download')],
    replyNote: 'the run ended by its abort id',
    call: (rig) => rig.game.install(installArgs(rig))
  }),
  installMac('no-credentials', {
    input: { platformToInstall: 'Mac', installLanguage: 'en-US', user: false },
    rig: { user: false, game: { installFolder: MAC_FOLDER } },
    runner: [exited('auth', '', 1, 'Not logged in')],
    replyNote: 'synthetic failing auth (D-05)',
    call: (rig) => rig.game.install(installArgs(rig))
  }),
  installMac('download-error', {
    input: { platformToInstall: 'Mac', installLanguage: 'en-US' },
    rig: { game: { installFolder: MAC_FOLDER } },
    runner: [authStep(), exited('download', '', 1, 'disk full')],
    replyNote: SYNTHETIC,
    call: (rig) => rig.game.install(installArgs(rig))
  }),
  installMac('info-unreadable', {
    input: { platformToInstall: 'Mac', installLanguage: 'en-US' },
    rig: { game: { installFolder: MAC_FOLDER } },
    runner: [
      authStep(),
      transcript('download', 'install-capture-title'),
      exited('info', 'not json')
    ],
    replyNote: 'real download, synthetic info that is not JSON (D-05)',
    call: (rig) => rig.game.install(installArgs(rig))
  }),
  installMac('info-unknown-app', {
    // The real `info` of a product gogdl does not know: the download finished and the install info is undefined.
    input: { platformToInstall: 'Mac', installLanguage: 'en-US' },
    rig: { game: { installFolder: MAC_FOLDER } },
    runner: [
      authStep(),
      transcript('download', 'install-capture-title'),
      transcript('info', 'info-unknown-app')
    ],
    call: (rig) => rig.game.install(installArgs(rig))
  }),
  installMac('dlcs-build-workers', {
    input: {
      platformToInstall: 'Mac',
      installLanguage: 'de-DE',
      installDlcs: ['111', '222'],
      build: '99',
      branch: 'b',
      maxWorkers: 4
    },
    rig: { game: { installFolder: MAC_FOLDER }, settings: { maxWorkers: 4 } },
    runner: [
      authStep(),
      transcript('download', 'install-capture-title'),
      macInfo()
    ],
    prepare: (rig) =>
      rig.put(join(rig.installPath, 'Contents/Info.plist'), 'x'),
    call: (rig) =>
      rig.game.install(
        installArgs(rig, {
          installDlcs: ['111', '222'],
          installLanguage: 'de-DE',
          build: '99',
          branch: 'b'
        })
      )
  }),
  installMac('windows-build', {
    input: { platformToInstall: 'Windows', installLanguage: 'en-US' },
    rig: { game: WIN_GAME },
    runner: [
      authStep(),
      exited('download', '', 0, '[PROGRESS] INFO: = Progress: 100.00 1/1\n'),
      windowsInfo()
    ],
    prepare: (rig) => rig.put(join(rig.installPath, 'game.exe'), 'x'),
    replyNote: 'synthetic download, real info of a Windows build (D-05)',
    call: (rig) =>
      rig.game.install(installArgs(rig, { platformToInstall: 'Windows' }))
  }),
  callCase(
    'install--win32--setup-failure-withdrawal',
    'win32',
    'GOGGame.install',
    {
      // The elevated setup launch fails and the answer is no: the install is withdrawn, the files stay.
      input: {
        platformToInstall: 'Windows',
        installLanguage: 'en-US',
        hostPath: 'posix',
        spawnCodes: [1],
        dialogAnswers: [1]
      },
      rig: { game: WIN_GAME, setupSeed: true },
      runner: [
        authStep(),
        exited('download', '', 0, '[PROGRESS] INFO: = Progress: 100.00 1/1\n'),
        windowsInfo()
      ],
      prepare: (rig) => {
        rig.put(join(rig.installPath, 'game.exe'), 'x')
        rig.scriptSpawn([{ code: 1, stderr: 'x' }])
        rig.scriptDialogs([1])
      },
      replyNote: 'synthetic download, real info of a Windows build (D-05)',
      call: (rig) =>
        rig.game.install(installArgs(rig, { platformToInstall: 'Windows' }))
    }
  ),
  callCase('install--win32--setup-ok', 'win32', 'GOGGame.install', {
    input: {
      platformToInstall: 'Windows',
      installLanguage: 'en-US',
      hostPath: 'posix',
      spawnCodes: [0]
    },
    rig: { game: WIN_GAME, setupSeed: true },
    runner: [
      authStep(),
      exited('download', '', 0, '[PROGRESS] INFO: = Progress: 100.00 1/1\n'),
      windowsInfo()
    ],
    prepare: (rig) => rig.put(join(rig.installPath, 'game.exe'), 'x'),
    replyNote: 'synthetic download, real info of a Windows build (D-05)',
    call: (rig) =>
      rig.game.install(installArgs(rig, { platformToInstall: 'Windows' }))
  }),
  callCase('install--win32--abort', 'win32', 'GOGGame.install', {
    input: {
      platformToInstall: 'Windows',
      installLanguage: 'en-US',
      hostPath: 'posix'
    },
    rig: { game: WIN_GAME },
    runner: [authStep(), aborted('download')],
    replyNote: 'the run ended by its abort id',
    call: (rig) =>
      rig.game.install(installArgs(rig, { platformToInstall: 'Windows' }))
  })
]

// ---------------------------------------------------------------------------------------------
// update and repair
// ---------------------------------------------------------------------------------------------

const updateMac = (
  variant: string,
  body: Omit<InstallCase, 'id' | 'platform' | 'entry' | 'replyNote'> & {
    replyNote?: string
  }
): InstallCase =>
  callCase(`update--darwin--${variant}`, 'darwin', 'GOGGame.update', body)

const INSTALLED_RIG = {
  game: MAC_GAME,
  installed: INSTALLED_MAC,
  files: MAC_FILES
}

const UPDATE_CASES: InstallCase[] = [
  updateMac('capture-title', {
    input: {},
    rig: INSTALLED_RIG,
    runner: [
      authStep(),
      transcript('update', 'update-capture-title'),
      macInfo()
    ],
    http: true,
    call: (rig) => rig.game.update()
  }),
  updateMac('aborted', {
    // Quirk (a): the run ended by its abort id, and the answer is done.
    input: { quirk: 'a: an aborted update answers done' },
    rig: INSTALLED_RIG,
    runner: [authStep(), aborted('update')],
    replyNote: 'the run ended by its abort id',
    call: (rig) => rig.game.update()
  }),
  updateMac('error', {
    input: {},
    rig: INSTALLED_RIG,
    runner: [authStep(), exited('update', '', 1, 'network down')],
    replyNote: SYNTHETIC,
    call: (rig) => rig.game.update()
  }),
  updateMac('no-credentials', {
    input: { user: false },
    rig: { ...INSTALLED_RIG, user: false },
    runner: [exited('auth', '', 1, 'Not logged in')],
    replyNote: 'synthetic failing auth (D-05)',
    call: (rig) => rig.game.update()
  }),
  updateMac('overwrites', {
    input: {
      build: '77',
      branch: 'beta',
      language: 'fr-FR',
      dlcs: ['333'],
      maxWorkers: 2
    },
    rig: { ...INSTALLED_RIG, settings: { maxWorkers: 2 } },
    runner: [
      authStep(),
      transcript('update', 'update-capture-title'),
      macInfo()
    ],
    http: true,
    call: (rig) =>
      rig.game.update({
        build: '77',
        branch: 'beta',
        language: 'fr-FR',
        dlcs: ['333']
      })
  }),
  updateMac('dlcs-emptied', {
    input: { dlcs: [] },
    rig: {
      ...INSTALLED_RIG,
      installed: {
        ...INSTALLED_MAC,
        installedDLCs: ['111'],
        installedWithDLCs: true
      }
    },
    runner: [
      authStep(),
      transcript('update', 'update-capture-title'),
      macInfo()
    ],
    http: true,
    call: (rig) => rig.game.update({ dlcs: [] })
  }),
  updateMac('installed-dlcs-kept', {
    input: {},
    rig: {
      ...INSTALLED_RIG,
      installed: {
        ...INSTALLED_MAC,
        installedDLCs: ['111', '222'],
        installedWithDLCs: true,
        branch: 'beta'
      }
    },
    runner: [
      authStep(),
      transcript('update', 'update-capture-title'),
      macInfo()
    ],
    http: true,
    call: (rig) => rig.game.update()
  }),
  updateMac('gog-redist', {
    input: { app: 'gog-redist' },
    rig: INSTALLED_RIG,
    runner: [exited('redist', '', 0, '')],
    replyNote: SYNTHETIC,
    call: (rig) => rig.profile.game('gog-redist').update()
  }),
  updateMac('gog-redist-dependencies', {
    input: { app: 'gog-redist', dependencies: ['MSVC2017', 'ISI'] },
    rig: { ...INSTALLED_RIG, settings: { maxWorkers: 3 } },
    runner: [exited('redist', '', 0, '')],
    replyNote: SYNTHETIC,
    call: (rig) =>
      rig.profile
        .game('gog-redist')
        .update({ dependencies: ['MSVC2017', 'ISI'] })
  }),
  updateMac('gog-redist-error', {
    input: { app: 'gog-redist' },
    rig: INSTALLED_RIG,
    runner: [exited('redist', '', 1, 'cdn down')],
    replyNote: SYNTHETIC,
    call: (rig) => rig.profile.game('gog-redist').update()
  })
]

const repairMac = (
  variant: string,
  body: Omit<InstallCase, 'id' | 'platform' | 'entry' | 'replyNote'> & {
    replyNote?: string
  }
): InstallCase =>
  callCase(`repair--darwin--${variant}`, 'darwin', 'GOGGame.repair', body)

const REPAIR_CASES: InstallCase[] = [
  repairMac('capture-title', {
    input: {},
    rig: INSTALLED_RIG,
    runner: [authStep(), transcript('repair', 'repair-capture-title')],
    call: (rig) => rig.game.repair()
  }),
  repairMac('no-credentials', {
    input: { user: false },
    rig: { ...INSTALLED_RIG, user: false },
    runner: [exited('auth', '', 1, 'Not logged in')],
    replyNote: 'synthetic failing auth (D-05)',
    call: (rig) => rig.game.repair()
  }),
  repairMac('error', {
    input: {},
    rig: INSTALLED_RIG,
    runner: [authStep(), exited('repair', '', 1, 'manifest missing')],
    replyNote: SYNTHETIC,
    call: (rig) => rig.game.repair()
  }),
  repairMac('dlcs-and-branch-password', {
    input: { branchPassword: 'stored', maxWorkers: 2 },
    rig: {
      ...INSTALLED_RIG,
      branchPassword: true,
      settings: { maxWorkers: 2 },
      installed: {
        ...INSTALLED_MAC,
        installedDLCs: ['111'],
        installedWithDLCs: true
      }
    },
    runner: [authStep(), transcript('repair', 'repair-capture-title')],
    call: (rig) => rig.game.repair()
  }),
  repairMac('abort', {
    input: {},
    rig: INSTALLED_RIG,
    runner: [authStep(), aborted('repair')],
    replyNote: 'the run ended by its abort id',
    call: (rig) => rig.game.repair()
  })
]

// ---------------------------------------------------------------------------------------------
// import
// ---------------------------------------------------------------------------------------------

const importMac = (
  variant: string,
  body: Omit<InstallCase, 'id' | 'platform' | 'entry' | 'replyNote'> & {
    replyNote?: string
  }
): InstallCase =>
  callCase(`import--darwin--${variant}`, 'darwin', 'GOGGame.importGame', body)

const IMPORT_FOLDER = 'imports/Capture Title'
const IMPORT_APP = '1769415595'
const IMPORT_GAME = { appName: IMPORT_APP, title: 'Imported Title' }

const IMPORT_CASES: InstallCase[] = [
  importMac('scratch-copy', {
    input: { folderPath: `<HOME>/${IMPORT_FOLDER}`, appName: IMPORT_APP },
    rig: { game: IMPORT_GAME },
    runner: [
      transcript('import', 'import-scratch-copy'),
      authStep(),
      transcript('info', 'info-1769415595-osx'),
      // The library then restores the gogdl manifest from the same folder with a second import.
      transcript('import', 'import-scratch-copy')
    ],
    http: true,
    call: (rig) => rig.game.importGame(join(rig.profile.home, IMPORT_FOLDER))
  }),
  importMac('empty-folder', {
    input: { folderPath: `<HOME>/${IMPORT_FOLDER}` },
    rig: { game: IMPORT_GAME },
    runner: [transcript('import', 'import-empty-folder')],
    call: (rig) => rig.game.importGame(join(rig.profile.home, IMPORT_FOLDER))
  }),
  importMac('app-id-mismatch', {
    input: { folderPath: `<HOME>/${IMPORT_FOLDER}` },
    rig: { game: MAC_GAME },
    runner: [
      exited(
        'import',
        JSON.stringify({
          appName: '9999999999',
          buildId: '1',
          platform: 'osx',
          installedLanguage: 'en-US',
          installedDlcs: []
        })
      )
    ],
    replyNote: 'synthetic import answer for another product (D-05)',
    call: (rig) => rig.game.importGame(join(rig.profile.home, IMPORT_FOLDER))
  }),
  importMac('unparsable', {
    input: { folderPath: `<HOME>/${IMPORT_FOLDER}` },
    rig: { game: MAC_GAME },
    runner: [exited('import', 'not json')],
    replyNote: SYNTHETIC,
    call: (rig) => rig.game.importGame(join(rig.profile.home, IMPORT_FOLDER))
  }),
  importMac('runner-error', {
    input: { folderPath: `<HOME>/${IMPORT_FOLDER}` },
    rig: { game: MAC_GAME },
    runner: [exited('import', '', 2, 'bad folder')],
    replyNote: SYNTHETIC,
    call: (rig) => rig.game.importGame(join(rig.profile.home, IMPORT_FOLDER))
  }),
  importMac('abort', {
    input: { folderPath: `<HOME>/${IMPORT_FOLDER}` },
    rig: { game: MAC_GAME },
    runner: [aborted('import')],
    replyNote: 'the run ended by its abort id',
    call: (rig) => rig.game.importGame(join(rig.profile.home, IMPORT_FOLDER))
  })
]

// ---------------------------------------------------------------------------------------------
// uninstall
// ---------------------------------------------------------------------------------------------

const LAYOUT = JSON.parse(
  readFileSync(
    join(FIXTURES, 'layouts', 'uninstall-capture-title.json'),
    'utf8'
  )
) as Layout

const uninstallCase = (
  id: string,
  platform: OraclePlatform,
  body: Omit<InstallCase, 'id' | 'platform' | 'entry' | 'replyNote'> & {
    replyNote?: string
  }
): InstallCase => callCase(id, platform, 'GOGGame.uninstall', body)

const KEEP_SAVES_RIG = {
  game: MAC_GAME,
  installed: INSTALLED_MAC,
  files: { ...MAC_FILES, 'saves/slot1.sav': 'save', 'data/a.bin': 'a' }
}

const UNINSTALL_CASES: InstallCase[] = [
  uninstallCase('uninstall--darwin--capture-title-layout', 'darwin', {
    input: { shouldRemovePrefix: false, layout: 'uninstall-capture-title' },
    rig: { game: MAC_GAME, installed: INSTALLED_MAC, layout: LAYOUT },
    replyNote:
      'the 92-07 layout of a real capture; the removal answers are synthetic (D-05)',
    call: (rig) => rig.game.uninstall({ shouldRemovePrefix: false })
  }),
  uninstallCase('uninstall--darwin--not-installed', 'darwin', {
    input: { shouldRemovePrefix: false },
    rig: { game: MAC_GAME },
    call: (rig) => rig.game.uninstall({ shouldRemovePrefix: false }),
    replyNote: 'no installed record'
  }),
  uninstallCase('uninstall--darwin--refused', 'darwin', {
    input: {
      shouldRemovePrefix: false,
      safety: 'check says no: is-protected-root'
    },
    rig: { ...KEEP_SAVES_RIG },
    prepare: (rig) =>
      rig.safety({
        check: () => [
          { id: 'install', verdict: 'no', reason: 'is-protected-root' }
        ]
      }),
    replyNote: 'synthetic safety answer (D-05)',
    call: (rig) => rig.game.uninstall({ shouldRemovePrefix: false })
  }),
  uninstallCase('uninstall--darwin--remove-failed', 'darwin', {
    input: { shouldRemovePrefix: false, safety: 'remove answers failed' },
    rig: { ...KEEP_SAVES_RIG },
    prepare: (rig) => rig.safety({ remove: 'failed' }),
    replyNote: 'synthetic safety answer (D-05)',
    call: (rig) => rig.game.uninstall({ shouldRemovePrefix: false })
  }),
  uninstallCase('uninstall--darwin--keep-saves-around', 'darwin', {
    // A save folder inside the install folder, set in the game's settings: the delete goes around it.
    input: {
      shouldRemovePrefix: false,
      gogSaves: [{ name: 'Saves', location: '<INSTALL>/saves' }]
    },
    rig: {
      ...KEEP_SAVES_RIG,
      gameSettings: {
        gogSaves: [{ name: 'Saves', location: '<INSTALL>/saves' }]
      }
    },
    call: (rig) => rig.game.uninstall({ shouldRemovePrefix: false }),
    replyNote: 'synthetic safety answer (D-05)'
  }),
  uninstallCase('uninstall--darwin--keep-saves-template', 'darwin', {
    // The library entry's cached cloud-save template under the install folder is kept the same way.
    input: {
      shouldRemovePrefix: false,
      saveLocations: [{ name: 'Saves', location: '<?INSTALL?>/saves' }]
    },
    rig: {
      ...KEEP_SAVES_RIG,
      game: {
        ...MAC_GAME,
        saveLocations: [{ name: 'Saves', location: '<?INSTALL?>/saves' }]
      }
    },
    call: (rig) => rig.game.uninstall({ shouldRemovePrefix: false }),
    replyNote: 'synthetic safety answer (D-05)'
  }),
  uninstallCase('uninstall--darwin--keep-saves-root', 'darwin', {
    // A save location that is the install folder itself cannot be kept apart: the whole tree goes, with a warning.
    input: {
      shouldRemovePrefix: false,
      gogSaves: [{ name: 'Saves', location: '<INSTALL>' }]
    },
    rig: {
      ...KEEP_SAVES_RIG,
      gameSettings: { gogSaves: [{ name: 'Saves', location: '<INSTALL>' }] }
    },
    call: (rig) => rig.game.uninstall({ shouldRemovePrefix: false }),
    replyNote: 'synthetic safety answer (D-05)'
  }),
  uninstallCase('uninstall--darwin--keep-saves-unreadable', 'darwin', {
    // A folder on the way to a save folder cannot be listed: nothing more is deleted.
    input: {
      shouldRemovePrefix: false,
      gogSaves: [{ name: 'Saves', location: '<INSTALL>/a/b/saves' }],
      unreadable: 'a'
    },
    rig: {
      ...KEEP_SAVES_RIG,
      files: { ...KEEP_SAVES_RIG.files, 'a/b/saves/x.sav': 'x' },
      gameSettings: {
        gogSaves: [{ name: 'Saves', location: '<INSTALL>/a/b/saves' }]
      }
    },
    prepare: (rig) => chmodSync(join(rig.installPath, 'a'), 0o100),
    cleanup: (rig) => chmodSync(join(rig.installPath, 'a'), 0o755),
    call: (rig) => rig.game.uninstall({ shouldRemovePrefix: false }),
    replyNote: 'synthetic safety answer (D-05)'
  }),
  uninstallCase('uninstall--darwin--unins000-remove-prefix', 'darwin', {
    // Removing the prefix too: the uninstaller is not run in it.
    input: { shouldRemovePrefix: true, uninstaller: 'unins000.exe' },
    rig: {
      game: MAC_GAME,
      installed: { ...INSTALLED_MAC, platform: 'windows' },
      files: { 'unins000.exe': 'x', 'game.exe': 'x' },
      gameSettings: { winePrefix: '<HOME>/prefix' }
    },
    prepare: (rig) => {
      mkdirSync(join(rig.profile.home, 'prefix'), { recursive: true })
    },
    replyNote: 'synthetic wine answers (D-05)',
    call: (rig) => rig.game.uninstall({ shouldRemovePrefix: true })
  }),
  uninstallCase('uninstall--darwin--unins000-wine', 'darwin', {
    // The Windows uninstaller of a bottled install: it runs in the game's own prefix and the delete follows.
    input: { shouldRemovePrefix: false, uninstaller: 'unins000.exe' },
    rig: {
      game: MAC_GAME,
      installed: { ...INSTALLED_MAC, platform: 'windows' },
      files: { 'unins000.exe': 'x', 'game.exe': 'x' },
      gameSettings: { winePrefix: '<HOME>/prefix' }
    },
    prepare: (rig) => {
      mkdirSync(join(rig.profile.home, 'prefix'), { recursive: true })
    },
    replyNote: 'synthetic wine answers (D-05)',
    call: (rig) => rig.game.uninstall({ shouldRemovePrefix: false })
  }),
  uninstallCase('uninstall--win32--unins000-elevated', 'win32', {
    input: { shouldRemovePrefix: false, hostPath: 'posix', spawnCodes: [0] },
    rig: {
      game: MAC_GAME,
      installed: { ...INSTALLED_MAC, platform: 'windows' },
      files: { 'unins000.exe': 'x', 'game.exe': 'x' }
    },
    replyNote: 'synthetic elevated launch answer (D-05)',
    call: (rig) => rig.game.uninstall({ shouldRemovePrefix: false })
  }),
  uninstallCase('uninstall--win32--notice-fails', 'win32', {
    input: { shouldRemovePrefix: false, hostPath: 'posix', noticeThrows: true },
    rig: {
      game: MAC_GAME,
      installed: { ...INSTALLED_MAC, platform: 'windows' },
      files: { 'unins000.exe': 'x', 'game.exe': 'x' }
    },
    prepare: (rig) => rig.failNotifications(),
    replyNote: 'synthetic elevated launch answer (D-05)',
    call: (rig) => rig.game.uninstall({ shouldRemovePrefix: false })
  }),
  uninstallCase('uninstall--win32--declined', 'win32', {
    input: { shouldRemovePrefix: false, hostPath: 'posix', spawnCodes: [1] },
    rig: {
      game: MAC_GAME,
      installed: { ...INSTALLED_MAC, platform: 'windows' },
      files: { 'unins000.exe': 'x', 'game.exe': 'x' }
    },
    prepare: (rig) => rig.scriptSpawn([{ code: 1, stderr: 'declined' }]),
    replyNote: 'synthetic elevated launch answer (D-05)',
    call: (rig) => rig.game.uninstall({ shouldRemovePrefix: false })
  })
]

// ---------------------------------------------------------------------------------------------
// move
// ---------------------------------------------------------------------------------------------

const moveCase = (
  id: string,
  platform: OraclePlatform,
  body: Omit<InstallCase, 'id' | 'platform' | 'entry' | 'replyNote'> & {
    replyNote?: string
  }
): InstallCase =>
  callCase(id, platform, 'GOGGame.moveInstall', {
    replyNote: 'synthetic process answers (D-05)',
    ...body
  })

const MOVE_TO = 'moved'

const MOVE_CASES: InstallCase[] = [
  moveCase('move--darwin--gnu-rsync', 'darwin', {
    input: { newInstallPath: `<HOME>/${MOVE_TO}`, rsync: 'GNU' },
    rig: INSTALLED_RIG,
    prepare: (rig) => {
      rig.scriptProcess([
        { code: 0, stdout: 'rsync  version 3.2.7  protocol version 31' }
      ])
      rig.scriptSpawn([{ code: 0 }, { code: 0 }])
    },
    call: (rig) => rig.game.moveInstall(join(rig.profile.home, MOVE_TO))
  }),
  moveCase('move--darwin--openrsync', 'darwin', {
    input: { newInstallPath: `<HOME>/${MOVE_TO}`, rsync: 'openrsync' },
    rig: INSTALLED_RIG,
    prepare: (rig) => {
      rig.scriptProcess([{ code: 0, stdout: 'openrsync: protocol version 29' }])
      rig.scriptSpawn([{ code: 0 }, { code: 0 }])
    },
    call: (rig) => rig.game.moveInstall(join(rig.profile.home, MOVE_TO))
  }),
  moveCase('move--darwin--no-rsync', 'darwin', {
    input: { newInstallPath: `<HOME>/${MOVE_TO}`, rsync: 'absent' },
    rig: INSTALLED_RIG,
    prepare: (rig) => {
      rig.scriptProcess([{ code: 127 }])
      rig.scriptSpawn([{ code: 0 }])
    },
    call: (rig) => rig.game.moveInstall(join(rig.profile.home, MOVE_TO))
  }),
  moveCase('move--darwin--rsync-partial-transfer', 'darwin', {
    input: { newInstallPath: `<HOME>/${MOVE_TO}`, rsync: 'GNU', exit: 23 },
    rig: INSTALLED_RIG,
    prepare: (rig) => {
      rig.scriptProcess([{ code: 0, stdout: 'rsync  version 3.2.7' }])
      rig.scriptSpawn([{ code: 23, stderr: 'partial transfer' }])
    },
    call: (rig) => rig.game.moveInstall(join(rig.profile.home, MOVE_TO))
  }),
  moveCase('move--darwin--probe-times-out', 'darwin', {
    input: { newInstallPath: `<HOME>/${MOVE_TO}`, rsync: 'timed out' },
    rig: INSTALLED_RIG,
    prepare: (rig) => {
      rig.scriptProcess([{ code: 0, timedOut: true }])
      rig.scriptSpawn([{ code: 0 }])
    },
    call: (rig) => rig.game.moveInstall(join(rig.profile.home, MOVE_TO))
  }),
  moveCase('move--darwin--mv-fails', 'darwin', {
    input: { newInstallPath: `<HOME>/${MOVE_TO}`, rsync: 'absent', exit: 1 },
    rig: INSTALLED_RIG,
    prepare: (rig) => {
      rig.scriptProcess([{ code: 127 }])
      rig.scriptSpawn([{ code: 1, stderr: 'mv failed' }])
    },
    call: (rig) => rig.game.moveInstall(join(rig.profile.home, MOVE_TO))
  }),
  moveCase('move--win32--robocopy', 'win32', {
    input: { newInstallPath: `<HOME>/${MOVE_TO}`, hostPath: 'posix' },
    rig: {
      game: MAC_GAME,
      installed: { ...INSTALLED_MAC, platform: 'windows' },
      files: MAC_FILES,
      setupSeed: true
    },
    prepare: (rig) => rig.scriptSpawn([{ code: 1 }]),
    call: (rig) => rig.game.moveInstall(join(rig.profile.home, MOVE_TO))
  }),
  moveCase('move--win32--robocopy-exit-0', 'win32', {
    // robocopy's exit 0 means nothing was copied; the TS reads it as the failure arm (it logs an error) and answers done.
    input: {
      newInstallPath: `<HOME>/${MOVE_TO}`,
      hostPath: 'posix',
      quirk:
        'd: moveOnWindows logs Finished for a non-zero exit and Error for zero'
    },
    rig: {
      game: MAC_GAME,
      installed: { ...INSTALLED_MAC, platform: 'windows' },
      files: MAC_FILES,
      setupSeed: true
    },
    prepare: (rig) => rig.scriptSpawn([{ code: 0 }]),
    call: (rig) => rig.game.moveInstall(join(rig.profile.home, MOVE_TO))
  })
]

// ---------------------------------------------------------------------------------------------
// setup
// ---------------------------------------------------------------------------------------------

const SETUP_WIN = {
  game: { installFolder: 'Some Game', folderName: 'Some Game' },
  installed: { ...INSTALLED_WINDOWS, appName: INSTALL_APP },
  files: { 'game.exe': 'x' },
  setupSeed: true
}

const setupWin = (
  variant: string,
  input: Record<string, unknown>,
  prepare: (rig: InstallRig) => void,
  call: (rig: InstallRig) => unknown
): InstallCase =>
  callCase(`setup--win32--${variant}`, 'win32', 'setup', {
    input: { hostPath: 'posix', ...input },
    rig: SETUP_WIN,
    prepare,
    replyNote: 'synthetic elevated launch and dialog answers (D-05)',
    call
  })

const runSetup = (rig: InstallRig, installRedist = true) =>
  setup(rig.profile.deps, rig.appName, undefined, installRedist)

const SETUP_CASES: InstallCase[] = [
  setupWin(
    'one-spawn-interpreter-and-redists',
    { spawnCodes: [0] },
    () => undefined,
    (rig) => runSetup(rig)
  ),
  setupWin(
    'redists-skipped-direct',
    { installRedist: false, spawnCodes: [0] },
    () => undefined,
    (rig) => runSetup(rig, false)
  ),
  setupWin(
    'declined-no-retry',
    { spawnCodes: [1], dialogAnswers: [1] },
    (rig) => {
      rig.scriptSpawn([{ code: 1, stderr: 'x' }])
      rig.scriptDialogs([1])
    },
    (rig) => runSetup(rig)
  ),
  setupWin(
    'try-again',
    { spawnCodes: [1, 0], dialogAnswers: [0] },
    (rig) => {
      rig.scriptSpawn([{ code: 1, stderr: 'x' }, { code: 0 }])
      rig.scriptDialogs([0])
    },
    (rig) => runSetup(rig)
  ),
  setupWin(
    'try-again-twice-then-cancel',
    { spawnCodes: [1, 1], dialogAnswers: [0, 1] },
    (rig) => {
      rig.scriptSpawn([
        { code: 1, stderr: 'x' },
        { code: 1, stderr: 'x' }
      ])
      rig.scriptDialogs([0, 1])
    },
    (rig) => runSetup(rig)
  ),
  setupWin(
    'notice-throws-no-gap',
    { noticeThrows: true },
    (rig) => rig.failNotifications(),
    (rig) => runSetup(rig)
  ),
  setupWin(
    'spawn-rejects',
    { spawnRejects: true },
    (rig) => rig.scriptSpawn([{ code: 0, reject: true }]),
    (rig) => runSetup(rig)
  ),
  callCase('setup--win32--nothing-elevated', 'win32', 'setup', {
    input: { hostPath: 'posix', note: 'no manifest file: nothing is queued' },
    rig: { ...SETUP_WIN, setupSeed: false },
    replyNote: 'no scripted answers',
    call: (rig) => runSetup(rig)
  }),
  callCase('setup--win32--not-a-windows-build', 'win32', 'setup', {
    input: { hostPath: 'posix' },
    rig: {
      ...SETUP_WIN,
      installed: { ...INSTALLED_MAC, appName: INSTALL_APP }
    },
    replyNote: 'no scripted answers',
    call: (rig) => runSetup(rig)
  }),
  callCase('setup--darwin--engine-refused', 'darwin', 'setup', {
    input: { engine: 'refused' },
    rig: { ...SETUP_WIN },
    prepare: (rig) =>
      rig.scriptRust({
        [RUST_ENGINE_LAUNCH_SELECT]: () => ({
          kind: 'refused',
          key: 'engine-1',
          logLines: ['no usable engine']
        })
      }),
    replyNote: 'synthetic engine step answer (D-05)',
    call: (rig) => runSetup(rig)
  }),
  callCase('setup--darwin--engine-use', 'darwin', 'setup', {
    input: { engine: 'use' },
    rig: { ...SETUP_WIN },
    prepare: (rig) =>
      rig.scriptRust({
        [RUST_ENGINE_LAUNCH_SELECT]: () => ({
          kind: 'use',
          key: 'engine-1',
          launchSettings: {},
          logLines: ['using the engine']
        }),
        [RUST_ENGINE_LAUNCH_SETTINGS_GET]: (args) =>
          (args[0] as { stored: unknown }).stored,
        [RUST_ENGINE_LAUNCH_END]: () => undefined
      }),
    replyNote: 'synthetic engine step answer (D-05)',
    call: (rig) => runSetup(rig)
  })
]

// ---------------------------------------------------------------------------------------------
// redist
// ---------------------------------------------------------------------------------------------

const REDIST_ENTRY: GogGameInfo = {
  app_name: 'gog-redist',
  runner: 'gog',
  title: 'Galaxy Common Redistributables',
  canRunOffline: true,
  install: { is_dlc: true },
  is_installed: true,
  art_cover: '',
  art_square: ''
}

const redistCase = (
  variant: string,
  body: Omit<InstallCase, 'id' | 'platform' | 'entry' | 'replyNote'>
): InstallCase =>
  callCase(`redist--darwin--${variant}`, 'darwin', 'redist', {
    replyNote: "no gogdl answer: the element is GameLib's",
    ...body
  })

const REDIST_CASES: InstallCase[] = [
  redistCase('queue-element', {
    input: {},
    rig: { game: MAC_GAME },
    prepare: (rig) => rig.profile.seedLibrary([REDIST_ENTRY]),
    call: (rig) => createRedistDMQueueElement(rig.profile.deps)
  }),
  redistCase('push-adds', {
    // Quirk (c): the push is not awaited, so the case settles after it.
    input: { quirk: 'c: the redist push is not awaited' },
    rig: { game: MAC_GAME },
    prepare: (rig) => rig.profile.seedLibrary([REDIST_ENTRY]),
    call: async (rig) => {
      const answer = await checkForRedistUpdates(rig.profile.deps)
      await rig.settle()
      return answer ?? null
    }
  }),
  redistCase('push-skips-existing', {
    input: {
      quirk: 'c: the redist push is not awaited',
      queued: ['gog-redist']
    },
    rig: { game: MAC_GAME },
    prepare: (rig) => {
      rig.profile.seedLibrary([REDIST_ENTRY])
      rig.seedQueue([{ params: { appName: 'gog-redist' } }])
    },
    call: async (rig) => {
      const answer = await checkForRedistUpdates(rig.profile.deps)
      await rig.settle()
      return answer ?? null
    }
  }),
  redistCase('offline', {
    input: { online: false },
    rig: { game: MAC_GAME, online: false },
    prepare: (rig) => rig.profile.seedLibrary([REDIST_ENTRY]),
    call: async (rig) => (await checkForRedistUpdates(rig.profile.deps)) ?? null
  })
]

const CASES: InstallCase[] = [
  ...INSTALL_CASES,
  ...UPDATE_CASES,
  ...REPAIR_CASES,
  ...IMPORT_CASES,
  ...UNINSTALL_CASES,
  ...MOVE_CASES,
  ...SETUP_CASES,
  ...REDIST_CASES
]

// ---------------------------------------------------------------------------------------------
// Recording
// ---------------------------------------------------------------------------------------------

async function recordCase(c: InstallCase): Promise<void> {
  await withGogInstallRig(
    async (rig) => {
      try {
        rig.script(c.runner ?? [])
        if (c.http) rig.scriptHttp(HTTP_BUILDS)
        c.prepare?.(rig)
        const outcome = await rig.run(() => c.call(rig))
        await rig.settle()
        const body = rig.golden({
          family: FAMILY,
          id: c.id,
          platform: c.platform,
          entry: c.entry,
          input: c.input,
          outcome,
          replyNote: c.replyNote
        })
        writeOrCompareGolden(FAMILY, c.id, guardInstallTokens(body))
      } finally {
        c.cleanup?.(rig)
      }
    },
    { ...c.rig, platform: c.platform }
  )
}

describe('golden/install: what the GOG install family answers over the lifecycle transcripts', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    await recordCase(c)
  })

  it('has the vacuous-pass guards', () => {
    const ids = CASES.map((c) => c.id)
    syncManifest(FAMILY, ids, INSTALL_FLOOR)
    assertManifest(FAMILY, ids, INSTALL_FLOOR)
  })

  it('an empty case list fails the floor', () => {
    expectEmptyCasesToFail(FAMILY, INSTALL_FLOOR)
  })

  it('every case id is <flow>--<platform>--<variant> of a known flow', () => {
    const flows = new Set([
      'import',
      'install',
      'move',
      'redist',
      'repair',
      'setup',
      'uninstall',
      'update'
    ])
    for (const c of CASES) {
      const [flow, platform] = c.id.split('--')
      expect(flows).toContain(flow)
      expect(platform).toBe(c.platform)
    }
  })

  it('the uninstall requests, with the gogdl manifest, cover exactly the layout entries that are gone', async () => {
    const c = CASES.find(
      (entry) => entry.id === 'uninstall--darwin--capture-title-layout'
    ) as InstallCase
    await withGogInstallRig(
      async (rig) => {
        rig.script(c.runner ?? [])
        const outcome = await rig.run(() => c.call(rig))
        expect(outcome.threw).toBeUndefined()
        const body = rig.golden({
          family: FAMILY,
          id: c.id,
          platform: c.platform,
          entry: c.entry,
          input: c.input,
          outcome,
          replyNote: c.replyNote
        })
        const removal = rig.profile.rust.invocations.find(
          ([channel]) => channel === 'safety_remove_tree'
        )
        const targets = (
          removal?.[1][0] as { targets: Array<{ path: string }> }
        ).targets.map((target) => target.path)
        // The recorded requests carry the profile's placeholders, so the layout paths are put through the same rewrite.
        const manifest = rig.profile.normalise(
          join(rig.profile.gogdlConfigPath, 'manifests', rig.appName)
        )
        const covered = (absolute: string): boolean =>
          absolute === manifest ||
          targets.some(
            (target) => absolute === target || absolute.startsWith(`${target}/`)
          )
        const roots = {
          install: rig.installPath,
          gogdlConfig: rig.profile.gogdlConfigPath
        } as Record<string, string>
        const goneFromAfter = LAYOUT.before.filter(
          (entry) =>
            !LAYOUT.after.some(
              (kept) => kept.root === entry.root && kept.path === entry.path
            )
        )
        const requested = LAYOUT.before.filter((entry) =>
          covered(
            rig.profile.normalise(
              join(roots[entry.root] as string, ...entry.path.split('/'))
            )
          )
        )
        expect(requested).toEqual(goneFromAfter)
        // And the profile agrees: nothing of the layout is left on disk.
        const disk = (
          body as { disk: { install: unknown[]; gogdlConfig: unknown[] } }
        ).disk
        expect(disk.install).toEqual([])
        expect(disk.gogdlConfig).toEqual([])
      },
      { ...c.rig, platform: c.platform }
    )
  })

  it('names the branch password only through the token guard', () => {
    expect(BRANCH_SENTINEL).toMatch(/^gamelib-oracle-/)
    expect(() =>
      guardInstallTokens({ replyNote: BRANCH_SENTINEL, runnerCalls: [] })
    ).toThrow('token leaked into replyNote')
  })
})
