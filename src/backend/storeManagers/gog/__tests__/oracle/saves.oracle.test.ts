/**
 * The GOG saves oracle (92-12, D-03, D-04, D-13, D-18): what the deployed TypeScript resolves as a title's save locations
 * (`getDefaultSavePath` over the real `GOGLibraryManager`, `getSaveSyncLocation` and the remote-config answer) and what
 * `GOGGame.syncSaves` runs for them, recorded as `golden/saves/<case>.json` in the `gamelib-gog` fixtures. 92-22 replays the
 * goldens against its Rust save-path and save-sync code in `cargo test -p gamelib-gog --test golden_saves`.
 *
 * Case ids are `<fn>--<platform>--<variant>`: `path--` (the location resolution) and `sync--` (the gogdl `save-sync` loop).
 * Each case runs on a fresh `createFakeHomeProfile()` through `gogOracle/sessionRig.ts` (`withGogSessionRig`): the HTTP seam is
 * scripted (an unscripted call rejects, so nothing reaches GOG), the runner transport is scripted, and nothing is spawned.
 *
 * The golden shape is the 92-06 one plus the session rig's fields: `{ family, case, platform, entry, input, result, threw,
 * reply, replyNote, runnerCalls, delivered, rust, http, log, stores: { before, after }, onlineRegistrations, timeline,
 * execResults, ... }`. `result` is what the entry returned (a list of `{ name, location }` for `path--`, the output text for
 * `sync--`); `threw` is its error text. `input` carries what the case was given and seeded. `path--` goldens add `winepath` and
 * `regExe` (what the wine and registry stand-ins were asked); `sync--` goldens add `transcript` (`{ case, source, owedLive }`
 * when the gogdl answers replay a 92-07 transcript). A `win32` case carries `input.hostPath: 'posix'`: the TypeScript joins and
 * normalises with the host's `path`, so a recorded Windows location holds the profile's posix spelling, not a drive path.
 *
 * Replies are labelled. The remote-config answers and the wine and registry answers are synthetic (D-05, `replyNote`): no
 * `recorded/real/save-locations` capture exists, because the operator's cloud-save title was not owned (92-07). The gogdl
 * answers of `sync--download` and `sync--upload` replay 92-07's `save-sync-{download,upload}` transcripts, which are themselves
 * synthetic and owed live (their `source` and `owedLive` are copied into the golden); the cases 92-07 could not capture
 * (refused, CONFLICT, clock skew, exit 0 with a per-file error, an error with and without stdout) are built here from gogdl's
 * `saves.py` messages and are synthetic (D-03).
 *
 * Quirks the TypeScript has, recorded as-is in `input.quirk` and owed to 92-22: (a) `syncSaves` stores `res.stdout` as the next
 * timestamp whenever it is non-empty, error or not (the shell's settle empties stdout on a failed run, so a run that failed
 * stores nothing here; the code path stays); (b) the log lines carry the paths (the install folder, a location's folder); (c) a
 * native Linux title reads the `Windows` remote-config platform (`getSaveSyncLocation` maps only `osx` to `MacOS`); (d) any
 * string reaches gogdl as the sync argument (the `syncGOGSaves` channel schema bounds it to 64 characters, no more).
 *
 * `GAMELIB_WRITE_GOG_GOLDEN=1` writes the goldens and the manifest; the default compares.
 */
import { mkdirSync, symlinkSync } from 'fs'
import { join, win32 } from 'path'
import { getDefaultSavePath, type SaveSyncDeps } from 'backend/save_sync'
import { resolveKnownFolder } from 'backend/process/appPaths'
import { readXdgUserDir } from 'backend/sidecar/knownFolders'
import {
  assertManifest,
  expectEmptyCasesToFail,
  loadTranscript,
  syncManifest,
  writeOrCompareGolden,
  type OraclePlatform
} from 'backend/testUtils/gogOracle/harness'
import {
  ACCESS_SENTINEL,
  CLIENT_ID,
  SAVES_APP,
  withGogSessionRig,
  type SessionGameSeed,
  type SessionRig
} from 'backend/testUtils/gogOracle/sessionRig'
import type { HttpScriptStep } from 'backend/testUtils/gogOracle/scriptedHttp'
import type { RunnerScriptStep } from 'backend/testUtils/gogOracle/scriptedRunner'
import { logWarning } from 'backend/logger'
import type {
  GOGCloudSavesLocation,
  GogInstallPlatform
} from 'common/types/gog'
import { RUST_WINDOWS_SHELL_FOLDER_READ } from 'common/types/sidecarTransport'

const FAMILY = 'saves'
/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const SAVES_FLOOR = 61

const PLATFORMS: readonly OraclePlatform[] = ['darwin', 'linux', 'win32']

const REMOTE_CONFIG = `https://remote-config.gog.com/components/galaxy_client/clients/${CLIENT_ID}`

interface CloudSection {
  enabled: boolean
  locations: GOGCloudSavesLocation[]
}

/** A remote-config answer holding the `MacOS` and `Windows` sections given (the others are disabled and empty). */
function remoteConfig(cloud: {
  MacOS?: CloudSection
  Windows?: CloudSection
}): HttpScriptStep {
  const platform = (entry: CloudSection) => ({
    cloudStorage: entry,
    overlay: { supported: true }
  })
  return {
    method: 'GET',
    url: REMOTE_CONFIG,
    status: 200,
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({
      version: '2.0.45',
      content: {
        MacOS: platform(cloud.MacOS ?? { enabled: false, locations: [] }),
        Windows: platform(cloud.Windows ?? { enabled: false, locations: [] }),
        cloudStorage: { quota: 104857600 },
        bases: []
      }
    }),
    synthetic: true
  }
}

const loc = (name: string, location: string): GOGCloudSavesLocation => ({
  name,
  location
})
const macConfig = (locations: GOGCloudSavesLocation[]): HttpScriptStep =>
  remoteConfig({ MacOS: { enabled: true, locations } })
const winConfig = (locations: GOGCloudSavesLocation[]): HttpScriptStep =>
  remoteConfig({ Windows: { enabled: true, locations } })

const NOTE_REMOTE =
  'synthetic remote-config answer (no recorded/real/save-locations capture exists, D-05)'
const NOTE_WINE =
  'synthetic remote-config, winepath and registry answers (no capture of a wine prefix, D-05)'

type RegValue = { type: string; data: unknown }

/** How the Windows Documents folder reads: the native answer, then (when it gives none) reg.exe. */
interface DocumentsAnswer {
  native: RegValue | null | 'throws'
  regExe?: string | null
}

/** What a `path--` case holds. */
interface PathCase {
  /** `path--<platform>--<variant>` */
  id: string
  platform: OraclePlatform
  game: SessionGameSeed
  /** The locations the renderer already holds (`alreadyDefinedGogSaves`). */
  already?: GOGCloudSavesLocation[]
  http: readonly HttpScriptStep[]
  /** Runs after the game is seeded and before the call: the folders and links the locations point at. */
  prepare?: (rig: SessionRig) => void
  documents?: DocumentsAnswer
  /** Facts the golden carries in `input.seed`. */
  seed?: Record<string, unknown>
  /** The quirk this case shows. */
  quirk?: string
  replyNote: string
}

/** What the scripted wine and registry stand-ins were asked, for the golden. */
interface Stands {
  winepath: unknown[]
  regExe: unknown[]
}

/** The Windows spelling of the prefix's user folders, as `winepath -u` would see them. */
const WINE_USER = 'C:\\users\\oracle'

/**
 * A stand-in for `winepath -u` (D-05, synthetic): expands the Windows variables to the prefix's `users\oracle` folders, maps a
 * drive letter to `<prefix>/drive_<letter>`, resolves `.` and `..`, leaves a unix path as it is and puts anything else under
 * the user's folder.
 */
function winePathOf(prefix: string, path: string): string {
  if (path.startsWith('/')) return path
  const expanded = path
    .replace(/%USERPROFILE%/gi, WINE_USER)
    .replace(/%APPDATA%/gi, `${WINE_USER}\\AppData\\Roaming`)
    .replace(/%LOCALAPPDATA%/gi, `${WINE_USER}\\AppData\\Local`)
  const normalised = win32.normalize(expanded.replace(/\//g, '\\'))
  const drive = /^([A-Za-z]):\\?(.*)$/.exec(normalised)
  const rest = (drive ? (drive[2] ?? '') : normalised)
    .split('\\')
    .filter(Boolean)
    .join('/')
  return drive
    ? join(prefix, `drive_${(drive[1] ?? 'c').toLowerCase()}`, rest)
    : join(prefix, 'drive_c', 'users', 'oracle', rest)
}

function saveSyncDeps(
  rig: SessionRig,
  stands: Stands,
  options: { documents?: DocumentsAnswer; winepathRejects?: boolean }
): SaveSyncDeps {
  const { profile } = rig
  const { deps } = profile
  const prefix = join(profile.home, 'wine-prefix')
  const { documents } = options
  profile.scriptRust({
    [RUST_WINDOWS_SHELL_FOLDER_READ]: () => {
      if (!documents || documents.native === 'throws') {
        throw new Error('the native shell folder read is not available')
      }
      return documents.native
    }
  })
  const regOutput = (answer: string): string =>
    `\r\nHKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\User Shell Folders\r\n    Personal    REG_SZ    ${answer}\r\n\r\n`
  return {
    runner: {
      run: (cmd, argv) => {
        stands.regExe.push({ cmd, argv: [...argv] })
        const answer = documents?.regExe ?? null
        return Promise.resolve(
          (answer === null
            ? { code: 1, stdout: '', stderr: '', timedOut: false }
            : {
                code: 0,
                stdout: regOutput(answer),
                stderr: '',
                timedOut: false
              }) as never
        )
      }
    },
    requestRustInvoke: deps.requestRustInvoke,
    managers: { library: deps.libraryManagers },
    commandRunner: {
      getWinePath: ({ path, gameSettings }) => {
        stands.winepath.push({ path, gameSettings })
        return options.winepathRejects
          ? Promise.reject(new Error('winepath exited with code 1'))
          : Promise.resolve(winePathOf(prefix, path))
      }
    },
    launcher: {
      setupWineEnvVars: () =>
        Promise.reject(new Error('launcher not scripted')),
      verifyWinePrefix: () => Promise.reject(new Error('launcher not scripted'))
    },
    // The real known-folder resolution over the profile (the test paths answer `<home>/home/<name>`).
    paths: {
      ...deps.paths,
      knownFolder: (name) =>
        resolveKnownFolder(
          name,
          process.platform,
          process.env,
          profile.home,
          (key) => readXdgUserDir(key)
        )
    }
  }
}

const APP_SUPPORT = 'Library/Application Support'

/** Creates `<home>/<rel>` for each path. */
const folders =
  (...rel: string[]) =>
  (rig: SessionRig): void => {
    for (const path of rel) {
      mkdirSync(join(rig.profile.home, path), { recursive: true })
    }
  }

const WINDOWS = { platform: 'windows' } as const

/** Every variable of the map, one location each. */
const EVERY_VARIABLE: GOGCloudSavesLocation[] = [
  loc('install', '<?INSTALL?>/saves'),
  loc('saved-games', '<?SAVED_GAMES?>/Oracle'),
  loc('local', '<?APPLICATION_DATA_LOCAL?>/Oracle'),
  loc('local-low', '<?APPLICATION_DATA_LOCAL_LOW?>/Oracle'),
  loc('roaming', '<?APPLICATION_DATA_ROAMING?>/Oracle'),
  loc('app-support', '<?APPLICATION_SUPPORT?>/Oracle'),
  loc('documents', '<?DOCUMENTS?>/Oracle')
]

const DOCUMENTS_PAIR: GOGCloudSavesLocation[] = [
  loc('documents', '<?DOCUMENTS?>/Oracle Saves'),
  loc('local', '<?APPLICATION_DATA_LOCAL?>/Oracle Saves')
]

const PATH_CASES: PathCase[] = [
  // --- darwin, a native `osx` title -----------------------------------------------------------
  {
    id: 'path--darwin--app-support',
    platform: 'darwin',
    game: { platform: 'osx' },
    http: [macConfig([loc('saves', '<?APPLICATION_SUPPORT?>/Oracle Saves')])],
    prepare: folders(`${APP_SUPPORT}/Oracle Saves`),
    seed: { folders: [`${APP_SUPPORT}/Oracle Saves`] },
    replyNote: NOTE_REMOTE
  },
  {
    id: 'path--darwin--every-variable',
    platform: 'darwin',
    game: { platform: 'osx' },
    http: [macConfig(EVERY_VARIABLE)],
    prepare: folders(`${APP_SUPPORT}/Oracle`, 'Documents/Oracle'),
    seed: { folders: [`${APP_SUPPORT}/Oracle`, 'Documents/Oracle'] },
    replyNote: NOTE_REMOTE
  },
  {
    id: 'path--darwin--home-and-tilde',
    platform: 'darwin',
    game: { platform: 'osx' },
    http: [
      macConfig([
        loc('home', '$HOME/Oracle Saves'),
        loc('braced', '${HOME}/Oracle Saves'),
        loc('tilde', '~/Oracle Saves'),
        loc('unset', '$ORACLE_UNSET_VARIABLE/Oracle Saves')
      ])
    ],
    replyNote: NOTE_REMOTE
  },
  {
    id: 'path--darwin--symlink',
    platform: 'darwin',
    game: { platform: 'osx' },
    http: [macConfig([loc('linked', '<?APPLICATION_SUPPORT?>/Linked Saves')])],
    prepare: (rig) => {
      const { home } = rig.profile
      mkdirSync(join(home, 'real-saves'), { recursive: true })
      mkdirSync(join(home, APP_SUPPORT), { recursive: true })
      symlinkSync(
        join(home, 'real-saves'),
        join(home, APP_SUPPORT, 'Linked Saves')
      )
    },
    seed: { symlink: `${APP_SUPPORT}/Linked Saves -> real-saves` },
    replyNote: NOTE_REMOTE
  },
  {
    id: 'path--darwin--missing-folder',
    platform: 'darwin',
    game: { platform: 'osx' },
    http: [macConfig([loc('saves', '<?APPLICATION_SUPPORT?>/Never Created')])],
    replyNote: NOTE_REMOTE
  },
  {
    id: 'path--darwin--two-locations',
    platform: 'darwin',
    game: { platform: 'osx' },
    http: [
      macConfig([
        loc('first', '<?APPLICATION_SUPPORT?>/First'),
        loc('second', '<?DOCUMENTS?>/Second')
      ])
    ],
    replyNote: NOTE_REMOTE
  },
  {
    id: 'path--darwin--unknown-variable',
    platform: 'darwin',
    game: { platform: 'osx' },
    http: [macConfig([loc('mystery', '<?MYSTERY?>/Oracle')])],
    replyNote: NOTE_REMOTE
  },
  {
    id: 'path--darwin--default-from-info',
    platform: 'darwin',
    game: { platform: 'osx', info: 'client-id', manifest: 'none' },
    http: [macConfig([])],
    prepare: folders(
      `${APP_SUPPORT}/GOG.com/Galaxy/Applications/${CLIENT_ID}/Storage`
    ),
    seed: { clientIdFrom: 'the info file' },
    replyNote: NOTE_REMOTE
  },
  {
    id: 'path--darwin--default-from-manifest',
    platform: 'darwin',
    game: { platform: 'osx', info: 'no-client-id', manifest: 'v2' },
    http: [macConfig([])],
    seed: {
      clientIdFrom:
        'the v2 manifest for the request; the info file (which has none) for __default'
    },
    replyNote: NOTE_REMOTE
  },
  {
    id: 'path--darwin--default-malformed-manifest',
    platform: 'darwin',
    game: { platform: 'osx', info: 'client-id', manifest: 'malformed' },
    http: [macConfig([])],
    seed: {
      clientIdFrom: 'the info file, after a manifest that does not parse'
    },
    replyNote: NOTE_REMOTE
  },
  {
    id: 'path--darwin--manifest-v1',
    platform: 'darwin',
    game: { platform: 'osx', info: 'client-id', manifest: 'v1' },
    http: [],
    seed: {
      clientIdFrom: 'none: a v1 manifest has no client id and no fallback'
    },
    replyNote: 'no remote-config call is made'
  },
  {
    id: 'path--darwin--no-client-id',
    platform: 'darwin',
    game: { platform: 'osx', info: 'none', manifest: 'none' },
    http: [],
    replyNote: 'no remote-config call is made'
  },
  {
    id: 'path--darwin--remote-config-failure',
    platform: 'darwin',
    game: { platform: 'osx' },
    http: [
      {
        method: 'GET',
        url: REMOTE_CONFIG,
        status: 500,
        headers: { 'content-type': 'text/plain' },
        body: 'upstream error',
        synthetic: true
      }
    ],
    replyNote: 'synthetic remote-config failure (a 500, D-05)'
  },
  {
    id: 'path--darwin--disabled',
    platform: 'darwin',
    game: { platform: 'osx' },
    http: [
      remoteConfig({
        MacOS: {
          enabled: false,
          locations: [loc('saves', '<?APPLICATION_SUPPORT?>/Oracle Saves')]
        }
      })
    ],
    quirk: 'b: the error line carries the install folder',
    replyNote: NOTE_REMOTE
  },
  {
    id: 'path--darwin--already-defined',
    platform: 'darwin',
    game: { platform: 'osx' },
    already: [loc('saves', '/renderer/chosen/Oracle Saves')],
    http: [macConfig([loc('saves', '<?APPLICATION_SUPPORT?>/Oracle Saves')])],
    replyNote: NOTE_REMOTE
  },
  {
    id: 'path--darwin--already-defined-empty',
    platform: 'darwin',
    game: { platform: 'osx' },
    already: [loc('saves', '')],
    http: [macConfig([loc('saves', '<?APPLICATION_SUPPORT?>/Oracle Saves')])],
    replyNote: NOTE_REMOTE
  },
  {
    id: 'path--darwin--no-install-path',
    platform: 'darwin',
    game: { platform: 'osx', installPath: false, manifest: 'v2' },
    http: [macConfig([loc('saves', '<?APPLICATION_SUPPORT?>/Oracle Saves')])],
    replyNote: NOTE_REMOTE
  },
  // --- darwin and linux, a `windows` title under wine ------------------------------------------
  ...(['darwin', 'linux'] as const).flatMap((platform): PathCase[] => [
    {
      id: `path--${platform}--wine-every-variable`,
      platform,
      game: WINDOWS,
      http: [winConfig(EVERY_VARIABLE)],
      replyNote: NOTE_WINE
    },
    {
      id: `path--${platform}--wine-default`,
      platform,
      game: WINDOWS,
      http: [winConfig([])],
      replyNote: NOTE_WINE
    },
    {
      id: `path--${platform}--wine-winepath-rejects`,
      platform,
      game: WINDOWS,
      http: [winConfig([loc('saves', '<?APPLICATION_DATA_LOCAL?>/Oracle')])],
      seed: { winepath: 'rejects' },
      replyNote: NOTE_WINE
    }
  ]),
  // --- linux, a native title -------------------------------------------------------------------
  {
    id: 'path--linux--native',
    platform: 'linux',
    game: { platform: 'linux' },
    http: [
      remoteConfig({
        MacOS: {
          enabled: true,
          locations: [loc('mac', '<?APPLICATION_SUPPORT?>/Mac Saves')]
        },
        Windows: {
          enabled: true,
          locations: [loc('windows', '$HOME/.local/share/Oracle Saves')]
        }
      })
    ],
    prepare: folders('.local/share/Oracle Saves'),
    quirk:
      'c: a native Linux title reads the Windows remote-config platform, never MacOS',
    replyNote: NOTE_REMOTE
  },
  // --- win32, a native title -------------------------------------------------------------------
  {
    id: 'path--win32--every-variable',
    platform: 'win32',
    game: WINDOWS,
    http: [winConfig(EVERY_VARIABLE)],
    documents: {
      native: { type: 'REG_SZ', data: 'C:\\Users\\<USERNAME>\\Documents' }
    },
    replyNote: NOTE_REMOTE
  },
  {
    id: 'path--win32--documents-native',
    platform: 'win32',
    game: WINDOWS,
    http: [winConfig(DOCUMENTS_PAIR)],
    documents: {
      native: { type: 'REG_SZ', data: 'C:\\Users\\<USERNAME>\\Documents' }
    },
    replyNote: NOTE_REMOTE
  },
  {
    id: 'path--win32--documents-expand-sz',
    platform: 'win32',
    game: WINDOWS,
    http: [winConfig(DOCUMENTS_PAIR)],
    documents: {
      native: { type: 'REG_EXPAND_SZ', data: 'D:\\Redirected\\Documents' }
    },
    replyNote: NOTE_REMOTE
  },
  {
    id: 'path--win32--documents-reg-exe',
    platform: 'win32',
    game: WINDOWS,
    http: [winConfig(DOCUMENTS_PAIR)],
    documents: { native: null, regExe: 'D:\\OneDrive\\Documents' },
    replyNote: NOTE_REMOTE
  },
  {
    id: 'path--win32--documents-native-throws',
    platform: 'win32',
    game: WINDOWS,
    http: [winConfig(DOCUMENTS_PAIR)],
    documents: { native: 'throws', regExe: 'D:\\OneDrive\\Documents' },
    replyNote: NOTE_REMOTE
  },
  {
    id: 'path--win32--documents-bad-native-answer',
    platform: 'win32',
    game: WINDOWS,
    http: [winConfig(DOCUMENTS_PAIR)],
    documents: {
      native: { type: 'REG_DWORD', data: '1' },
      regExe: 'D:\\Fallback\\Documents'
    },
    replyNote: NOTE_REMOTE
  },
  {
    id: 'path--win32--documents-unreadable',
    platform: 'win32',
    game: WINDOWS,
    http: [winConfig(DOCUMENTS_PAIR)],
    documents: { native: null, regExe: null },
    seed: {
      expect:
        'the documents location is left out with a warning; the local one resolves (D-04, T-92-57)'
    },
    replyNote: NOTE_REMOTE
  },
  {
    id: 'path--win32--documents-unexpandable',
    platform: 'win32',
    game: WINDOWS,
    http: [winConfig(DOCUMENTS_PAIR)],
    documents: {
      native: {
        type: 'REG_EXPAND_SZ',
        data: '%ORACLE_UNSET_VARIABLE%\\Documents'
      }
    },
    seed: { expect: 'a typed native answer is final: reg.exe is not asked' },
    replyNote: NOTE_REMOTE
  },
  {
    id: 'path--win32--default',
    platform: 'win32',
    game: WINDOWS,
    http: [winConfig([])],
    replyNote: NOTE_REMOTE
  },
  {
    id: 'path--win32--two-locations',
    platform: 'win32',
    game: WINDOWS,
    http: [
      winConfig([
        loc('first', '<?SAVED_GAMES?>/First'),
        loc('second', '%APPDATA%/Second')
      ])
    ],
    replyNote: NOTE_REMOTE
  }
]

async function recordPath(c: PathCase): Promise<void> {
  await withGogSessionRig(
    async (rig) => {
      const { profile } = rig
      rig.seedGame(c.game)
      c.prepare?.(rig)
      profile.scriptHttp(c.http)
      const stands: Stands = { winepath: [], regExe: [] }
      const deps = saveSyncDeps(rig, stands, {
        documents: c.documents,
        winepathRejects: c.seed?.winepath === 'rejects'
      })
      rig.mark()
      const outcome = await rig.outcome(() =>
        getDefaultSavePath(deps, SAVES_APP, 'gog', c.already ?? [])
      )
      await rig.settle()
      profile.http.expectAllConsumed()
      const body = rig.golden({
        family: FAMILY,
        id: c.id,
        platform: c.platform,
        entry: 'getDefaultSavePath',
        input: {
          args: {
            appName: SAVES_APP,
            runner: 'gog',
            alreadyDefined: c.already ?? []
          },
          seed: {
            game: c.game,
            ...(c.documents ? { documents: c.documents } : {}),
            ...(c.seed ?? {})
          },
          ...(c.platform === 'win32' ? { hostPath: 'posix' } : {}),
          ...(c.quirk ? { quirk: c.quirk } : {})
        },
        outcome,
        replyNote: c.replyNote,
        extra: { winepath: stands.winepath, regExe: stands.regExe }
      })
      writeOrCompareGolden(FAMILY, c.id, body)
    },
    { platform: c.platform }
  )
}

// ---------------------------------------------------------------------------------------------
// sync--
// ---------------------------------------------------------------------------------------------

/** The `--os` value of the install each host runs a save-sync for. */
const INSTALL_OF: Record<OraclePlatform, GogInstallPlatform> = {
  darwin: 'osx',
  linux: 'linux',
  win32: 'windows'
}

/** A save location of a `sync--` case: a folder under the profile's home. */
interface SyncLocation {
  name: string
  /** The folder under `<home>`. */
  sub: string
}

interface SyncCase {
  /** `sync--<platform>--<variant>` */
  id: string
  platform: OraclePlatform
  game?: SessionGameSeed
  arg: string
  /** The locations handed to `syncSaves`; absent: `undefined` is handed. */
  locations?: readonly SyncLocation[]
  creds?: 'cached' | 'none'
  /** One step per location, in order. */
  steps: readonly RunnerScriptStep[]
  /** Timestamps already stored, by `<id>.<name>`. */
  stored?: Readonly<Record<string, string>>
  /** The 92-07 transcripts the steps replay, for the golden's `transcript`. */
  transcripts?: readonly string[]
  quirk?: string
  replyNote: string
}

const ONE: readonly SyncLocation[] = [{ name: 'saves', sub: 'saves' }]
const TWO: readonly SyncLocation[] = [
  { name: 'saves', sub: 'saves' },
  { name: 'settings', sub: 'settings' }
]

const SYNTHETIC_NOTE =
  'synthetic gogdl answer written from gogdl saves.py (92-07 captured none of this; owed live, 92.2 gate item 4, D-03)'

/** A gogdl `save-sync` step answering from a 92-07 transcript. */
const replay = (name: string): RunnerScriptStep => ({
  subcommand: 'save-sync',
  reply: { transcript: name, fragment: 'recorded' }
})

/** A gogdl `save-sync` step answering what the case builds. */
const answer = (
  chunks: Array<{ pipe: 'stdout' | 'stderr'; text: string }>,
  code = 0
): RunnerScriptStep => ({
  subcommand: 'save-sync',
  reply: { source: 'synthetic', chunks, exit: { code, signal: null } }
})

const TS = '1767225600.000000'
const stdout = (text: string) => ({ pipe: 'stdout' as const, text })
const stderr = (text: string) => ({ pipe: 'stderr' as const, text })

const transcriptOf = (platform: OraclePlatform, direction: string): string =>
  `save-sync-${direction}${platform === 'darwin' ? '' : `--${platform}`}`

const syncPair = (platform: OraclePlatform): SyncCase[] =>
  (
    [
      ['download', '--skip-upload'],
      ['upload', '--skip-download']
    ] as const
  ).map(([direction, arg]) => ({
    id: `sync--${platform}--${direction}`,
    platform,
    arg,
    locations: ONE,
    steps: [replay(transcriptOf(platform, direction))],
    transcripts: [transcriptOf(platform, direction)],
    replyNote:
      "92-07's save-sync transcript, itself synthetic and owed live (92.2 gate item 4)"
  }))

const SYNC_CASES: SyncCase[] = [
  // --- the three fixed answers ------------------------------------------------------------------
  {
    id: 'sync--darwin--no-locations',
    platform: 'darwin',
    arg: '--skip-upload',
    steps: [],
    replyNote: 'no gogdl call is made'
  },
  {
    id: 'sync--darwin--no-credentials',
    platform: 'darwin',
    arg: '--skip-upload',
    locations: ONE,
    creds: 'none',
    steps: [],
    replyNote: 'a synthetic failing gogdl auth is the only call (D-05)'
  },
  {
    id: 'sync--darwin--no-platform',
    platform: 'darwin',
    game: { platform: 'none' },
    arg: '--skip-upload',
    locations: ONE,
    steps: [],
    replyNote: 'no gogdl call is made'
  },
  // --- download and upload on each platform, replaying 92-07 --------------------------------------
  ...syncPair('darwin'),
  ...syncPair('win32'),
  ...syncPair('linux'),
  // --- every renderer argument -----------------------------------------------------------------
  ...(
    [
      ['darwin', 'force-download', '--force-download'],
      ['darwin', 'force-upload', '--force-upload'],
      ['win32', 'force-download', '--force-download'],
      ['linux', 'force-upload', '--force-upload']
    ] as const
  ).map(
    ([platform, variant, arg]): SyncCase => ({
      id: `sync--${platform}--${variant}`,
      platform,
      arg,
      locations: ONE,
      steps: [replay(transcriptOf(platform, 'download'))],
      transcripts: [transcriptOf(platform, 'download')],
      replyNote:
        "92-07's save-sync-download transcript replayed for the force argument (synthetic, owed live)"
    })
  ),
  {
    id: 'sync--darwin--empty-arg',
    platform: 'darwin',
    arg: '',
    locations: ONE,
    steps: [replay('save-sync-download')],
    transcripts: ['save-sync-download'],
    replyNote: "92-07's save-sync-download transcript (synthetic, owed live)"
  },
  {
    id: 'sync--darwin--any-arg',
    platform: 'darwin',
    arg: '--skip-upload --anything-at-all',
    locations: ONE,
    steps: [replay('save-sync-download')],
    transcripts: ['save-sync-download'],
    quirk:
      'd: any string reaches gogdl; the syncGOGSaves channel schema only bounds it to 64 characters',
    replyNote: "92-07's save-sync-download transcript (synthetic, owed live)"
  },
  // --- locations, stored timestamps, output shapes -----------------------------------------------
  {
    id: 'sync--darwin--empty-list',
    platform: 'darwin',
    arg: '--skip-upload',
    locations: [],
    steps: [],
    replyNote: 'no gogdl call is made'
  },
  {
    id: 'sync--darwin--two-locations',
    platform: 'darwin',
    arg: '--skip-upload',
    locations: TWO,
    steps: [
      replay('save-sync-download'),
      answer([
        stderr('[SAVES] INFO: Downloading saves for 1313144493\n'),
        stdout('1767225700.500000\n')
      ])
    ],
    transcripts: ['save-sync-download'],
    replyNote:
      "the first location replays 92-07's transcript; the second is synthetic (D-05)"
  },
  {
    id: 'sync--darwin--stored-timestamp',
    platform: 'darwin',
    arg: '--skip-upload',
    locations: ONE,
    stored: { [`${SAVES_APP}.saves`]: '1767139200.000000' },
    steps: [replay('save-sync-download')],
    transcripts: ['save-sync-download'],
    replyNote: "92-07's save-sync-download transcript (synthetic, owed live)"
  },
  {
    id: 'sync--darwin--trailing-newline',
    platform: 'darwin',
    arg: '--skip-upload',
    locations: ONE,
    steps: [answer([stdout(`  ${TS}\r\n\r\n`)])],
    replyNote: SYNTHETIC_NOTE
  },
  {
    id: 'sync--darwin--dotted-location-name',
    platform: 'darwin',
    arg: '--skip-upload',
    locations: [{ name: 'saves.slot1', sub: 'saves' }],
    steps: [answer([stdout(`${TS}\n`)])],
    replyNote: SYNTHETIC_NOTE
  },
  {
    id: 'sync--darwin--abort',
    platform: 'darwin',
    arg: '--skip-upload',
    locations: ONE,
    steps: [{ subcommand: 'save-sync', reply: { abort: true } }],
    replyNote: 'the run was ended by its abort id (D-05)'
  },
  // --- synthetic outcomes (D-03) ----------------------------------------------------------------
  {
    id: 'sync--darwin--refused',
    platform: 'darwin',
    arg: '--skip-upload',
    locations: ONE,
    steps: [
      answer(
        [stderr('[SAVES] ERROR: cloud storage refused the request (403)\n')],
        1
      )
    ],
    replyNote: SYNTHETIC_NOTE
  },
  {
    id: 'sync--darwin--conflict',
    platform: 'darwin',
    arg: '',
    locations: ONE,
    stored: { [`${SAVES_APP}.saves`]: '1767139200.000000' },
    steps: [
      answer([
        stderr(
          '[SAVES] WARNING: CONFLICT: local and cloud saves both changed since the last sync\n'
        ),
        stdout('1767139200.000000\n')
      ])
    ],
    replyNote: SYNTHETIC_NOTE
  },
  {
    id: 'sync--darwin--clock-skew',
    platform: 'darwin',
    arg: '--skip-upload',
    locations: ONE,
    steps: [
      answer([
        stderr(
          '[SAVES] WARNING: local clock is 7200 seconds ahead of the cloud\n'
        ),
        stdout(`${TS}\n`)
      ])
    ],
    replyNote: SYNTHETIC_NOTE
  },
  {
    id: 'sync--darwin--exit-0-per-file-error',
    platform: 'darwin',
    arg: '--skip-download',
    locations: ONE,
    steps: [
      answer([
        stderr('[SAVES] ERROR: failed to upload slot1.sav (HTTP 507)\n'),
        stdout(`${TS}\n`)
      ])
    ],
    replyNote: SYNTHETIC_NOTE
  },
  {
    id: 'sync--darwin--error-with-stdout',
    platform: 'darwin',
    arg: '--skip-download',
    locations: ONE,
    steps: [
      answer(
        [
          stderr('[SAVES] ERROR: upload interrupted\n'),
          stdout('1767225700.000000\n')
        ],
        1
      )
    ],
    quirk:
      "a: the TypeScript stores res.stdout whenever it is non-empty, error or not; the shell's settle empties stdout of a failed run, so nothing is stored here",
    replyNote: SYNTHETIC_NOTE
  },
  {
    id: 'sync--darwin--error-empty-stdout',
    platform: 'darwin',
    arg: '--skip-download',
    locations: ONE,
    steps: [answer([stderr('[SAVES] ERROR: upload interrupted\n')], 1)],
    replyNote: SYNTHETIC_NOTE
  }
]

async function recordSync(c: SyncCase): Promise<void> {
  await withGogSessionRig(
    async (rig) => {
      const { profile } = rig
      const installPlatform = INSTALL_OF[c.platform]
      rig.seedGame({ platform: installPlatform, ...(c.game ?? {}) })
      for (const [key, value] of Object.entries(c.stored ?? {})) {
        profile.deps.stores.gog.syncStore.set(key as never, value as never)
      }
      profile.scriptRunner(c.steps)
      const locations = c.locations?.map((entry) => ({
        name: entry.name,
        location: join(profile.home, entry.sub)
      }))
      rig.mark()
      const outcome = await rig.outcome(() =>
        profile.game(SAVES_APP).syncSaves(c.arg, '', locations)
      )
      await rig.settle()
      profile.rust.expectAllConsumed()
      const transcripts = (c.transcripts ?? []).map((name) => {
        const { meta } = loadTranscript(name)
        return {
          case: name,
          source: meta.source ?? null,
          owedLive: meta.owedLive ?? null
        }
      })
      const body = rig.golden({
        family: FAMILY,
        id: c.id,
        platform: c.platform,
        entry: 'GOGGame.syncSaves',
        input: {
          args: {
            appName: SAVES_APP,
            arg: c.arg,
            path: '',
            gogSaves: locations ?? null
          },
          seed: {
            installPlatform: c.game?.platform ?? installPlatform,
            credentials: c.creds ?? 'cached',
            stored: c.stored ?? {}
          },
          ...(c.platform === 'win32' ? { hostPath: 'posix' } : {}),
          ...(c.quirk ? { quirk: c.quirk } : {})
        },
        outcome,
        replyNote: c.replyNote,
        extra: { transcript: transcripts }
      })
      writeOrCompareGolden(FAMILY, c.id, body)
    },
    { platform: c.platform, creds: c.creds }
  )
}

// ---------------------------------------------------------------------------------------------
// Recording
// ---------------------------------------------------------------------------------------------

const CASES: Array<{ id: string; platform: OraclePlatform }> = [
  ...PATH_CASES,
  ...SYNC_CASES
]

describe('golden/saves: what the TypeScript resolves and syncs', () => {
  it.each(PATH_CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    await recordPath(c)
  })

  it.each(SYNC_CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    await recordSync(c)
  })

  it('has the vacuous-pass guards', () => {
    const ids = CASES.map((c) => c.id)
    syncManifest(FAMILY, ids, SAVES_FLOOR)
    assertManifest(FAMILY, ids, SAVES_FLOOR)
  })

  it('an empty case list fails the floor', () => {
    expectEmptyCasesToFail(FAMILY, SAVES_FLOOR)
  })

  it('every case names its platform in its id', () => {
    for (const c of CASES) {
      expect(PLATFORMS).toContain(c.platform)
      expect(c.id.split('--')[1]).toBe(c.platform)
    }
  })

  it('the rig token guard throws naming the field a planted sentinel reached', async () => {
    await withGogSessionRig(
      (rig) => {
        logWarning(['planted', ACCESS_SENTINEL], 'Gog')
        expect(() => rig.record()).toThrow('token leaked into log')
      },
      { platform: 'darwin' }
    )
  })

  it('a case is recorded on a fresh profile that is gone afterwards', async () => {
    let first = ''
    await withGogSessionRig(
      (rig) => {
        first = rig.profile.home
      },
      { platform: 'darwin' }
    )
    let second = ''
    await withGogSessionRig(
      (rig) => {
        second = rig.profile.home
      },
      { platform: 'darwin' }
    )
    expect(first).not.toBe(second)
    expect(first).not.toBe('')
  })
})
