/**
 * The rig the GOG install-family oracle runs over (92-11, D-13, D-18): the real `GOGGame` install, update, repair, import,
 * move and uninstall, the real `setup` and the real redist element, inside `withGogOracleProfile`, with every outside
 * effect a scripted, call-recording seam. `harness.ts` is untouched: this is the family helper `install.oracle.test.ts`
 * uses, and 92.1 deletes it with the rest of `gogOracle/`.
 *
 * What a case records (`rig.record()`):
 *   - `runnerCalls`, `reply`, `delivered`, `execResults` and `rust`: the gogdl calls and the other Rust channels, as the
 *     harness records them (the safety channels answer from `safety`, below);
 *   - `spawns`: every `spawnAsync` the code made, `{ command, args, options, script? }`, `script` being the decoded
 *     `-EncodedCommand` lines of a batched elevated launch; `wine`: `getWinePath` and `runWineCommand`, `dialogs`:
 *     `showMessageBox`, `notifications`: `show`, `queue`: `getQueueInformation` and `addToQueue`;
 *   - `statusUpdates` (`gameStatusUpdate`, `progressUpdate`) and `bus` (every other frontend message), `logs`;
 *   - `installed`: `{ before, after }`, the installed-games list the case started and ended with, and `disk`: the relative
 *     file list under the install root and the gogdl config folder, with sizes (T-92-52: relative paths and sizes only);
 *   - one ordered `timeline` of short labels across all of the above (the notice lead as `gap:<ms>`).
 * `addShortcuts`, `removeShortcuts`, `removeNonSteamGame` and `checkInstalledMacArch` are spied to resolve at once and are
 * recorded as timeline entries: they are fire-and-forget work that must not outlive a case (T-92-53).
 *
 * Isolation (D-18): a fresh fake HOME per case (the harness's), nothing spawned. The platform is the harness's; a win32
 * case uses the host's posix `path` (the TypeScript joins with it) and carries `input.hostPath: 'posix'`.
 *
 * The token guard (T-92-50): the seeded branch password and the two credential sentinels become `<TOKEN>` in `runnerCalls`
 * argv (and the synthetic `auth` reply, `reply`/`delivered`/`execResults`) only; a sentinel anywhere else throws
 * `token leaked into <field>`. If it fires on a TS log, STOP: that is a security finding.
 *
 * The safety channels are Rust's (`checkRemoval`/`guardedRemoveTree`): the rig answers them as Rust would for a plain tree
 * (every target `yes`) unless a case scripts `safety`, and its `removeTree` deletes the requested targets from the profile,
 * so the `disk` listing after an uninstall is a fact about what was requested. That is a synthetic answer (D-05).
 */
import {
  existsSync,
  mkdirSync,
  readdirSync,
  rmSync,
  statSync,
  writeFileSync
} from 'fs'
import { dirname, join, relative } from 'path'
import i18next from 'i18next'
import * as i18nextModule from 'i18next'
import * as logger from 'backend/logger'
import GOGGame from 'backend/storeManagers/gog/games'
import * as shortcuts from 'backend/humbleshortcuts/shortcuts'
import * as macArch from 'backend/macArch/recovery'
import { createTestGameConfigs } from 'backend/testUtils/testConfig'
import { deriveGogPaths } from 'backend/storeManagers/gog/constants'
import {
  RUST_SAFETY_CHECK_REMOVAL,
  RUST_SAFETY_REMOVE_TREE
} from 'common/types/sidecarTransport'
import type { SafetyRequest } from 'common/types/safety'
import type { SpawnAsync } from 'backend/spawnAsync'
import type { ManagerDeps } from 'backend/services/types'
import type { AppSettings, GameSettings } from 'common/types'
import type { GogGameInfo, GogInstalledInfo } from 'common/types/gog'
import {
  withGogOracleProfile,
  type GogOracleProfile,
  type OraclePlatform
} from './harness'
import { subcommandOf, type RunnerScriptStep } from './scriptedRunner'
import type { HttpScriptStep } from './scriptedHttp'

type Json = Record<string, unknown>

/** The capture title: the real game the 92-07 transcripts were taken of. */
export const INSTALL_APP = '1313144493'
const INSTALL_TITLE = 'Capture Title'

/** The branch password a case stores; it must reach the runner argv as `<TOKEN>` and nowhere else. */
export const BRANCH_SENTINEL = 'gamelib-oracle-branch-password'
const ACCESS_SENTINEL = 'gamelib-oracle-access-token'
const REFRESH_SENTINEL = 'gamelib-oracle-refresh-token'

/** The synthetic `gogdl auth` stdout: the sentinel tokens, the placeholder user id (D-05). */
const INSTALL_AUTH_STDOUT = `${JSON.stringify({
  access_token: ACCESS_SENTINEL,
  expires_in: 3600,
  token_type: 'bearer',
  scope: '',
  session_id: REFRESH_SENTINEL,
  refresh_token: REFRESH_SENTINEL,
  user_id: '<USER_ID>',
  loginType: 0
})}\n`

/** A `gogdl auth` step answering the credentials the install family reads first. */
export const authStep = (): RunnerScriptStep => ({
  subcommand: 'auth',
  reply: {
    source: 'synthetic',
    chunks: [{ pipe: 'stdout', text: INSTALL_AUTH_STDOUT }],
    exit: { code: 0, signal: null }
  }
})

const USER_DATA = {
  userId: '<USER_ID>',
  username: '<USERNAME>',
  galaxyUserId: '<GALAXY_USER_ID>'
}

interface InstallGameSeed {
  appName?: string
  title?: string
  /** The library's `folder_name`; the empty string is a case of its own. */
  folderName?: string
  /** The folder under `Games` the install lands in (what `gogdl info` names), when it differs from the library's. */
  installFolder?: string
  /** The library entry's cached `gog_save_location` templates. */
  saveLocations?: Array<{ name: string; location: string }>
}

export interface InstallRigOptions {
  platform: OraclePlatform
  game?: InstallGameSeed
  /** Seeds an installed record (merged over the defaults) and the install folder; absent: not installed. */
  installed?: Partial<GogInstalledInfo> | false
  /** A signed-in user (default true). */
  user?: boolean
  /** Stores a private branch password for the game. */
  branchPassword?: boolean
  settings?: Partial<AppSettings>
  gameSettings?: Partial<GameSettings>
  online?: boolean
  /** A 92-07 layout whose `before` entries are written under the install and gogdl config roots. */
  layout?: Layout
  /** Extra files under the install folder: `{ "<relative path>": "<text>" }`. */
  files?: Readonly<Record<string, string>>
  /** Seeds the gogdl manifest and the redist folder `setup` reads (the setupElevation.win32 scenario's files). */
  setupSeed?: boolean
}

/** `fixtures/layouts/<name>.json`, as 92-07 captured it. */
export interface Layout {
  before: ReadonlyArray<{ root: string; path: string; bytes: number }>
  after: ReadonlyArray<{ root: string; path: string; bytes: number }>
}

/** What a safety call answers: the verdicts per target id, `yes` for the ones not named. */
interface SafetyScript {
  check?: (
    req: SafetyRequest
  ) => Array<{ id: string; verdict: string; reason: string }>
  /** `failed` answers outcome `failed` without deleting. */
  remove?: 'removed' | 'failed'
}

interface SpawnScript {
  code: number | null
  stdout?: string
  stderr?: string
  reject?: boolean
}

interface ProcessScript {
  code: number | null
  stdout?: string
  timedOut?: boolean
  reject?: boolean
}

interface QueueElementSeed {
  params: { appName: string }
}

interface Outcome {
  answer?: unknown
  threw?: string
}

export interface InstallRig {
  readonly profile: GogOracleProfile
  readonly game: GOGGame
  readonly appName: string
  /** `<HOME>/Games`: the install parent. */
  readonly gamesRoot: string
  /** The game's install folder. */
  readonly installPath: string
  script(steps: readonly RunnerScriptStep[]): void
  scriptHttp(steps: readonly HttpScriptStep[]): void
  scriptRust(
    channels: Readonly<Record<string, (args: unknown[]) => unknown>>
  ): void
  /** The answers `spawnAsync` gives, in order (then a clean exit). */
  scriptSpawn(results: readonly SpawnScript[]): void
  /** What the process runner's `run` answers (the rsync probe), in order. */
  scriptProcess(results: ReadonlyArray<ProcessScript>): void
  /** The buttons `showMessageBox` answers, in order (then 1, the safe decline). */
  scriptDialogs(responses: readonly number[]): void
  /** What `getWinePath` answers (default: the path as a `Z:` drive path). */
  scriptWinePath(answer: (path: string) => string): void
  /** Whether `notifications.show` throws. */
  failNotifications(): void
  /** What the download queue already holds. */
  seedQueue(elements: readonly QueueElementSeed[]): void
  safety(script: SafetyScript): void
  /** Writes a file into the profile (its folder is made). */
  put(path: string, text: string): void
  /** Runs `run`, answering what it returned or threw. */
  run(run: () => unknown): Promise<Outcome>
  step(event: string): void
  /** Lets fire-and-forget work settle. */
  settle(): Promise<void>
  /** The whole golden body of a case. */
  golden(meta: GoldenMeta): Json
}

interface GoldenMeta {
  family: string
  id: string
  platform: OraclePlatform
  entry: string
  input: Json
  outcome: Outcome
  replyNote: string
}

/** The JSON a golden holds: `undefined` fields dropped, a non-finite number as its name, deep copy. */
function plain<T>(value: T): T {
  return JSON.parse(
    JSON.stringify(value, (_key, v: unknown) =>
      typeof v === 'number' && !Number.isFinite(v) ? String(v) : v
    ) ?? 'null'
  ) as T
}

const withoutFrames = (text: string): string =>
  text
    .split('\n')
    .filter((line) => !/^\s+at /.test(line))
    .join('\n')

const installedFrom = (profile: GogOracleProfile): GogInstalledInfo[] =>
  profile.deps.stores.gog.installedGamesStore.get('installed', [])

/** Writes a layout's `before` entries as zero-filled files of the recorded size (T-92-52: sizes only). */
function seedLayout(
  profile: GogOracleProfile,
  installPath: string,
  layout: Layout
): void {
  const { gogdlConfigPath } = deriveGogPaths(profile.paths)
  for (const entry of layout.before) {
    const root = entry.root === 'install' ? installPath : gogdlConfigPath
    const target = join(root, ...entry.path.split('/'))
    mkdirSync(dirname(target), { recursive: true })
    writeFileSync(target, Buffer.alloc(entry.bytes))
  }
}

/**
 * The files the Windows `setup` walks (the setupElevation.win32 scenario): a v2 gogdl manifest with a script interpreter and two
 * redists, the interpreter in the redist folder and the redist manifest naming both.
 */
function seedSetup(profile: GogOracleProfile, appName: string): void {
  const { gogdlConfigPath, gogRedistPath } = deriveGogPaths(profile.paths)
  const write = (path: string, text: string): void => {
    mkdirSync(dirname(path), { recursive: true })
    writeFileSync(path, text)
  }
  write(
    join(gogdlConfigPath, 'manifests', appName),
    JSON.stringify({
      version: 2,
      scriptInterpreter: true,
      dependencies: ['MSVC2017', 'MSVC2017_x64'],
      products: [{ productId: appName }]
    })
  )
  write(join(gogRedistPath, '__redist', 'ISI', 'scriptinterpreter.exe'), 'x')
  write(
    join(gogRedistPath, '.gogdl-redist-manifest'),
    JSON.stringify({
      depots: ['MSVC2017', 'MSVC2017_x64'].map((dependencyId) => ({
        dependencyId,
        readableName: dependencyId,
        executable: { path: `${dependencyId}\\setup.exe`, arguments: '/q' }
      }))
    })
  )
}

/** The real i18next over the shipped English catalogs, so a dialog records the text a player reads. */
async function englishTranslator(
  repoRoot: string
): Promise<{ t: (...args: unknown[]) => unknown }> {
  const { readFileSync } = jest.requireActual<typeof import('fs')>('fs')
  const actual = jest.requireActual<typeof import('i18next')>('i18next')
  const instance = actual.createInstance()
  const catalog = (name: string): Record<string, unknown> =>
    JSON.parse(
      readFileSync(join(repoRoot, 'public', 'locales', 'en', name), 'utf8')
    ) as Record<string, unknown>
  await instance.init({
    lng: 'en',
    fallbackLng: 'en',
    ns: ['translation', 'gamelib'],
    defaultNS: 'translation',
    resources: {
      en: {
        translation: catalog('translation.json'),
        gamelib: catalog('gamelib.json')
      }
    },
    returnEmptyString: false,
    returnNull: false
  })
  return { t: instance.t.bind(instance) as (...args: unknown[]) => unknown }
}

const REPO_ROOT = join(__dirname, '..', '..', '..', '..')

/** A relative file list (posix separators) with sizes, sorted. */
function listTree(
  root: string
): Array<{ path: string; bytes: number | 'unreadable' }> {
  const out: Array<{ path: string; bytes: number | 'unreadable' }> = []
  const walk = (dir: string): void => {
    if (!existsSync(dir)) return
    let names: string[]
    try {
      names = readdirSync(dir).sort()
    } catch {
      // A folder the case made unreadable is listed as such, not walked.
      out.push({
        path: relative(root, dir).split('\\').join('/'),
        bytes: 'unreadable'
      })
      return
    }
    for (const name of names) {
      const full = join(dir, name)
      const stat = statSync(full)
      if (stat.isDirectory()) walk(full)
      else {
        out.push({
          path: relative(root, full).split('\\').join('/'),
          bytes: stat.size
        })
      }
    }
  }
  walk(root)
  return out
}

/** Runs `fn` over the rig of one case. Every spy is put back and the profile disposed afterwards. */
export async function withGogInstallRig<T>(
  fn: (rig: InstallRig) => Promise<T> | T,
  options: InstallRigOptions
): Promise<T> {
  return withGogOracleProfile(
    async (profile) => {
      const spies: jest.SpyInstance[] = []
      try {
        return await fn(await buildRig(profile, options, spies))
      } finally {
        for (const spy of spies.reverse()) spy.mockRestore()
      }
    },
    {
      platform: options.platform,
      settings: options.settings,
      online: options.online
    }
  )
}

async function buildRig(
  profile: GogOracleProfile,
  options: InstallRigOptions,
  spies: jest.SpyInstance[]
): Promise<InstallRig> {
  const { deps } = profile
  const watch = <S extends jest.SpyInstance>(spy: S): S => {
    spies.push(spy)
    return spy
  }
  const seed = options.game ?? {}
  const appName = seed.appName ?? INSTALL_APP
  const title = seed.title ?? INSTALL_TITLE
  const folderName = seed.folderName ?? title
  const gamesRoot = join(profile.home, 'Games')
  const installPath = join(
    gamesRoot,
    seed.installFolder ?? (folderName === '' ? title : folderName)
  )
  const { gogdlConfigPath } = deriveGogPaths(profile.paths)
  /** `<INSTALL>` and `<HOME>` in a seed are this case's install folder and profile (known only at run time). */
  const fill = <V>(value: V): V =>
    JSON.parse(
      JSON.stringify(value)
        .split('<INSTALL>')
        .join(installPath)
        .split('<HOME>')
        .join(profile.home)
    ) as V
  const timeline: string[] = []
  const step = (event: string): void => {
    timeline.push(event)
  }
  const normalise = (text: string): string => profile.normalise(text)

  const put = (path: string, text: string): void => {
    mkdirSync(dirname(path), { recursive: true })
    writeFileSync(path, text)
  }

  // --- the seeds -------------------------------------------------------------------------------
  const install: Partial<GogInstalledInfo> | undefined = options.installed
    ? {
        platform: 'osx',
        executable: '',
        install_path: installPath,
        install_size: '1 GB',
        is_dlc: false,
        version: '1.0',
        appName,
        installedDLCs: [],
        language: 'en-US',
        buildId: '1000',
        versionEtag: '',
        pinnedVersion: false,
        ...options.installed
      }
    : undefined
  const entry: GogGameInfo = {
    runner: 'gog',
    app_name: appName,
    title,
    art_cover: '',
    art_square: '',
    folder_name: folderName,
    install: install ?? {},
    is_installed: install !== undefined,
    canRunOffline: false,
    ...(seed.saveLocations ? { gog_save_location: seed.saveLocations } : {})
  }
  const { gog: gogStores } = deps.stores
  if (install) {
    mkdirSync(installPath, { recursive: true })
    for (const [rel, text] of Object.entries(options.files ?? {})) {
      put(join(installPath, ...rel.split('/')), text)
    }
    gogStores.installedGamesStore.set('installed', [
      install as GogInstalledInfo
    ])
    profile.gog.refreshInstalled()
  }
  profile.seedLibrary([entry])
  gogStores.libraryStore.set('games', [entry])
  if (options.layout) seedLayout(profile, installPath, options.layout)
  if (options.setupSeed) seedSetup(profile, appName)
  if (options.user !== false) {
    gogStores.configStore.set('isLoggedIn', true)
    gogStores.configStore.set('userData', USER_DATA)
  }
  if (options.branchPassword) {
    gogStores.privateBranchesStore.set(appName, BRANCH_SENTINEL)
  }
  Object.assign(deps, {
    gameConfigs: createTestGameConfigs({
      [appName]: fill(options.gameSettings ?? {})
    })
  })
  const installedBefore = plain(
    profile.normaliseValue(structuredClone(installedFrom(profile)))
  )

  // --- the recorders ---------------------------------------------------------------------------
  const spawns: Json[] = []
  const wine: Json[] = []
  const dialogs: Json[] = []
  const notifications: Json[] = []
  const queue: Json[] = []
  const statusUpdates: unknown[] = []
  const bus: Json[] = []
  const logs: Json[] = []
  const storeWrites: Json[] = []
  const spawnScript: SpawnScript[] = []
  const processScript: ProcessScript[] = []
  const processRuns: Json[] = []
  const dialogScript: number[] = []
  // The path as wine would name it, the profile's own paths already written as placeholders (the golden compares across runs).
  let winePath = (path: string): string =>
    `Z:${normalise(path).split('/').join('\\')}`
  let notificationsFail = false
  const queueElements: QueueElementSeed[] = []
  let safetyScript: SafetyScript = {}

  Object.assign(deps, {
    spawnAsync: ((command: string, args: string[], opts?: Json) => {
      const next = spawnScript.shift() ?? { code: 0 }
      const encoded = args.findIndex((arg) => /^-EncodedCommand$/i.test(arg))
      const batched = /'-EncodedCommand','([A-Za-z0-9+/=]+)'/.exec(
        args[3] ?? ''
      )?.[1]
      spawns.push(
        plain({
          command,
          // The encoded script holds this profile's paths, so it is written as a placeholder and `script` carries it decoded.
          args: batched
            ? args.map((arg) => arg.split(batched).join('<ENCODED>'))
            : args,
          options: opts ?? {},
          ...(batched
            ? {
                script: Buffer.from(batched, 'base64')
                  .toString('utf16le')
                  .split('\n')
              }
            : encoded >= 0
              ? { encodedAt: encoded }
              : {}),
          code: next.reject ? 'reject' : next.code
        })
      )
      step(`spawnAsync ${command}`)
      if (next.reject) return Promise.reject(new Error('spawn failed'))
      return Promise.resolve({
        code: next.code,
        stdout: next.stdout ?? '',
        stderr: next.stderr ?? ''
      })
    }) as unknown as SpawnAsync
  })

  Object.assign(deps, {
    runner: {
      run: (command: string, args: string[], opts?: Json) => {
        const next = processScript.shift() ?? { code: 0 }
        processRuns.push(
          plain({
            command,
            args,
            options: opts ?? {},
            code: next.reject ? 'reject' : next.code
          })
        )
        step(`process ${command} ${args.join(' ')}`)
        if (next.reject) return Promise.reject(new Error('run failed'))
        return Promise.resolve({
          code: next.code,
          stdout: next.stdout ?? '',
          stderr: '',
          timedOut: next.timedOut ?? false
        })
      }
    }
  })

  Object.assign(deps, {
    launcher: {
      verifyWinePrefix: () => {
        wine.push({ call: 'verifyWinePrefix' })
        step('launcher.verifyWinePrefix')
        return Promise.resolve({
          res: { stdout: '', stderr: '' },
          updated: false
        })
      }
    }
  })

  const { commandRunner } = deps
  watch(
    jest.spyOn(commandRunner, 'getWinePath').mockImplementation(((args: {
      path: string
    }) => {
      const answer = winePath(args.path)
      wine.push(plain({ call: 'getWinePath', path: args.path, answer }))
      step('wine getWinePath')
      return Promise.resolve(answer)
    }) as never) as unknown as jest.SpyInstance
  )
  watch(
    jest.spyOn(commandRunner, 'runWineCommand').mockImplementation(((
      args: Json
    ) => {
      const { gameSettings, ...rest } = args
      wine.push(
        plain({
          call: 'runWineCommand',
          ...rest,
          gameSettingsWine:
            (gameSettings as GameSettings | undefined)?.wineVersion?.type ??
            null
        })
      )
      step('wine runWineCommand')
      return Promise.resolve({ stdout: '', stderr: '' })
    }) as never) as unknown as jest.SpyInstance
  )
  const realCallRunner = commandRunner.callRunner.bind(commandRunner)
  commandRunner.callRunner = ((...args: Parameters<typeof realCallRunner>) => {
    step(`runner ${subcommandOf(args[0])}`)
    return realCallRunner(...args)
  }) as typeof realCallRunner

  watch(
    jest.spyOn(deps.dialogs, 'showMessageBox').mockImplementation(((
      box: Json
    ) => {
      const response = dialogScript.shift() ?? 1
      dialogs.push(plain({ ...box, answered: response }))
      step(`dialog ${String(box.title)}`)
      return Promise.resolve({ response })
    }) as never) as unknown as jest.SpyInstance
  )
  watch(
    jest.spyOn(deps.notifications, 'show').mockImplementation(((note: Json) => {
      notifications.push(plain({ ...note, throws: notificationsFail }))
      step(`notification ${String(note.title)}`)
      if (notificationsFail) throw new Error('notification failed')
    }) as never) as unknown as jest.SpyInstance
  )
  Object.assign(deps, {
    getDownloadQueue: () => ({
      getQueueInformation: () => {
        queue.push({ call: 'getQueueInformation' })
        step('queue getQueueInformation')
        return { elements: [...queueElements], finished: [], state: 'idle' }
      },
      addToQueue: (element: Json) => {
        queue.push(plain({ call: 'addToQueue', element }))
        step('queue addToQueue')
        return Promise.resolve()
      }
    })
  })

  // The notice lead waits on the injected clock: record it as `gap:<ms>` and let it elapse at once.
  const realSetTimeout = deps.clock.setTimeout.bind(deps.clock)
  watch(
    jest.spyOn(deps.clock, 'setTimeout').mockImplementation(((
      fn: () => void,
      ms: number,
      opts?: never
    ) => {
      step(`gap:${ms}`)
      const handle = realSetTimeout(fn, ms, opts)
      profile.clock.advance(ms)
      return handle
    }) as never) as unknown as jest.SpyInstance
  )

  // What reaches the renderer: status and progress updates apart from every other message.
  const sendFrontendMessage = deps.sendFrontendMessage
  Object.assign(deps, {
    sendFrontendMessage: ((channel: string, ...args: unknown[]) => {
      if (channel === 'gameStatusUpdate' || channel === 'progressUpdate') {
        statusUpdates.push(plain({ channel, ...(args[0] as Json) }))
        step(
          `frontend ${channel} ${String((args[0] as { status?: string }).status)}`
        )
      } else {
        bus.push(plain({ channel, args }))
        step(`frontend ${channel}`)
      }
      return (sendFrontendMessage as (...a: unknown[]) => unknown)(
        channel,
        ...args
      )
    }) as ManagerDeps['sendFrontendMessage']
  })

  // The store writes of the installed list.
  const installedStore = gogStores.installedGamesStore
  const realSet = installedStore.set.bind(installedStore)
  watch(
    jest.spyOn(installedStore, 'set').mockImplementation(((
      key: string,
      value: unknown
    ) => {
      storeWrites.push(
        plain({
          store: 'installedGamesStore',
          op: 'set',
          key,
          value: profile.normaliseValue(structuredClone(value))
        })
      )
      step(`store.installedGamesStore.set ${key}`)
      return (realSet as (k: string, v: unknown) => void)(key, value)
    }) as never) as unknown as jest.SpyInstance
  )

  // Fire-and-forget work that is not the case's subject resolves at once (T-92-53).
  for (const name of ['addShortcuts', 'removeShortcuts'] as const) {
    watch(
      jest.spyOn(GOGGame.prototype, name).mockImplementation((() => {
        step(`game.${name}`)
        return Promise.resolve()
      }) as never) as unknown as jest.SpyInstance
    )
  }
  watch(
    jest.spyOn(shortcuts, 'removeShortcuts').mockImplementation((() => {
      step('shortcuts.removeShortcuts')
      return Promise.resolve()
    }) as never) as unknown as jest.SpyInstance
  )
  watch(
    jest.spyOn(shortcuts, 'removeNonSteamGame').mockImplementation((() => {
      step('shortcuts.removeNonSteamGame')
      return Promise.resolve()
    }) as never) as unknown as jest.SpyInstance
  )
  watch(
    jest.spyOn(macArch, 'checkInstalledMacArch').mockImplementation((() => {
      step('macArch.checkInstalledMacArch')
      return Promise.resolve()
    }) as never) as unknown as jest.SpyInstance
  )

  // `getInstallInfo` picks the install language from the app's own: pin it to English (the jest mock has none).
  for (const [name, value] of [
    ['language', 'en'],
    ['languages', ['en']]
  ] as const) {
    const previous = Object.getOwnPropertyDescriptor(i18next, name)
    Object.defineProperty(i18next, name, {
      value,
      configurable: true,
      writable: true,
      enumerable: true
    })
    spies.push({
      mockRestore: () => {
        if (previous) Object.defineProperty(i18next, name, previous)
        else delete (i18next as unknown as Record<string, unknown>)[name]
      }
    } as unknown as jest.SpyInstance)
  }

  // The English text a dialog or notification holds.
  const english = await englishTranslator(REPO_ROOT)
  watch(
    jest
      .spyOn(
        i18nextModule as unknown as { t: (...args: unknown[]) => unknown },
        't'
      )
      .mockImplementation((...args: unknown[]) =>
        english.t(...args)
      ) as unknown as jest.SpyInstance
  )

  // --- the logs --------------------------------------------------------------------------------
  const levels = {
    logDebug: 'debug',
    logInfo: 'info',
    logWarning: 'warning',
    logError: 'error'
  } as const
  for (const [name, level] of Object.entries(levels)) {
    const spy = watch(
      jest.spyOn(
        logger as unknown as Record<string, (...a: unknown[]) => unknown>,
        name
      ) as unknown as jest.SpyInstance
    )
    spy.mockImplementation(((message: unknown, second?: unknown) => {
      const prefix =
        typeof second === 'string'
          ? second
          : typeof second === 'object' &&
              second !== null &&
              typeof (second as { prefix?: unknown }).prefix === 'string'
            ? (second as { prefix: string }).prefix
            : null
      logs.push({
        step: timeline.length,
        level,
        prefix,
        text: withoutFrames(
          Array.isArray(message) ? message.join(' ') : String(message)
        )
      })
    }) as never)
  }
  for (const name of [
    'logLine',
    'enqueueLogEntry',
    'flushLogForwarder'
  ] as const) {
    watch(
      jest
        .spyOn(logger, name)
        .mockImplementation(
          (name === 'flushLogForwarder'
            ? () => Promise.resolve()
            : () => undefined) as never
        ) as unknown as jest.SpyInstance
    )
  }

  // --- the safety channels (Rust's; a plain tree answers `yes`) -------------------------------
  const yesItems = (req: SafetyRequest) =>
    req.targets.map((target) => ({
      id: target.id,
      verdict: 'yes',
      reason: 'ok',
      isLink: false,
      absent: !existsSync(target.path)
    }))
  const answerItems = (req: SafetyRequest) => {
    const items = yesItems(req)
    const scripted = safetyScript.check?.(req) ?? []
    return items.map((item) => {
      const override = scripted.find((entry) => entry.id === item.id)
      return override ? { ...item, ...override } : item
    })
  }
  const overall = (items: Array<{ verdict: string }>): string =>
    items.some((item) => item.verdict === 'no')
      ? 'no'
      : items.some((item) => item.verdict === 'unknown')
        ? 'unknown'
        : 'yes'
  profile.scriptRust({
    [RUST_SAFETY_CHECK_REMOVAL]: (args) => {
      const req = args[0] as SafetyRequest
      const items = answerItems(req)
      step(`rust ${RUST_SAFETY_CHECK_REMOVAL}`)
      return { overall: overall(items), items }
    },
    [RUST_SAFETY_REMOVE_TREE]: (args) => {
      const req = args[0] as SafetyRequest
      const items = answerItems(req)
      step(`rust ${RUST_SAFETY_REMOVE_TREE}`)
      const verdict = overall(items)
      if (verdict !== 'yes')
        return { overall: verdict, items, outcome: 'refused' }
      if (safetyScript.remove === 'failed') {
        return { overall: verdict, items, outcome: 'failed' }
      }
      try {
        for (const target of req.targets) {
          rmSync(target.path, { recursive: true, force: true })
        }
      } catch {
        return { overall: verdict, items, outcome: 'failed' }
      }
      return { overall: verdict, items, outcome: 'removed' }
    }
  })

  const outcome = async (run: () => unknown): Promise<Outcome> => {
    try {
      return { answer: plain(await Promise.resolve().then(run)) }
    } catch (error) {
      return { threw: normalise(withoutFrames(String(error))) }
    }
  }

  const rig: InstallRig = {
    profile,
    game: profile.game(appName),
    appName,
    gamesRoot,
    installPath,
    script: (steps) => profile.scriptRunner(steps),
    scriptHttp: (steps) => profile.scriptHttp(steps),
    scriptRust: (more) => profile.scriptRust(more),
    scriptSpawn: (results) => {
      spawnScript.push(...results)
    },
    scriptProcess: (results) => {
      processScript.push(...results)
    },
    scriptDialogs: (responses) => {
      dialogScript.push(...responses)
    },
    scriptWinePath: (answer) => {
      winePath = answer
    },
    failNotifications: () => {
      notificationsFail = true
    },
    seedQueue: (elements) => {
      queueElements.push(...elements)
    },
    safety: (script) => {
      safetyScript = script
    },
    put,
    run: outcome,
    step,
    settle: () => new Promise((resolve) => setImmediate(resolve)),
    golden(meta) {
      const base = profile.takeRecorded()
      const disk = {
        install: listTree(gamesRoot),
        gogdlConfig: listTree(gogdlConfigPath)
      }
      const body = profile.normaliseValue(
        plain({
          family: meta.family,
          case: meta.id,
          platform: meta.platform,
          entry: meta.entry,
          input: meta.input,
          reply: base.replies,
          runnerCalls: base.runnerCalls,
          delivered: base.delivered,
          result: {
            returned: meta.outcome.answer ?? null,
            execResults: base.execResults
          },
          rust: base.rust,
          http: base.http,
          threw: meta.outcome.threw ?? null,
          replyNote: meta.replyNote,
          spawns,
          processRuns,
          wine,
          dialogs,
          notifications,
          queue,
          statusUpdates,
          bus,
          logs,
          storeWrites,
          installed: {
            before: installedBefore,
            after: structuredClone(installedFrom(profile))
          },
          disk,
          timeline
        })
      ) as Json
      return body
    }
  }
  return rig
}

// ---------------------------------------------------------------------------------------------
// The token guard (T-92-50)
// ---------------------------------------------------------------------------------------------

const SENTINELS = [ACCESS_SENTINEL, REFRESH_SENTINEL, BRANCH_SENTINEL]

/** The fields of a recorded case where a sentinel is rewritten (argv and the synthetic `auth` reply). */
const REWRITTEN_FIELDS = new Set(['reply', 'delivered', 'runnerCalls', 'input'])

function tokenise(value: unknown): unknown {
  if (typeof value === 'string') {
    let out = value
    for (const secret of SENTINELS) out = out.split(secret).join('<TOKEN>')
    return out
  }
  if (Array.isArray(value)) return value.map(tokenise)
  if (value !== null && typeof value === 'object') {
    return Object.fromEntries(
      Object.entries(value as Record<string, unknown>).map(([k, v]) => [
        k,
        tokenise(v)
      ])
    )
  }
  return value
}

/**
 * Writes the sentinels as `<TOKEN>` in `runnerCalls`, `reply`, `delivered`, `result.execResults` and `input`, and throws
 * `token leaked into <field>` when one is anywhere else or survives the rewrite.
 */
export function guardInstallTokens<T extends Record<string, unknown>>(
  body: T
): T {
  const guarded: Record<string, unknown> = {}
  for (const [field, value] of Object.entries(body)) {
    const rewritten = REWRITTEN_FIELDS.has(field)
      ? tokenise(value)
      : field === 'result' &&
          typeof value === 'object' &&
          value !== null &&
          'execResults' in value
        ? {
            ...(value as Record<string, unknown>),
            execResults: tokenise(
              (value as Record<string, unknown>).execResults
            )
          }
        : value
    const text = JSON.stringify(rewritten) ?? ''
    if (SENTINELS.some((needle) => text.includes(needle))) {
      throw new Error(`token leaked into ${field}`)
    }
    guarded[field] = rewritten
  }
  return guarded as T
}
