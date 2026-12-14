/**
 * The 97.1 rig for the bridge's clone core (Phase 97.1-04): a fake-HOME rig the real TypeScript clone modules
 * (`runnerCrossover.ts`, `runnerVerify.ts`, `runnerEntitlements.ts`, `overlayRunnerClone.ts`) run over, with their one
 * effect seam, the tool runner, scripted. It is the `headRig.ts` shape (97-01) for the DRM mode: nothing here spawns a
 * process, reaches the network or reads the operator's real profile. 97.1-05 to 97.1-10 extend it with the fetch, unzip
 * and wine-runner scripts the build, Valve client, component and stage steps need.
 *
 * What is scripted, and what is recorded (T-97.1-12):
 * - `runTool` is the `RunTool` the clone modules take. Every call is `[tool, ...args]` handed to the profile's helper
 *   seam, which records it in the step's `spawns` as `{ argv, timeoutMs, reply }` and answers the next reply the case
 *   scripted, in order. A call nobody scripted rejects by name (`unscripted helper run: <argv>`) and `finish()` fails the
 *   case: a tool the TypeScript runs that the recording does not name is a defect in the case, never a silent pass.
 *   `finish()` also fails when a scripted reply was never taken.
 * - The clone trees are real files inside the profile's fake HOME. `seedCloneTree` writes text files, then applies modes,
 *   symlinks and mtimes (the three things `seed.files` cannot say), and returns the `seed` members the golden holds, so a
 *   Rust replay rebuilds the identical tree from the golden alone. Every path is HOME-relative and refused when it escapes.
 * - `manifestOf` is the tree snapshot a step may record as its `tree`: `fixtureTrees.bottlesManifest` over a directory
 *   (files with size and sha1, directories, links with their target).
 *
 * `toolReply` builds the five shapes a tool answers: done, failed, timed out, aborted and refused.
 *
 * `cpReply` (97.1-05) is the scripted `cp`: a reply that also does what the real `cp` does to the disk, so a build the
 * clone core runs over the rig finds the clone it asked for. The effect is named on the reply (`effect`, recorded with it),
 * so a Rust replay does the same from the golden alone.
 *
 * `createValveRig` (97.1-06) is the Valve client's network: the `fetchText` and `fetchToFile` seams of `valveClient.ts`,
 * scripted. Every call is recorded in the step's `rust` list as `valve_net_get` / `valve_net_download` with the arguments
 * `[url, maxBytes]` and the reply that was taken (or the `reject` word), in order. The destination of a download is never
 * recorded: it sits in a random `.partial-` directory. A call nobody scripted rejects `unscripted`, and `finish()` fails the
 * case when a scripted reply was never taken. The rig enforces the byte cap the way the production streamer does: a reply
 * larger than `maxBytes` rejects `oversize` and writes nothing.
 *
 * `createComponentRig` (97.1-07) is the `lsteamclient` component installer's two seams: `fetchArchive` (the archive's
 * network) and `runCodesign` (the one `codesign --remove-signature` the installer runs on the `.so`). A fetch is recorded in
 * the step's `rust` list as `component_fetch` with the arguments `[url, maxBytes]` and the reply that was taken: `{ archive }`
 * names a fixture file of `tests/fixtures/component/` (the bytes are never in the golden) or `reject` is the fixed word the
 * production fetch would answer. A codesign run is recorded in the step's `spawns` as `{ argv, timeoutMs, reply }` with the
 * random `.partial-<mkdtemp>` directory of the install spelled `.partial-<RANDOM>`, so the golden is the same every run. A
 * scripted codesign reply may carry an `effect` (`append-so`: the run changes the `.so` it was asked to unsign), done to the
 * real file before the reply is given, and recorded with it. A call nobody scripted rejects by name and `finish()` fails the
 * case; so does a scripted reply that was never taken.
 *
 * `createStageRig` (97.1-08) is the DRM bottle stage's three seams: the wine `reg add` (`runReg`), the bottle's process
 * listing (`listBottleProcesses`) and the end of the stage's own session (`endStageSession`). A `reg add` is recorded in the
 * step's `spawns` as `{ argv, timeoutMs, reply }` with `timeoutMs` the wait the case gave the TypeScript stage (20 ms, not the
 * production 15 s, so a call that never ends is cheap; the step's input records it as `regTimeoutMs` and the Rust replay
 * gives its own stage the same bound), the reply `{ code, stderr? }` or `{ timedOut: true }` (the TypeScript's call never
 * settles, so the stage's own timeout ends it). The listing and the end of the session
 * are recorded in the step's `rust` list as `stage_list_bottle_processes` (`[bottleDir]`, the list as reply) and
 * `stage_end_session` (`[{ appId, bottleName, bottleDir }]`). A call nobody scripted rejects by name and `finish()` fails the
 * case; so does a scripted `reg add` reply that was never taken.
 *
 * `scriptDepot` (97.1-08) is the depot select of a missing original (`steaminstall_select_files`): each reply is the op's own
 * `{ status, files, error? }` with an `effect: { writes }` naming the files the download put under the staged install, done to
 * the real disk before the reply is given, so a Rust replay can do the same from the golden alone. It is recorded in the
 * step's `rust` list with the arguments the TypeScript sent and the reply (or `reject`) it was given.
 *
 * `seedBinaryFiles` (97.1-08) writes files whose bytes text cannot say (a Phase 52 forwarder carries a UTF-16 marker) and
 * answers them as hex, for the `seed.config.binary` a Rust replay rebuilds them from.
 *
 * `createDrmLaunchRig` (97.1-10) wraps the head rig (`headRig.ts`, not edited) for a DRM-mode Play: the real TypeScript
 * head runs the DRM arm (`launchBridgeGameBody`, `launchDrmModeGame`, `fireBridgeWineLaunch`), and the one step this
 * rig scripts is `drmLaunchSetup`, which answers the ready value of a setup script (`setupScriptWithDefaults`, the same
 * script shape the 97.1-09 recorder holds, so a Rust replay builds the same ready by running its own setup over it).
 */
import {
  appendFileSync,
  chmodSync,
  cpSync,
  existsSync,
  lstatSync,
  mkdirSync,
  readFileSync,
  statSync,
  symlinkSync,
  utimesSync,
  writeFileSync
} from 'fs'
import { createHash } from 'crypto'
import { basename, dirname, isAbsolute, join, relative, sep } from 'path'
import type { RunTool, RunToolResult, RunnerTool } from 'common/types/engine'
import type { StageDrmBottleDeps } from 'backend/storeManagers/steam/bridge/drm/stageDrmTypes'
import type {
  ValveFetchText,
  ValveFetchToFile
} from 'backend/storeManagers/steam/bridge/drm/valveClient'
import type {
  CodesignRunner,
  SteamclientLayerInstallDeps
} from 'backend/storeManagers/steam/bridge/drm/steamclientLayerInstall'
import { seedFiles, type SteamBridgeOracleProfile } from './harness'
import { bottlesManifest, type BottlesManifestEntry } from './fixtureTrees'
import { createHeadRig, type HeadRig, type HeadScript } from './headRig'

/** What a scripted tool run answers. */
export const toolReply = {
  /** Exit 0 with `stdout`. */
  ok: (stdout = ''): RunToolResult => ({
    code: 0,
    stdout,
    stderr: '',
    timedOut: false,
    aborted: false
  }),
  /** A non-zero exit. */
  failed: (code: number, stderr = '', stdout = ''): RunToolResult => ({
    code,
    stdout,
    stderr,
    timedOut: false,
    aborted: false
  }),
  /** The run hit its timeout. */
  timedOut: (): RunToolResult => ({
    code: null,
    stdout: '',
    stderr: '',
    timedOut: true,
    aborted: false
  }),
  /** The run was cancelled. */
  aborted: (): RunToolResult => ({
    code: null,
    stdout: '',
    stderr: '',
    timedOut: false,
    aborted: true
  })
}

/**
 * What a scripted `cp` does to the disk:
 * - `copy`: copies the tree as `cp -c -R` (an APFS clone) or `cp -R -p` does, links and modes and modification times kept;
 * - `copy-fresh-mtime`: the same, but every copied file gets a new modification time (a plain `cp -R`);
 * - `half-copy`: the destination is made and holds one file, as a `cp` that ran out of room leaves it.
 * Like the real `cp`, a destination that already exists as a directory receives the copy as a child named for the source.
 */
export type CpEffect = 'copy' | 'copy-fresh-mtime' | 'half-copy'

/** The file a `half-copy` leaves in the destination. */
const HALF_COPY_FILE = 'half-copied'

function applyCpEffect(effect: CpEffect, argv: string[]): void {
  const src = argv[argv.length - 2]
  const dest = argv[argv.length - 1]
  if (src === undefined || dest === undefined) {
    throw new Error(`cp without a source and a destination: ${argv.join(' ')}`)
  }
  if (effect === 'half-copy') {
    mkdirSync(dest, { recursive: true })
    writeFileSync(join(dest, HALF_COPY_FILE), 'x')
    return
  }
  const target =
    existsSync(dest) && statSync(dest).isDirectory()
      ? join(dest, basename(src))
      : dest
  cpSync(src, target, {
    recursive: true,
    verbatimSymlinks: true,
    preserveTimestamps: effect === 'copy'
  })
}

/**
 * A scripted `cp` reply: does `effect` to the disk when the tool runs (argv is `[tool, ...flags, src, dest]`), then answers
 * `result` (exit 0 unless given) carrying the effect's name, which the golden records with the reply.
 */
export const cpReply =
  (
    effect: CpEffect = 'copy',
    result: RunToolResult = toolReply.ok()
  ): ((argv: string[]) => RunToolResult) =>
  (argv) => {
    applyCpEffect(effect, argv)
    return { ...result, effect } as RunToolResult
  }

/** The files and metadata of a clone tree, every path relative to the fake HOME. */
export interface CloneTreeSeed {
  /** Text files. */
  files?: Record<string, string>
  /** Empty directories. */
  dirs?: string[]
  /** A mode (decimal, `0o755` is 493) applied after the file is written. */
  modes?: Record<string, number>
  /** Symlinks: the link's path to its target text, as `symlink(target, path)` takes it. */
  links?: Record<string, string>
  /** Modification times, whole seconds since the epoch. */
  mtimes?: Record<string, number>
  /** Anything else the case's replay needs, recorded under `seed.config` as given. */
  extra?: Record<string, unknown>
}

/** The `seed` members a golden holds for a clone tree. */
export interface CloneSeedRecord {
  files: Record<string, string>
  config: Record<string, unknown>
}

/** The absolute path of `rel` under `home`, refusing anything that escapes it. */
function under(home: string, rel: string): string {
  const full = join(home, ...rel.split('/'))
  const back = relative(home, full)
  if (
    rel.length === 0 ||
    back.length === 0 ||
    back.split(sep)[0] === '..' ||
    isAbsolute(back)
  ) {
    throw new Error(`clone tree path ${JSON.stringify(rel)} escapes ${home}`)
  }
  return full
}

/**
 * Builds the clone tree in the profile and returns what the golden's `seed` holds. The files go first (`seedFiles`),
 * then directories, modes, links and mtimes; the profile's file baseline is refreshed last, so a step's
 * `files.created` / `files.removed` count only what the step did.
 */
export function seedCloneTree(
  profile: SteamBridgeOracleProfile,
  tree: CloneTreeSeed
): CloneSeedRecord {
  const files = seedFiles(profile, tree.files ?? {})
  for (const dir of tree.dirs ?? []) {
    mkdirSync(under(profile.home, dir), { recursive: true })
  }
  for (const [rel, mode] of Object.entries(tree.modes ?? {})) {
    chmodSync(under(profile.home, rel), mode)
  }
  for (const [rel, target] of Object.entries(tree.links ?? {})) {
    const link = under(profile.home, rel)
    mkdirSync(dirname(link), { recursive: true })
    symlinkSync(target, link)
  }
  for (const [rel, seconds] of Object.entries(tree.mtimes ?? {})) {
    utimesSync(under(profile.home, rel), seconds, seconds)
  }
  // The baseline listing is taken again now that links and directories exist.
  seedFiles(profile, {})
  const config: Record<string, unknown> = {}
  if (tree.dirs?.length) config.dirs = tree.dirs
  if (tree.modes) config.modes = tree.modes
  if (tree.links) config.links = tree.links
  if (tree.mtimes) config.mtimes = tree.mtimes
  if (tree.extra) Object.assign(config, tree.extra)
  return { files, config }
}

/** The scripted tool runner of one case. */
export interface CloneRig {
  /** The `RunTool` the clone modules take. Never touches a process. */
  runTool: RunTool
  /** Queues the reply of the next tool run (a result, or a function of the argv `[tool, ...args]`). */
  script(reply: RunToolResult | ((argv: string[]) => RunToolResult)): void
  /** Fails the case when a call was unscripted or a scripted reply was never taken. */
  finish(): void
  /** The tree snapshot a step may record as its `tree`. */
  manifestOf(dir: string): BottlesManifestEntry[]
  /** Whether `rel` (HOME-relative) exists, links not followed. */
  exists(rel: string): boolean
}

/** The rig over `profile`. */
export function createCloneRig(profile: SteamBridgeOracleProfile): CloneRig {
  let scripted = 0
  let taken = 0
  const unscripted: string[] = []
  const runTool: RunTool = async (tool: RunnerTool, args, opts) => {
    const argv = [tool, ...args]
    try {
      const reply = (await profile.runHelper(
        argv,
        opts.timeoutMs
      )) as RunToolResult
      taken += 1
      return reply
    } catch (error) {
      unscripted.push(argv.join(' '))
      throw error
    }
  }
  return {
    runTool,
    script: (reply) => {
      scripted += 1
      profile.scriptSpawn(reply)
    },
    finish: () => {
      if (unscripted.length > 0) {
        throw new Error(`unscripted tool run: ${unscripted.join(' | ')}`)
      }
      if (taken !== scripted) {
        throw new Error(
          `${scripted - taken} scripted tool repl${scripted - taken === 1 ? 'y was' : 'ies were'} never taken`
        )
      }
    },
    manifestOf: (dir) => bottlesManifest(dir),
    exists: (rel) => {
      try {
        lstatSync(under(profile.home, rel))
        return true
      } catch {
        return false
      }
    }
  }
}

/** What one scripted Valve network call answers. */
export type ValveNetReply =
  /** A text body: `text` followed by `padBytes` spaces (the pad is recorded as a count, never as text). */
  | { text: string; padBytes?: number }
  /** A package: the bytes of the fixture file `fixture`, without its last `truncate` bytes. */
  | { fixture: string; truncate?: number }
  /** A failure: the fixed code word the production streamer would answer (`timeout`, `connect`, `status`, ...). */
  | { reject: string }

/** The Valve client's scripted network of one case. */
export interface ValveRig {
  /** The `fetchText` seam. */
  fetchText: ValveFetchText
  /** The `fetchToFile` seam. */
  fetchToFile: ValveFetchToFile
  /** Queues the answer of the next text call (`get`) or file call (`download`). */
  script(kind: 'get' | 'download', reply: ValveNetReply): void
  /** Fails the case when a call was unscripted or a scripted reply was never taken. */
  finish(): void
}

/** The rig over `profile`, reading package fixtures from `fixturesDir`. */
export function createValveRig(
  profile: SteamBridgeOracleProfile,
  fixturesDir: string
): ValveRig {
  const queues: Record<'get' | 'download', ValveNetReply[]> = {
    get: [],
    download: []
  }
  const unscripted: string[] = []
  const take = (
    kind: 'get' | 'download',
    channel: string,
    url: string,
    maxBytes: number
  ): { reply: ValveNetReply; entry: ReturnType<typeof profile.recordRust> } => {
    const entry = profile.recordRust(channel, [url, maxBytes])
    const reply = queues[kind].shift()
    if (reply === undefined) {
      entry.reject = 'unscripted'
      unscripted.push(url)
      throw new Error('unscripted')
    }
    return { reply, entry }
  }
  const refuse = (
    entry: ReturnType<typeof profile.recordRust>,
    reply: ValveNetReply,
    word: string
  ): never => {
    entry.reply = reply
    entry.reject = word
    throw new Error(word)
  }
  return {
    fetchText: async (url, { maxBytes }) => {
      const { reply, entry } = take('get', 'valve_net_get', url, maxBytes)
      if ('reject' in reply) return refuse(entry, reply, reply.reject)
      if (!('text' in reply)) return refuse(entry, reply, 'unscripted')
      const size = Buffer.byteLength(reply.text) + (reply.padBytes ?? 0)
      if (size > maxBytes) return refuse(entry, reply, 'oversize')
      entry.reply = reply
      return reply.text + ' '.repeat(reply.padBytes ?? 0)
    },
    fetchToFile: async (url, destPath, { maxBytes }) => {
      const { reply, entry } = take(
        'download',
        'valve_net_download',
        url,
        maxBytes
      )
      if ('reject' in reply) return refuse(entry, reply, reply.reject)
      if (!('fixture' in reply)) return refuse(entry, reply, 'unscripted')
      const whole = readFileSync(join(fixturesDir, reply.fixture))
      const bytes = whole.subarray(0, whole.length - (reply.truncate ?? 0))
      if (bytes.length > maxBytes) return refuse(entry, reply, 'oversize')
      entry.reply = reply
      writeFileSync(destPath, bytes, { flag: 'wx', mode: 0o600 })
      return { bytes: bytes.length }
    },
    script: (kind, reply) => {
      queues[kind].push(reply)
    },
    finish: () => {
      if (unscripted.length > 0) {
        throw new Error(`unscripted Valve call: ${unscripted.join(' | ')}`)
      }
      const left = queues.get.length + queues.download.length
      if (left > 0) {
        throw new Error(
          `${left} scripted Valve repl${left === 1 ? 'y was' : 'ies were'} never taken`
        )
      }
    }
  }
}

/** What one scripted component archive fetch answers. */
export type ComponentFetchReply =
  /** The bytes of the fixture file `archive` under the component fixtures folder. */
  | { archive: string }
  /** A failure: the fixed word the production fetch would answer (`status`, `network`, `oversize`, ...). */
  | { reject: string }

/** What a scripted codesign run does to the disk before it answers. */
export type ComponentCodesignEffect = 'append-so'

/** The component installer's scripted fetch and codesign of one case. */
export interface ComponentRig {
  /** The `fetchArchive` seam. */
  fetchArchive: NonNullable<SteamclientLayerInstallDeps['fetchArchive']>
  /** The `runCodesign` seam. */
  runCodesign: CodesignRunner
  /** Queues the answer of the next archive fetch. */
  scriptFetch(reply: ComponentFetchReply): void
  /** Queues the answer of the next codesign run, and what it does to the `.so` first. */
  scriptCodesign(reply: RunToolResult, effect?: ComponentCodesignEffect): void
  /** Fails the case when a call was unscripted or a scripted reply was never taken. */
  finish(): void
}

/** The codesign argument that names the install's random partial directory. */
const PARTIAL_SUFFIX = /\.partial-[A-Za-z0-9]{6}(?=\/|$)/g

/** The rig over `profile`, reading archive fixtures from `fixturesDir`. */
export function createComponentRig(
  profile: SteamBridgeOracleProfile,
  fixturesDir: string
): ComponentRig {
  const fetches: ComponentFetchReply[] = []
  const codesigns: Array<{
    reply: RunToolResult
    effect?: ComponentCodesignEffect
  }> = []
  const unscripted: string[] = []
  return {
    fetchArchive: async (url, { maxBytes }) => {
      const entry = profile.recordRust('component_fetch', [url, maxBytes])
      const reply = fetches.shift()
      if (reply === undefined) {
        entry.reject = 'unscripted'
        unscripted.push(url)
        throw new Error('unscripted')
      }
      entry.reply = reply
      if ('reject' in reply) {
        entry.reject = reply.reject
        throw new Error(reply.reject)
      }
      return readFileSync(join(fixturesDir, reply.archive))
    },
    runCodesign: async (args, { timeoutMs }) => {
      const next = codesigns.shift()
      const argv = [
        '/usr/bin/codesign',
        ...args.map((a) => a.replace(PARTIAL_SUFFIX, '.partial-<RANDOM>'))
      ]
      if (next === undefined) {
        unscripted.push(argv.join(' '))
        await profile.runHelper(argv, timeoutMs)
        throw new Error('unscripted')
      }
      if (next.effect === 'append-so') {
        const so = args[args.length - 1]
        if (so === undefined) throw new Error('codesign without a file')
        appendFileSync(so, 'X')
      }
      profile.scriptSpawn(
        next.effect ? { ...next.reply, effect: next.effect } : next.reply
      )
      const reply = (await profile.runHelper(argv, timeoutMs)) as RunToolResult
      return {
        code: reply.code,
        stdout: reply.stdout,
        stderr: reply.stderr,
        timedOut: reply.timedOut
      }
    },
    scriptFetch: (reply) => {
      fetches.push(reply)
    },
    scriptCodesign: (reply, effect) => {
      codesigns.push({ reply, effect })
    },
    finish: () => {
      if (unscripted.length > 0) {
        throw new Error(`unscripted component call: ${unscripted.join(' | ')}`)
      }
      const left = fetches.length + codesigns.length
      if (left > 0) {
        throw new Error(
          `${left} scripted component repl${left === 1 ? 'y was' : 'ies were'} never taken`
        )
      }
    }
  }
}

/** What one scripted `reg add` answers. */
export type StageRegReply =
  /** The command ran to its end. */
  | { code: number; stderr?: string }
  /** The command never ended: the stage's own timeout is what ends the wait. */
  | { timedOut: true }

/** How long the TypeScript stage waits for one scripted `reg add` that never ends (the production bound is 15 s). */
export const STAGE_REG_TEST_TIMEOUT_MS = 20

/** The stage's scripted seams of one case. */
export interface StageRig {
  runReg: NonNullable<StageDrmBottleDeps['runReg']>
  listBottleProcesses: NonNullable<StageDrmBottleDeps['listBottleProcesses']>
  endStageSession: NonNullable<StageDrmBottleDeps['endStageSession']>
  /** The shortened wait the TypeScript stage is given. */
  regTimeoutMs: number
  /** Queues the answer of the next `reg add`. */
  scriptReg(reply: StageRegReply): void
  /** Queues the list the next process listing answers (an empty list when none is queued). */
  scriptProcesses(list: string[]): void
  /** Fails the case when a call was unscripted or a scripted `reg add` reply was never taken. */
  finish(): void
}

/** The rig over `profile`. */
export function createStageRig(profile: SteamBridgeOracleProfile): StageRig {
  const regs: StageRegReply[] = []
  const lists: string[][] = []
  const unscripted: string[] = []
  return {
    regTimeoutMs: STAGE_REG_TEST_TIMEOUT_MS,
    runReg: async (commandParts) => {
      const next = regs.shift()
      if (next === undefined) {
        unscripted.push(commandParts.join(' '))
        await profile.runHelper(commandParts, STAGE_REG_TEST_TIMEOUT_MS)
        throw new Error('unscripted')
      }
      profile.scriptSpawn(next)
      const reply = (await profile.runHelper(
        commandParts,
        STAGE_REG_TEST_TIMEOUT_MS
      )) as StageRegReply
      if ('timedOut' in reply) return new Promise(() => undefined)
      return reply
    },
    listBottleProcesses: (bottleDir) => {
      const entry = profile.recordRust('stage_list_bottle_processes', [
        bottleDir
      ])
      const list = lists.shift() ?? []
      entry.reply = list
      return Promise.resolve(list)
    },
    endStageSession: (args) => {
      const entry = profile.recordRust('stage_end_session', [args])
      entry.reply = null
      return Promise.resolve()
    },
    scriptReg: (reply) => {
      regs.push(reply)
    },
    scriptProcesses: (list) => {
      lists.push(list)
    },
    finish: () => {
      if (unscripted.length > 0) {
        throw new Error(`unscripted reg add: ${unscripted.join(' | ')}`)
      }
      if (regs.length > 0) {
        throw new Error(
          `${regs.length} scripted reg add repl${regs.length === 1 ? 'y was' : 'ies were'} never taken`
        )
      }
    }
  }
}

/**
 * Writes files whose bytes are not text (HOME-relative paths) and answers them as hex, as the golden's
 * `seed.config.binary` holds them. The profile's file baseline is refreshed, so a step's `files.created` counts only what
 * the step did.
 */
export function seedBinaryFiles(
  profile: SteamBridgeOracleProfile,
  files: Record<string, Buffer>
): Record<string, string> {
  const out: Record<string, string> = {}
  for (const [rel, bytes] of Object.entries(files)) {
    const file = under(profile.home, rel)
    mkdirSync(dirname(file), { recursive: true })
    writeFileSync(file, bytes)
    out[rel] = bytes.toString('hex')
  }
  seedFiles(profile, {})
  return out
}

/** One file a scripted depot select puts under the staged install. */
interface DepotFileSpec {
  /** The depot's own spelling of the path, relative to the install (`Plugins/steam_api64.dll`). */
  filename: string
  /** What the staged file holds. */
  text: string
  /** The sha1 the reply names; the real sha1 of `text` when absent. */
  sha1?: string
  /** The size the reply names; the byte length of `text` when absent. */
  size?: number
  /** Whether the file is written at all (a reply may name a file that never landed). Default true. */
  write?: boolean
}

/** What one scripted depot select (`steaminstall_select_files`) answers. */
export type DepotSpec =
  | {
      status: 'done' | 'cancelled' | 'error'
      files?: DepotFileSpec[]
      error?: string
    }
  /** The request is rejected with this word. */
  | { reject: string }

/** The scripted depot select of one case. */
export interface DepotRig {
  /** Fails the case when a request was unscripted or a scripted reply was never taken. */
  finish(): void
}

/**
 * Scripts the profile's `steaminstall_select_files` channel with `specs`, in order. The reply is the op's own shape
 * (`{ status, files: [{ filename, size, sha1 }], error? }`) with an `effect: { writes: [{ path, text }] }` the recording
 * keeps: the files the download put under `<targetSteamappsDir>/common/<installdir>/`, done to the real disk before the
 * reply is given, so a Rust replay does the same from the golden alone. A request nobody scripted is rejected by name.
 */
export function scriptDepot(
  profile: SteamBridgeOracleProfile,
  specs: DepotSpec[]
): DepotRig {
  const queue = [...specs]
  const unscripted: string[] = []
  profile.scriptRust('steaminstall_select_files', (args: unknown[]) => {
    const spec = queue.shift()
    if (spec === undefined) {
      unscripted.push(JSON.stringify(args))
      throw new Error('unscripted depot select')
    }
    if ('reject' in spec) throw new Error(spec.reject)
    const request = args[0] as {
      opts: { targetSteamappsDir: string; installdir: string }
    }
    const root = join(
      request.opts.targetSteamappsDir,
      'common',
      request.opts.installdir
    )
    const files = spec.files ?? []
    const writes: Array<{ path: string; text: string }> = []
    for (const f of files) {
      if (f.write === false) continue
      // The depot may spell a path with backslashes; the file lands where the bridge reads it, with `/` in the effect.
      const rel = f.filename.replace(/\\/g, '/')
      const file = join(root, ...rel.split('/'))
      mkdirSync(dirname(file), { recursive: true })
      writeFileSync(file, f.text)
      writes.push({ path: rel, text: f.text })
    }
    return {
      status: spec.status,
      files: files.map((f) => ({
        filename: f.filename,
        size: f.size ?? Buffer.byteLength(f.text),
        sha1: f.sha1 ?? createHash('sha1').update(f.text).digest('hex')
      })),
      ...(spec.error !== undefined ? { error: spec.error } : {}),
      effect: { writes }
    }
  })
  return {
    finish: () => {
      if (unscripted.length > 0) {
        throw new Error(`unscripted depot select: ${unscripted.join(' | ')}`)
      }
      if (queue.length > 0) {
        throw new Error(
          `${queue.length} scripted depot repl${queue.length === 1 ? 'y was' : 'ies were'} never taken`
        )
      }
    }
  }
}

// ---------------------------------------------------------------------------------------------
// The DRM setup rig (97.1-09)
// ---------------------------------------------------------------------------------------------

/** A scripted sub-step that answers a step error (`{ status: 'error', step, cause }`). */
interface SetupStepError {
  step: string
  cause: string
}

/** A scripted failure; `fetchStart` / `cloneStart` make the dep report its slow part first, as a download that then fails. */
interface SetupFailure {
  error: SetupStepError
  fetchStart?: boolean
  cloneStart?: boolean
}

/** A scripted dep that rejects. */
interface SetupThrows {
  throws: string
}

/** A sub-step answer: its ok shape, a step error, or a rejection. */
type SetupAnswer<T> = T | SetupFailure | SetupThrows

interface SetupCrossover {
  build: string
}

interface SetupComponent {
  dir: string
  source: 'cache' | 'download'
  fetchStart?: boolean
}

interface SetupRunner {
  dir: string
  source: 'cache' | 'clone'
  cloneStart?: boolean
  /** Whether the runner's wineloader is re-signed (the overlay rides the DRM clone only then). Default true (97.2-06). */
  wineloaderResigned?: boolean
}

interface SetupValve {
  dir: string
  version: string
  source: 'cache' | 'download'
  fetchStart?: boolean
}

interface SetupStage {
  ok: Record<string, unknown>
}

export interface SetupScript {
  /** Step 1: running (default), not running, or the probe rejects with this message. */
  steam?: boolean | SetupThrows
  crossover?: SetupAnswer<SetupCrossover>
  component?: SetupAnswer<SetupComponent>
  runner?: SetupAnswer<SetupRunner>
  valve?: SetupAnswer<SetupValve>
  /** `buildBottleSettings`: ok (the default) or it rejects with this message. */
  settings?: SetupThrows
  /** The stage's answer: the ok fields (without `status`), or a step error. */
  stage?: SetupAnswer<SetupStage>
}

export interface SetupRig {
  /** The `DrmSetupOverrides` the TypeScript setup takes, every step overridden. */
  deps: Record<string, unknown>
  /** The runner dir the registry holds now, or null. */
  registered(): string | null
}

const isThrows = (a: unknown): a is SetupThrows =>
  typeof a === 'object' && a !== null && 'throws' in a

const isFailure = (a: unknown): a is SetupFailure =>
  typeof a === 'object' && a !== null && 'error' in a

/** The bottle settings the scripted `buildBottleSettings` answers for a runner. */
function setupBottleSettings(runnerDir: string): Record<string, unknown> {
  return {
    wineVersion: {
      bin: `${runnerDir}/CrossOver/bin/wine`,
      name: 'scripted DRM runner',
      type: 'crossover'
    }
  }
}

/** The stage answer a case that scripts nothing about the stage uses (the ok fields, without `status`). */
const SETUP_STAGE_OK: Record<string, unknown> = {
  steamDirHost:
    '/home/tester/bottles/GameLibSteamBridge-1234/drive_c/Program Files (x86)/Steam',
  steamDirWin: 'C:\\Program Files (x86)\\Steam',
  helperHostPath:
    '/home/tester/bottles/GameLibSteamBridge-1234/drive_c/Program Files (x86)/Steam/steam.exe',
  helperWinPath: 'C:\\Program Files (x86)\\Steam\\steam.exe',
  steamClient64WinPath: 'C:\\Program Files (x86)\\Steam\\steamclient64.dll',
  restored: [],
  removed: [],
  foreignSteamClientLeft: [],
  staged: [
    'steamclient64.dll',
    'tier0_s64.dll',
    'vstdlib_s64.dll',
    'lsteamclient.dll',
    'steam.exe'
  ],
  registryWritten: true
}

/** The defaults of an unscripted dep: a success with these answers. */
export const SETUP_DEFAULTS = {
  build: '26.3.0.39832',
  componentDir:
    '/home/tester/GameLib/steam-bridge/drm/component/steamclient-layer-cx26.3.0.39832',
  runnerDir:
    '/home/tester/GameLib/steam-bridge/drm/runners/crossover-26.3.0.39832',
  valveDir: '/home/tester/GameLib/steam-bridge/drm/valve-client/1761084000',
  valveVersion: '1761084000'
}

/**
 * `script` with every unscripted sub-step spelled out as the success it answers, so a golden's `input.script` holds the
 * whole answer of every dep and a Rust replay reads it without knowing a default.
 */
export function setupScriptWithDefaults(script: SetupScript): SetupScript {
  return {
    steam: true,
    crossover: { build: SETUP_DEFAULTS.build },
    component: { dir: SETUP_DEFAULTS.componentDir, source: 'cache' },
    runner: { dir: SETUP_DEFAULTS.runnerDir, source: 'cache' },
    valve: {
      dir: SETUP_DEFAULTS.valveDir,
      version: SETUP_DEFAULTS.valveVersion,
      source: 'cache'
    },
    stage: { ok: SETUP_STAGE_OK },
    ...script
  }
}

/* eslint-disable @typescript-eslint/require-await -- the scripted deps answer the Promises the TypeScript awaits; none awaits anything itself */
/**
 * The DRM setup's sub-steps, scripted (97.1-09). Every dep `drmLaunchSetup` lets a caller override is replaced: each call is
 * recorded in the step's `rust` list as `drm_setup_<dep>` with the identifying arguments and the scripted reply, in call
 * order; the status frames go to `emits` as `gameStatusUpdate`; the runner registry is a local value (`registered()`), so a
 * golden's `registryAfter` is what the TypeScript left registered. A dep a case never scripted answers a success, so a case
 * names only what it changes. `extra` carries the slices the setup passes through to the stage (never read here).
 */
export function createSetupRig(
  profile: SteamBridgeOracleProfile,
  script: SetupScript,
  registeredStart: string | null,
  extra: Record<string, unknown> = {}
): SetupRig {
  let registered = registeredStart
  const failure = (e: SetupStepError) => ({
    status: 'error' as const,
    step: e.step,
    cause: e.cause
  })
  const record = <T>(channel: string, args: unknown[], reply: T): T => {
    const entry = profile.recordRust(channel, args)
    entry.reply = reply
    return reply
  }
  const deps = {
    ...extra,
    sendStatus: (payload: unknown) => {
      profile.sendFrontendMessage('gameStatusUpdate', payload)
    },
    isMacSteamRunning: async () => {
      const steam = script.steam ?? true
      if (typeof steam === 'object') {
        record('drm_setup_steam_check', [], { throws: steam.throws })
        throw new Error(steam.throws)
      }
      return record('drm_setup_steam_check', [], steam)
    },
    detectCrossover: async (input: { appFolder: string }) => {
      const a = script.crossover ?? { build: SETUP_DEFAULTS.build }
      if (isThrows(a)) throw new Error(a.throws)
      const reply = isFailure(a)
        ? failure(a.error)
        : { status: 'ok' as const, crossoverBuild: a.build }
      return record('drm_setup_detect_crossover', [input.appFolder], reply)
    },
    ensureComponent: async (
      input: { appFolder: string; crossoverBuild: string },
      hooks: { onFetchStart?: () => void }
    ) => {
      const a: SetupAnswer<SetupComponent> = script.component ?? {
        dir: SETUP_DEFAULTS.componentDir,
        source: 'cache'
      }
      if (isThrows(a)) throw new Error(a.throws)
      if (a && 'fetchStart' in a && a.fetchStart) hooks.onFetchStart?.()
      const reply = isFailure(a)
        ? failure(a.error)
        : { status: 'ok' as const, componentDir: a.dir, source: a.source }
      return record(
        'drm_setup_ensure_component',
        [input.appFolder, input.crossoverBuild],
        reply
      )
    },
    ensureRunner: async (
      input: {
        appFolder: string
        crossover: { crossoverBuild: string }
        component: { componentDir: string }
      },
      hooks: { onCloneStart?: () => void }
    ) => {
      const a: SetupAnswer<SetupRunner> = script.runner ?? {
        dir: SETUP_DEFAULTS.runnerDir,
        source: 'cache'
      }
      if (isThrows(a)) throw new Error(a.throws)
      if (a && 'cloneStart' in a && a.cloneStart) hooks.onCloneStart?.()
      const reply = isFailure(a)
        ? failure(a.error)
        : { status: 'ok' as const, runnerDir: a.dir, source: a.source }
      return record(
        'drm_setup_ensure_runner',
        [
          input.appFolder,
          input.crossover.crossoverBuild,
          input.component.componentDir
        ],
        reply
      )
    },
    ensureValveClient: async (
      input: { appFolder: string },
      hooks: { onFetchStart?: () => void }
    ) => {
      const a: SetupAnswer<SetupValve> = script.valve ?? {
        dir: SETUP_DEFAULTS.valveDir,
        version: SETUP_DEFAULTS.valveVersion,
        source: 'cache'
      }
      if (isThrows(a)) throw new Error(a.throws)
      if (a && 'fetchStart' in a && a.fetchStart) hooks.onFetchStart?.()
      const reply = isFailure(a)
        ? failure(a.error)
        : {
            status: 'ok' as const,
            clientDir: a.dir,
            manifestVersion: a.version,
            source: a.source
          }
      return record('drm_setup_ensure_valve_client', [input.appFolder], reply)
    },
    buildBottleSettings: (
      appId: string,
      runner: { runnerDir: string },
      form: string
    ) => {
      const args = [appId, runner.runnerDir, form]
      if (script.settings) {
        record('drm_setup_build_bottle_settings', args, {
          throws: script.settings.throws
        })
        throw new Error(script.settings.throws)
      }
      return record(
        'drm_setup_build_bottle_settings',
        args,
        setupBottleSettings(runner.runnerDir)
      )
    },
    getRunner: () =>
      registered === null ? undefined : { runner: { runnerDir: registered } },
    registerRunner: (_appId: string, runner: { runnerDir: string }) => {
      registered = runner.runnerDir
      return true
    },
    clearRunner: () => {
      registered = null
    },
    endBottleSession: async (
      appId: string,
      bottleName: string,
      timeoutMs: number
    ) =>
      record(
        'drm_setup_end_bottle_session',
        [appId, bottleName, timeoutMs],
        true
      ),
    endStockBottleSession: async (
      appId: string,
      bottleName: string,
      timeoutMs: number
    ) =>
      record(
        'drm_setup_end_stock_bottle_session',
        [appId, bottleName, timeoutMs],
        true
      ),
    stageBottle: async (input: {
      appId: string
      bottleName: string
      exePath: string
      installRoot: string
      installdir: string
      valveClientDir: string
      componentDir: string
      extraExeDirs?: string[]
      stageLogDir?: string
      bottleSettings: unknown
    }) => {
      const a: SetupAnswer<SetupStage> = script.stage ?? {
        ok: SETUP_STAGE_OK
      }
      if (isThrows(a)) throw new Error(a.throws)
      const reply = isFailure(a)
        ? failure(a.error)
        : { status: 'ok' as const, ...a.ok }
      return record(
        'drm_setup_stage_bottle',
        [
          {
            appId: input.appId,
            bottleName: input.bottleName,
            exePath: input.exePath,
            installRoot: input.installRoot,
            installdir: input.installdir,
            valveClientDir: input.valveClientDir,
            componentDir: input.componentDir,
            extraExeDirs: input.extraExeDirs ?? [],
            stageLogDir: input.stageLogDir ?? null,
            bottleSettings: input.bottleSettings
          }
        ],
        reply
      )
    }
  }
  return {
    deps,
    registered: () => registered
  }
}
/* eslint-enable @typescript-eslint/require-await */

// ---------------------------------------------------------------------------------------------
// The DRM launch rig (97.1-10)
// ---------------------------------------------------------------------------------------------

/** Where Mac Steam's client directory is, under the profile's HOME (`MAC_STEAM_CLIENT_SUBPATH`). */
const MAC_STEAM_CLIENT_REL =
  'Library/Application Support/Steam/Steam.AppBundle/Steam/Contents/MacOS'

/**
 * Seeds Mac Steam's `steamclient.dylib` (text: nothing loads it) into the fake HOME, which `launchDrmModeGame` checks for
 * before it launches. Returns the `seed.files` entry a golden holds.
 */
export function seedMacSteamDylib(
  profile: SteamBridgeOracleProfile
): Record<string, string> {
  return seedFiles(profile, {
    [`${MAC_STEAM_CLIENT_REL}/steamclient.dylib`]: 'steamclient.dylib fixture\n'
  })
}

/** The bottle settings the scripted setup registers for `appId`'s runner: what `buildBottleSettings` answers, in full. */
function launchBottleSettings(
  appId: string,
  runnerDir: string
): Record<string, unknown> {
  return {
    wineVersion: {
      bin: `${runnerDir}/CrossOver/bin/wine`,
      name: 'scripted DRM runner',
      type: 'crossover'
    },
    wineCrossoverBottle: `GameLibSteamBridge-${appId}`,
    enviromentOptions: []
  }
}

/** What a DRM launch case scripts. */
export interface DrmLaunchScript {
  /** The setup the head's `drmLaunchSetup` answers, as a setup script (defaults are spelled out). */
  setup: SetupScript
  /** The settings the setup registered, in full; defaults to {@link launchBottleSettings} over the script's runner. */
  bottleSettings?: Record<string, unknown>
  /** What `drmLaunchSetup` answers instead of a ready value: a step error or the TCP arm's `not-applicable`. */
  answer?:
    | { status: 'error'; step: string; cause: string }
    | { status: 'not-applicable'; mode: 'tcp' }
}

/**
 * The ready value of `script`: the shape `drmLaunchSetup` answers (`DrmLaunchReady`), built from the setup script's own
 * answers, with the runner's two DLL directories (`runnerVerify.ts`) the launch environment names.
 */
export function drmReadyOf(
  appId: string,
  script: DrmLaunchScript
): Record<string, unknown> {
  const s = setupScriptWithDefaults(script.setup)
  const crossover = s.crossover as SetupCrossover
  const component = s.component as SetupComponent
  const runner = s.runner as SetupRunner
  const valve = s.valve as SetupValve
  const stage = s.stage as SetupStage
  return {
    status: 'ok',
    mode: 'steamclient-layer',
    appId,
    crossover: { crossoverBuild: crossover.build },
    component: { componentDir: component.dir, source: component.source },
    runner: {
      runnerDir: runner.dir,
      source: runner.source,
      windowsDllDir: `${runner.dir}/CrossOver/lib/wine/x86_64-windows`,
      unixDllDir: `${runner.dir}/CrossOver/lib/wine/x86_64-unix`,
      wineloaderResigned: runner.wineloaderResigned ?? true
    },
    valveClient: {
      clientDir: valve.dir,
      manifestVersion: valve.version,
      source: valve.source
    },
    bottle: stage.ok,
    bottleSettings:
      script.bottleSettings ?? launchBottleSettings(appId, runner.dir),
    launchForm: 'bin/wine+CX_BOTTLE',
    anchor: { crossover: crossover.build, client: valve.version },
    progressSent: false
  }
}

/**
 * The head rig of a DRM-mode Play: `createHeadRig` with `drmLaunchSetup` answering the script's ready value (the head rig
 * records the input the head hands the setup, as it does for every case, and `takeDrmSetups` still reports it).
 */
export function createDrmLaunchRig(
  profile: SteamBridgeOracleProfile,
  head: HeadScript,
  connectivity: jest.Mock,
  appId: string,
  script: DrmLaunchScript
): HeadRig {
  const rig = createHeadRig(profile, head, connectivity)
  const drm = (
    rig.deps.steamProcesses as unknown as {
      drm: { drmLaunchSetup: (arg: unknown) => Promise<unknown> }
    }
  ).drm
  const recording = drm.drmLaunchSetup
  const answer = script.answer ?? drmReadyOf(appId, script)
  drm.drmLaunchSetup = async (arg: unknown) => {
    await recording(arg)
    return answer
  }
  return rig
}
