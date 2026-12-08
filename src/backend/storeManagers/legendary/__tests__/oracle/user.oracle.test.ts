/**
 * The legendary sign-in and sign-out oracle (91.1-04, D-10, D-11, D-13): the real `LegendaryUser.logout`
 * (and, from the `user` slice, `login`, `getUserInfo`, `isLoggedIn` and the `probeLegendarySession` session
 * probe) recorded from the TypeScript through the scripted runner of 91-06 and the recording login-window
 * seam of `loginWindowRig.ts`, before the Rust sign-in and sign-out of 91.1-09 and 91.1-10 exist. Those are
 * held to the call order, the argv, the log lines and the store effects recorded here.
 *
 * Why the order matters: the wipe order and which step is fatal are incident-driven
 * (`.planning/debug/resolved/epic-cookie-clear-read-divergence.md`). Storage clears first (it loads Epic's
 * origin, which re-seeds the jar), then the cookie sweep runs last and verifies; only the cookie step is
 * fatal, and its failure is rethrown only after the credential side (`userInfo`, the caches, `expired`,
 * `noteSignedOut`) and the `legendary cleanup` run.
 *
 * Every case is a golden `<slice>/<case>.json`. A `logout` golden is
 * `{ case, platform, input, runs: [...] }`; each element of `runs` holds one `LegendaryUser.logout` call:
 *   - `threw`: the error text, or `null` when the call resolved;
 *   - `timeline`: every observable step in order, as short text (`runner auth --delete`, `seam.clearStorage`,
 *     `rust info_wiki_cache_clear`, `store.configStore.delete userInfo`, `signIn.noteSignedOut legendary`, ...);
 *   - `runnerCalls`: the runner calls in the shape the Rust replay also records;
 *   - `seamCalls`: the login-window seam calls, each with its arguments and its answer (cookie names and
 *     domains only, never a value);
 *   - `logs`: every `backend/logger` debug, info, warning and error line;
 *   - `store`: `userInfoDeleted`, `expiredDeleted`, `cachesCleared` (the calls made in this run) and what is
 *     left afterwards (`userInfoPresent`, `expiredPresent`, `cacheEntries`);
 *   - `signIn`: the sign-in notes (`noteSignedOut`);
 *   - `rustInvocations`: the rust channels asked (the wiki cache clear);
 *   - `userJson`: whether legendary's `user.json` existed before and after the run.
 * A `user` golden records `answer` as the call resolved (absent when it resolved `undefined`, as `JSON.stringify` keeps it),
 * `threw`, the runner calls, the logs, the store calls, the sign-in notes and what is left afterwards; the exchange code
 * is the placeholder `<EXCHANGE_CODE>` everywhere except the one `argv` line.
 * A case with two logouts (`mac--twice`) has two elements, the second over the state the first left.
 *
 * What is NOT recorded: no real legendary runs and no window opens (D-18). The seam, the runner and the
 * rust channel are the injected deps; nothing is module mocked. `auth --delete` removes `user.json` as the
 * real binary does (the test deletes it after a successful scripted run). The runner answers come from the
 * real 91-03 `auth-delete` and `cleanup` transcripts, or from a transcript built here and labelled synthetic.
 *
 * A recorded answer that looks wrong is kept as recorded (D-15, D-20); the SUMMARY lists those.
 * `GAMELIB_WRITE_LEGENDARY_GOLDEN=1` writes goldens and the manifest; the default compares.
 */
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'fs'
import { userInfo } from 'os'
import { dirname, join } from 'path'
import { realTurn } from 'backend/testUtils/legendaryOracle/oracleCommon'
import {
  assertManifest,
  expectEmptyCasesToFail,
  loadTranscript,
  syncManifest,
  writeOrCompareGolden,
  type Transcript
} from 'backend/testUtils/legendaryOracle/harness'
import {
  withLibraryRig,
  type LibraryRig
} from 'backend/testUtils/legendaryOracle/libraryRig'
import type { RunnerScriptStep } from 'backend/testUtils/legendaryOracle/scriptedRunner'
import {
  createRecordingLoginWindowSeam,
  type CookieAnswer,
  type LoginWindowScript,
  type RecordedSeamCall,
  type RecordingLoginWindowSeam
} from 'backend/testUtils/legendaryOracle/loginWindowRig'
import {
  injectPlatform,
  withInjected
} from 'backend/testUtils/launchOracle/probes'
import type { OraclePlatform } from 'backend/testUtils/engineWineOracle/harness'
import type { ExecResult } from 'common/types'
import { RUST_INFO_WIKI_CACHE_CLEAR } from 'common/types/sidecarTransport'
import {
  LegendaryUser,
  type LegendaryUserDeps
} from 'backend/storeManagers/legendary/user'

const LOGOUT = 'logout'
const USER = 'user'
/** The count of logout cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const LOGOUT_FLOOR = 17
/** The count of user cases this file records. */
const USER_FLOOR = 16

type Json = Record<string, unknown>

// ---------------------------------------------------------------------------------------------
// The rig every case of both slices runs over
// ---------------------------------------------------------------------------------------------

/** The user agent Electron reports, per platform; `standardBrowserUserAgent` derives the Chrome one from it. */
const USER_AGENT_FALLBACK: Record<OraclePlatform, string> = {
  mac: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) GameLib/1.0.0 Chrome/130.0.6723.0 Electron/33.0.0 Safari/537.36',
  linux:
    'Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) GameLib/1.0.0 Chrome/130.0.6723.0 Electron/33.0.0 Safari/537.36',
  windows:
    'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) GameLib/1.0.0 Chrome/130.0.6723.0 Electron/33.0.0 Safari/537.36'
}

/** Several real event-loop turns, so the fire-and-forget `legendary cleanup` has been issued and has settled. */
const settle = async (): Promise<void> => {
  for (let turn = 0; turn < 20; turn += 1) await realTurn()
}

/** One call on a store the sign-in and sign-out touch. */
interface StoreCall {
  store: string
  op: 'set' | 'delete' | 'clear'
  key?: string
  value?: unknown
}

/** One sign-in note (`deps.signIn.outcomes`). */
interface SignInNote {
  call: 'noteSignInSucceeded' | 'noteSignedOut'
  store: string
}

interface UserCtx {
  rig: LibraryRig
  /** The deps `LegendaryUser` is given: the rig's, with the recording seam, sign-in notes and a timeline. */
  deps: LegendaryUserDeps
  seam: RecordingLoginWindowSeam
  /** Every observable step, in order. */
  timeline: string[]
  storeCalls: StoreCall[]
  notes: SignInNote[]
  /** Writes a file under legendary's config dir, as legendary would have. */
  put(rel: string, text: string): void
  userJsonPath: string
}

interface UserRigOptions {
  platform: OraclePlatform
  script: readonly RunnerScriptStep[]
  seam?: LoginWindowScript
  /** Seeds the stores and files the case starts from (not recorded as an effect of the case). */
  setup?: (ctx: Pick<UserCtx, 'rig' | 'put' | 'userJsonPath'>) => void
  /** Runs once a runner call has completed, as legendary's own files change when it finishes. */
  afterRun?: (
    parts: readonly string[],
    result: ExecResult,
    ctx: Pick<UserCtx, 'rig' | 'put' | 'userJsonPath'>
  ) => void
}

/** A synthetic account, made up. */
const ACCOUNT = {
  account_id: 'oracle-account-id',
  displayName: 'Oracle Player'
}
const USER_JSON = `${JSON.stringify(ACCOUNT, null, 2)}\n`

const traceSeam = (call: RecordedSeamCall): string =>
  call.op === 'cookiesForDomain' || call.op === 'clearCookies'
    ? `seam.${call.op} ${call.domain}`
    : `seam.${call.op}`

/** The stores a sign-in or sign-out reads or writes, and the members the oracle records on each. */
function watchStores(
  rig: LibraryRig,
  calls: StoreCall[],
  timeline: string[]
): () => void {
  const { kvs, legendary } = rig.deps.stores
  const targets: Array<[string, object, Array<'set' | 'delete' | 'clear'>]> = [
    ['configStore', kvs.configStore, ['set', 'delete']],
    ['legendaryConfigStore', legendary.legendaryConfigStore, ['set', 'delete']],
    ['installStore', legendary.installStore, ['clear']],
    ['libraryStore', legendary.libraryStore, ['clear']],
    ['gameInfoStore', legendary.gameInfoStore, ['clear']]
  ]
  const spies: jest.SpyInstance[] = []
  for (const [store, target, ops] of targets) {
    for (const op of ops) {
      const members = target as Record<string, (...args: unknown[]) => unknown>
      const original = (members[op] as (...args: unknown[]) => unknown).bind(
        target
      )
      const spy = jest.spyOn(members, op) as unknown as jest.SpyInstance
      spy.mockImplementation(((...args: unknown[]) => {
        const key = typeof args[0] === 'string' ? args[0] : undefined
        calls.push({
          store,
          op,
          ...(key === undefined ? {} : { key }),
          ...(op === 'set' ? { value: structuredClone(args[1]) } : {})
        })
        timeline.push(
          `store.${store}.${op}${key === undefined ? '' : ` ${key}`}`
        )
        return original(...args)
      }) as never)
      spies.push(spy)
    }
  }
  return () => {
    for (const spy of spies) spy.mockRestore()
  }
}

async function withUserCtx<T>(
  options: UserRigOptions,
  fn: (ctx: UserCtx) => Promise<T>
): Promise<T> {
  const timeline: string[] = []
  const storeCalls: StoreCall[] = []
  const notes: SignInNote[] = []
  const { seam: seamOptions = {} } = options
  return withLibraryRig(
    {
      script: options.script,
      rustChannels: { [RUST_INFO_WIKI_CACHE_CLEAR]: () => null },
      setup: (rig) => {
        const { configStore } = rig.deps.stores.kvs
        const {
          legendaryConfigStore,
          installStore,
          libraryStore,
          gameInfoStore
        } = rig.deps.stores.legendary
        // What a sign-out has to remove: the stored account, the expiry flag and the three legendary caches.
        configStore.set('userInfo', {
          ...ACCOUNT,
          user: 'oracle-seeded-user'
        })
        legendaryConfigStore.set('expired', true)
        installStore.set('oracle-app', {} as never)
        libraryStore.set('library', [])
        gameInfoStore.set('oracle-app', {} as never)
      }
    },
    async (rig) => {
      const userJsonPath = join(rig.profile.legendaryConfigPath, 'user.json')
      const put = (rel: string, text: string): void => {
        const target = join(rig.profile.legendaryConfigPath, ...rel.split('/'))
        mkdirSync(dirname(target), { recursive: true })
        writeFileSync(target, text)
      }
      const base = { rig, put, userJsonPath }
      options.setup?.(base)
      const seam = createRecordingLoginWindowSeam(seamOptions, (call) =>
        timeline.push(traceSeam(call))
      )
      // The runner call is a step of the timeline, and finishing it is when legendary's files change.
      const realCallRunner = rig.deps.commandRunner.callRunner
      rig.deps.commandRunner.callRunner = async (
        parts,
        runner,
        callOptions
      ) => {
        timeline.push(`runner ${parts.join(' ')}`)
        const result = await realCallRunner(parts, runner, callOptions)
        options.afterRun?.(parts, result, base)
        return result
      }
      const deps = {
        ...rig.deps,
        appInfo: {
          ...rig.deps.appInfo,
          userAgentFallback: USER_AGENT_FALLBACK[options.platform]
        },
        loginWindowSeam: seam.slot,
        requestRustInvoke: ((
          ...args: Parameters<typeof rig.deps.requestRustInvoke>
        ) => {
          timeline.push(`rust ${args[0]}`)
          return rig.deps.requestRustInvoke(...args)
        }) as typeof rig.deps.requestRustInvoke,
        signIn: {
          outcomes: {
            noteSignInSucceeded: (store: string) => {
              notes.push({ call: 'noteSignInSucceeded', store })
              timeline.push(`signIn.noteSignInSucceeded ${store}`)
            },
            noteSignedOut: (store: string) => {
              notes.push({ call: 'noteSignedOut', store })
              timeline.push(`signIn.noteSignedOut ${store}`)
            }
          }
        }
      } as unknown as LegendaryUserDeps
      const restoreStores = watchStores(rig, storeCalls, timeline)
      try {
        return await withInjected([injectPlatform(options.platform)], () =>
          fn({
            rig,
            deps,
            seam,
            timeline,
            storeCalls,
            notes,
            put,
            userJsonPath
          })
        )
      } finally {
        restoreStores()
      }
    }
  )
}

/**
 * Starts `start`, waits until the scripted runner has seen its call, then fires the abort id (what the
 * renderer's cancel does), and answers what `start` resolved to. The run under that id ends with
 * `{ abort: true }`.
 */
async function abortWhileRunning<T>(
  rig: LibraryRig,
  id: string,
  start: () => Promise<T>
): Promise<T> {
  const before = rig.runner?.calls.length ?? 0
  const pending = start()
  for (let turn = 0; turn < 1000; turn += 1) {
    if ((rig.runner?.calls.length ?? 0) > before) break
    await Promise.resolve()
  }
  rig.runner?.aborts.call(id)
  return pending
}

// --- Transcripts built here (labelled synthetic, D-04) --------------------------------------------

type Exit = { code: number | null; signal: string | null }
const EXIT_OK: Exit = { code: 0, signal: null }
const EXIT_1: Exit = { code: 1, signal: null }

/** A transcript written in the test: invented text, labelled synthetic. */
const invented = (
  caseId: string,
  exit: Exit,
  ...chunks: Array<['stdout' | 'stderr', string]>
): Transcript => ({
  caseId,
  chunks: chunks.map(([pipe, text]) => ({ pipe, delayMs: 0, text })),
  meta: { source: 'synthetic', exit },
  text: chunks.map(([, text]) => text).join('')
})

/** What each step of a case's script is, as the golden records it. */
const describeStep = (step: RunnerScriptStep): Json => ({
  argv: step.argv ?? null,
  fragment: step.fragment ?? 'recorded',
  transcript:
    typeof step.transcript === 'string'
      ? step.transcript
      : {
          caseId: step.transcript.caseId,
          source: step.transcript.meta.source,
          exit: step.transcript.meta.exit,
          chunks: step.transcript.chunks.map(({ pipe, text }) => ({
            pipe,
            text
          }))
        }
})

/** The OS user name is host specific; every string that is exactly it is recorded as a placeholder. */
function withOsUserPlaceholder<T>(value: T): T {
  const name = userInfo().username
  const walk = (entry: unknown): unknown => {
    if (typeof entry === 'string') return entry === name ? '<OS_USER>' : entry
    if (Array.isArray(entry)) return entry.map(walk)
    if (entry !== null && typeof entry === 'object') {
      return Object.fromEntries(
        Object.entries(entry as Record<string, unknown>).map(([k, v]) => [
          k,
          walk(v)
        ])
      )
    }
    return entry
  }
  return walk(value) as T
}

// ---------------------------------------------------------------------------------------------
// The logout slice
// ---------------------------------------------------------------------------------------------

/** The five Epic-owned apex domains the wipe sweeps, in the order `EPIC_COOKIE_HOSTS` lists them. */
const HOSTS = [
  'epicgames.com',
  'fortnite.com',
  'unrealengine.com',
  'twinmotion.com',
  'metahuman.com'
] as const
type Host = (typeof HOSTS)[number]

/** Cookies of the other launchers sharing the app-wide jar, so a read of the whole jar is never empty. */
const OTHER_LAUNCHERS_COOKIES = 31

type Jar = Required<Pick<LoginWindowScript, 'reads' | 'clears'>> & {
  reads: Record<string, CookieAnswer[]>
  clears: Record<string, number>
}

/**
 * A jar holding `counts` Epic cookies per host that the clear removes: each host is read before its clear
 * (the whole jar and this host's cookies), after it, and once more in the closing sweep, which sees the
 * jar with every Epic cookie gone.
 */
function clearedJar(counts: Partial<Record<Host, number>> = {}): Jar {
  const reads: Record<string, CookieAnswer[]> = {}
  const clears: Record<string, number> = {}
  let remaining = HOSTS.reduce((sum, host) => sum + (counts[host] ?? 0), 0)
  for (const host of HOSTS) {
    const count = counts[host] ?? 0
    reads[host] = [
      { total: OTHER_LAUNCHERS_COOKIES + remaining, matched: count },
      { total: OTHER_LAUNCHERS_COOKIES + remaining - count, matched: 0 },
      { total: OTHER_LAUNCHERS_COOKIES, matched: 0 }
    ]
    clears[host] = count
    remaining -= count
  }
  return { reads, clears }
}

interface LogoutCase {
  id: string
  platform: OraclePlatform
  /** What the seam answers; the jar and the storage report unless the case says otherwise. */
  seam: LoginWindowScript
  /** How `legendary auth --delete` ends (default: it ran). */
  authDelete?: 'ok' | 'error' | 'abort'
  /** How many times `logout` runs on the one profile (default 1). */
  runs?: number
}

const STORAGE_CLEARED = {
  localStorage: 4,
  sessionStorage: 1,
  indexedDB: 2,
  caches: 0,
  serviceWorkers: 0
} as const

/** The window the hidden-window platforms open for the cookie sweep, and the close that follows. */
const HIDDEN_WINDOW = { open: 'oracle-window-1', close: true } as const

/** `jar` with one read answer replaced (`nth` counts from 1). */
function withRead(
  jar: Jar,
  host: Host,
  nth: number,
  answer: CookieAnswer
): Jar {
  const list = [...(jar.reads[host] ?? [])]
  list[nth - 1] = answer
  return { ...jar, reads: { ...jar.reads, [host]: list } }
}

/** A jar that is cleared in a first logout and already clean in a second: reads and clears for both. */
function clearedThenCleanJar(counts: Partial<Record<Host, number>>): {
  reads: Record<string, CookieAnswer[]>
  clears: Record<string, number[]>
} {
  const first = clearedJar(counts)
  const second = clearedJar()
  return {
    reads: Object.fromEntries(
      HOSTS.map((host) => [
        host,
        [...(first.reads[host] ?? []), ...(second.reads[host] ?? [])]
      ])
    ),
    clears: Object.fromEntries(
      HOSTS.map((host) => [host, [first.clears[host] ?? 0, 0]])
    )
  }
}

const EPIC_COOKIES = {
  'epicgames.com': 5,
  'fortnite.com': 1,
  'unrealengine.com': 1
} as const

const LOGOUT_CASES: LogoutCase[] = [
  {
    id: 'logout--mac--cookies-cleared',
    platform: 'mac',
    seam: { ...clearedJar(EPIC_COOKIES), storage: STORAGE_CLEARED }
  },
  // Nothing to clear: every host is proven empty, so a total of zero is not fatal.
  {
    id: 'logout--mac--clean-jar',
    platform: 'mac',
    seam: { ...clearedJar(), storage: STORAGE_CLEARED }
  },
  // The closing sweep still sees two fortnite.com cookies: the clear did not hold, which is fatal.
  {
    id: 'logout--mac--residual-after-clear',
    platform: 'mac',
    seam: {
      ...withRead(clearedJar(EPIC_COOKIES), 'fortnite.com', 3, {
        total: OTHER_LAUNCHERS_COOKIES + 2,
        matched: 2
      }),
      storage: STORAGE_CLEARED
    }
  },
  // One census read rejects: non-fatal, the evidence for that side is unavailable.
  {
    id: 'logout--mac--census-read-fails',
    platform: 'mac',
    seam: {
      ...withRead(clearedJar(EPIC_COOKIES), 'unrealengine.com', 1, {
        rejects: 'oracle: the cookie read failed'
      }),
      storage: STORAGE_CLEARED
    }
  },
  // The closing sweep cannot read one host, so the clear cannot be certified: fatal, never "0 remain".
  {
    id: 'logout--mac--verification-cannot-confirm',
    platform: 'mac',
    seam: {
      ...withRead(clearedJar(EPIC_COOKIES), 'metahuman.com', 3, {
        rejects: 'oracle: the verification read failed'
      }),
      storage: STORAGE_CLEARED
    }
  },
  // Linux and Windows have no default-data-store fallback: a hidden window carries the cookie store.
  {
    id: 'logout--linux--hidden-window',
    platform: 'linux',
    seam: {
      ...clearedJar(EPIC_COOKIES),
      ...HIDDEN_WINDOW,
      storage: STORAGE_CLEARED
    }
  },
  {
    id: 'logout--windows--hidden-window',
    platform: 'windows',
    seam: {
      ...clearedJar(EPIC_COOKIES),
      ...HIDDEN_WINDOW,
      storage: STORAGE_CLEARED
    }
  },
  // The window close rejects: logged and non-fatal.
  {
    id: 'logout--linux--close-fails',
    platform: 'linux',
    seam: {
      ...clearedJar(EPIC_COOKIES),
      open: 'oracle-window-1',
      close: { rejects: 'oracle: the window could not be closed' },
      storage: STORAGE_CLEARED
    }
  },
  // The storage step is not fatal: the cookie sweep and the credential side still run.
  {
    id: 'logout--mac--storage-step-throws',
    platform: 'mac',
    seam: {
      ...clearedJar(EPIC_COOKIES),
      storage: { rejects: 'oracle: the storage clear failed' }
    }
  },
  // The cookie step is the one fatal step: rethrown after the credential side and `legendary cleanup`.
  {
    id: 'logout--mac--cookie-step-throws',
    platform: 'mac',
    seam: {
      ...clearedJar(EPIC_COOKIES),
      clears: {
        ...clearedJar(EPIC_COOKIES).clears,
        'epicgames.com': { rejects: 'oracle: the cookie clear failed' }
      },
      storage: STORAGE_CLEARED
    }
  },
  // The jar proved epicgames.com held cookies and the clear reports it removed none: fatal for that host.
  {
    id: 'logout--mac--clear-removes-nothing',
    platform: 'mac',
    seam: {
      ...clearedJar(EPIC_COOKIES),
      clears: { ...clearedJar(EPIC_COOKIES).clears, 'epicgames.com': 0 },
      storage: STORAGE_CLEARED
    }
  },
  // No census read answers: an unreadable jar is never taken for an empty one, so removing nothing is fatal.
  {
    id: 'logout--mac--jar-unreadable',
    platform: 'mac',
    seam: {
      reads: Object.fromEntries(
        HOSTS.map((host) => [
          host,
          [{ rejects: 'oracle: the jar cannot be read' }]
        ])
      ),
      clears: Object.fromEntries(HOSTS.map((host) => [host, 0])),
      storage: STORAGE_CLEARED
    }
  },
  // No seam is installed: each step acquires it itself, so the credential side and cleanup still run.
  {
    id: 'logout--mac--seam-missing',
    platform: 'mac',
    seam: { seamMissing: true }
  },
  // `legendary auth --delete` errors: logged, and the wipe continues as if it had run.
  {
    id: 'logout--mac--auth-delete-error',
    platform: 'mac',
    authDelete: 'error',
    seam: { ...clearedJar(EPIC_COOKIES), storage: STORAGE_CLEARED }
  },
  // The error and a fatal cookie step: the failure is rethrown, after everything else ran.
  {
    id: 'logout--mac--auth-delete-error-and-cookie-step-throws',
    platform: 'mac',
    authDelete: 'error',
    seam: {
      ...clearedJar(EPIC_COOKIES),
      clears: {
        ...clearedJar(EPIC_COOKIES).clears,
        'epicgames.com': { rejects: 'oracle: the cookie clear failed' }
      },
      storage: STORAGE_CLEARED
    }
  },
  // The user aborted (the app is exiting): the fatal failure is not rethrown.
  {
    id: 'logout--mac--auth-delete-abort-and-cookie-step-throws',
    platform: 'mac',
    authDelete: 'abort',
    seam: {
      ...clearedJar(EPIC_COOKIES),
      clears: {
        ...clearedJar(EPIC_COOKIES).clears,
        'epicgames.com': { rejects: 'oracle: the cookie clear failed' }
      },
      storage: STORAGE_CLEARED
    }
  },
  // Two logouts on one profile: the second runs over what the first left (idempotency).
  {
    id: 'logout--mac--twice',
    platform: 'mac',
    runs: 2,
    seam: { ...clearedThenCleanJar(EPIC_COOKIES), storage: STORAGE_CLEARED }
  }
]

const AUTH_DELETE_ERROR = invented('auth-delete-error', EXIT_1, [
  'stderr',
  '[cli] ERROR: could not remove the user data\n'
])
const AUTH_DELETE_ABORT = invented(
  'auth-delete-abort',
  EXIT_OK,
  ['stderr', '[cli] INFO: Removing user data...\n'],
  ['stderr', '[cli] INFO: User data deleted.\n']
)

/** The runner script of a logout case: per run, `auth --delete` then the fire-and-forget `cleanup`. */
function logoutScript(c: LogoutCase): RunnerScriptStep[] {
  const authDelete: string | Transcript =
    c.authDelete === 'error'
      ? AUTH_DELETE_ERROR
      : c.authDelete === 'abort'
        ? AUTH_DELETE_ABORT
        : 'auth-delete'
  return Array.from({ length: c.runs ?? 1 }, () => [
    { argv: ['auth', '--delete'], transcript: authDelete },
    { argv: ['cleanup'], transcript: 'cleanup' }
  ]).flat()
}

interface Offsets {
  timeline: number
  logs: number
  runnerCalls: number
  seamCalls: number
  storeCalls: number
  notes: number
  rustInvocations: number
}
const ZERO: Offsets = {
  timeline: 0,
  logs: 0,
  runnerCalls: 0,
  seamCalls: 0,
  storeCalls: 0,
  notes: 0,
  rustInvocations: 0
}

const runLogoutCase = async (c: LogoutCase): Promise<void> => {
  const script = logoutScript(c)
  const runs: Json[] = []
  await withUserCtx(
    {
      platform: c.platform,
      script,
      seam: c.seam,
      setup: ({ put }) => put('user.json', USER_JSON),
      afterRun: (parts, result, { userJsonPath }) => {
        // `legendary auth --delete` removes the stored account when it ran to the end.
        if (
          parts[0] === 'auth' &&
          parts[1] === '--delete' &&
          !result.error &&
          !result.abort
        ) {
          rmSync(userJsonPath, { force: true })
        }
      }
    },
    async (ctx) => {
      let from = ZERO
      for (let run = 1; run <= (c.runs ?? 1); run += 1) {
        const userJsonBefore = existsSync(ctx.userJsonPath)
        let threw: string | null = null
        try {
          if (c.authDelete === 'abort') {
            await abortWhileRunning(ctx.rig, 'legendary-logout', () =>
              LegendaryUser.logout(ctx.deps)
            )
          } else {
            await LegendaryUser.logout(ctx.deps)
          }
        } catch (error) {
          threw = String(error)
        }
        await settle()
        const rec = ctx.rig.record()
        const logs = rec.logs as unknown[]
        const runnerCalls = rec.runnerCalls as unknown[]
        const rustInvocations = rec.rustInvocations as unknown[]
        const storeCalls = ctx.storeCalls.slice(from.storeCalls)
        const { kvs, legendary } = ctx.rig.deps.stores
        runs.push({
          run,
          threw,
          userJson: {
            before: userJsonBefore,
            after: existsSync(ctx.userJsonPath)
          },
          timeline: ctx.timeline.slice(from.timeline),
          runnerCalls: runnerCalls.slice(from.runnerCalls),
          seamCalls: ctx.rig.profile.normaliseValue(
            ctx.seam.calls.slice(from.seamCalls)
          ),
          logs: logs.slice(from.logs),
          store: {
            userInfoDeleted: storeCalls.some(
              (call) =>
                call.store === 'configStore' &&
                call.op === 'delete' &&
                call.key === 'userInfo'
            ),
            expiredDeleted: storeCalls.some(
              (call) =>
                call.store === 'legendaryConfigStore' &&
                call.op === 'delete' &&
                call.key === 'expired'
            ),
            cachesCleared: [
              'installStore',
              'libraryStore',
              'gameInfoStore'
            ].every((name) =>
              storeCalls.some(
                (call) => call.store === name && call.op === 'clear'
              )
            ),
            userInfoPresent:
              kvs.configStore.get_nodefault('userInfo') !== undefined,
            expiredPresent:
              legendary.legendaryConfigStore.get_nodefault('expired') !==
              undefined,
            cacheEntries:
              legendary.installStore.entries().length +
              legendary.libraryStore.entries().length +
              legendary.gameInfoStore.entries().length
          },
          signIn: ctx.notes.slice(from.notes),
          rustInvocations: rustInvocations.slice(from.rustInvocations)
        })
        from = {
          timeline: ctx.timeline.length,
          logs: logs.length,
          runnerCalls: runnerCalls.length,
          seamCalls: ctx.seam.calls.length,
          storeCalls: ctx.storeCalls.length,
          notes: ctx.notes.length,
          rustInvocations: rustInvocations.length
        }
      }
      ctx.rig.runner?.expectAllConsumed()
      writeOrCompareGolden(
        LOGOUT,
        c.id,
        withOsUserPlaceholder({
          case: c.id,
          platform: c.platform,
          input: {
            userAgentFallback: USER_AGENT_FALLBACK[c.platform],
            seam: c.seam,
            authDelete: c.authDelete ?? 'ok',
            runnerScript: script.map(describeStep)
          },
          runs
        })
      )
    }
  )
}

describe('legendary sign-in and sign-out oracle: logout', () => {
  it.each(LOGOUT_CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    await runLogoutCase(c)
  })

  it('has the vacuous-pass guards', () => {
    const ids = LOGOUT_CASES.map((c) => c.id)
    syncManifest(LOGOUT, ids, LOGOUT_FLOOR)
    assertManifest(LOGOUT, ids, LOGOUT_FLOOR)
  })

  it('an empty case list fails the floor', () => {
    expectEmptyCasesToFail(LOGOUT, LOGOUT_FLOOR)
  })
})

// ---------------------------------------------------------------------------------------------
// The user slice: login, user info, isLoggedIn and the session probe (D-11)
// ---------------------------------------------------------------------------------------------

/**
 * The exchange code every login case passes. It is made up. It may appear in a golden only as the recorded
 * `--code` argv value (the `argv` line of a login golden); a log line, an event or an error text that
 * echoed it fails the case before anything is written.
 */
const EXCHANGE_CODE = 'oracle-exchange-code-91-1'
const CODE_PLACEHOLDER = '<EXCHANGE_CODE>'

/** What a user case does once its rig is up. */
interface UserCase {
  id: string
  /** The group the case belongs to (recorded). */
  flow: 'login' | 'user-info' | 'is-logged-in' | 'probe'
  /** The runner answers. */
  script?: readonly RunnerScriptStep[]
  /** The content of legendary's `user.json` when the case starts, or absent. */
  userJson?: string
  /** The code `login` is given. */
  code?: string
  /** The abort id fired while the run is going (the renderer's cancel). */
  abortId?: string
  run: (ctx: UserCtx, abortId: string | undefined) => Promise<unknown>
}

/** A successful `auth --code` ends with legendary having written the account it signed in. */
const writesUserJson = (
  parts: readonly string[],
  result: ExecResult,
  { put }: { put: (rel: string, text: string) => void }
): void => {
  if (
    parts[0] === 'auth' &&
    parts[1] === '--code' &&
    !result.error &&
    !result.abort &&
    !result.stderr.includes('ERROR')
  ) {
    put('user.json', USER_JSON)
  }
}

const loginRun =
  (code: string) =>
  (ctx: UserCtx, abortId: string | undefined): Promise<unknown> =>
    abortId === undefined
      ? LegendaryUser.login(ctx.deps, code)
      : abortWhileRunning(ctx.rig, abortId, () =>
          LegendaryUser.login(ctx.deps, code)
        )

/**
 * Retired after the cut-over (91.1-12, D-13): `probeLegendarySession` now asks Rust (`legendary_probe`), so the TypeScript no longer
 * runs the recorded `status --json` flow and the probe cases cannot be recorded or compared from it. They are listed in
 * `RETIRED_AFTER_CUTOVER`; compare and write mode skip their recording, their goldens stay as the committed reference, and the Rust
 * replay (`golden_login.rs`, `every_probe_golden_replays`) holds `auth::probe` to them. A test below asserts each retired golden
 * still exists and that the Rust replay names the slice and the probe flow.
 */
const probeRun = (_abortId?: string) => (): Promise<unknown> =>
  Promise.reject(
    new Error('retired after the 91.1-12 cut-over: replayed in Rust')
  )

const AUTH_CODE = ['auth', '--code', EXCHANGE_CODE] as const
const STATUS = ['status', '--json'] as const

const LOGIN_DONE = invented(
  'auth-code-done',
  EXIT_OK,
  ['stderr', '[Core] INFO: Getting authentication token...\n'],
  ['stderr', '[cli] INFO: Successfully logged in as "Oracle Player"\n']
)
const LOGIN_ERROR_IN_STDERR = invented('auth-code-error-logging-in', EXIT_OK, [
  'stderr',
  '[cli] ERROR: Logging in failed: the exchange code was not accepted\n'
])
const LOGIN_RUNNER_ERROR = invented('auth-code-runner-error', EXIT_1, [
  'stderr',
  '[cli] ERROR: legendary stopped unexpectedly\n'
])
const LOGIN_ABORTED = invented(
  'auth-code-aborted',
  EXIT_OK,
  ['stderr', '[Core] INFO: Getting authentication token...\n'],
  ['stderr', '[cli] INFO: Successfully logged in as "Oracle Player"\n']
)
const STATUS_NOT_LOGGED_IN = invented('status-json-not-logged-in', EXIT_OK, [
  'stdout',
  '{"account": "<not logged in>", "games_available": 0, "games_installed": 0, "egl_sync_enabled": false, "config_directory": "<CONFIG>"}\n'
])
const STATUS_RUNNER_ERROR = invented('status-json-runner-error', EXIT_1, [
  'stderr',
  '[cli] ERROR: legendary stopped unexpectedly\n'
])
const STATUS_UNPARSEABLE = invented('status-json-unparseable', EXIT_OK, [
  'stdout',
  'this is not a status document\n'
])

const USER_CASES: UserCase[] = [
  {
    id: 'user--login--done',
    flow: 'login',
    code: EXCHANGE_CODE,
    script: [{ argv: AUTH_CODE, transcript: LOGIN_DONE }],
    run: loginRun(EXCHANGE_CODE)
  },
  {
    id: 'user--login--error-logging-in-in-stderr',
    flow: 'login',
    code: EXCHANGE_CODE,
    script: [{ argv: AUTH_CODE, transcript: LOGIN_ERROR_IN_STDERR }],
    run: loginRun(EXCHANGE_CODE)
  },
  {
    id: 'user--login--runner-error',
    flow: 'login',
    code: EXCHANGE_CODE,
    script: [{ argv: AUTH_CODE, transcript: LOGIN_RUNNER_ERROR }],
    run: loginRun(EXCHANGE_CODE)
  },
  {
    id: 'user--login--abort',
    flow: 'login',
    code: EXCHANGE_CODE,
    abortId: 'legendary-login',
    script: [{ argv: AUTH_CODE, transcript: LOGIN_ABORTED }],
    run: loginRun(EXCHANGE_CODE)
  },
  // An empty code never reaches the runner: the schema refuses it before the call.
  {
    id: 'user--login--empty-code',
    flow: 'login',
    code: '',
    script: [],
    run: loginRun('')
  },
  {
    id: 'user--user-info--present',
    flow: 'user-info',
    userJson: USER_JSON,
    run: (ctx) => Promise.resolve(LegendaryUser.getUserInfo(ctx.deps))
  },
  // No `user.json`: the stored account is deleted and the answer is undefined.
  {
    id: 'user--user-info--absent',
    flow: 'user-info',
    run: (ctx) => Promise.resolve(LegendaryUser.getUserInfo(ctx.deps))
  },
  {
    id: 'user--user-info--corrupted',
    flow: 'user-info',
    userJson: '{ "account_id": "oracle-account-id", "displayName": \n',
    run: (ctx) => Promise.resolve(LegendaryUser.getUserInfo(ctx.deps))
  },
  {
    id: 'user--is-logged-in--present',
    flow: 'is-logged-in',
    userJson: USER_JSON,
    run: (ctx) => Promise.resolve(LegendaryUser.isLoggedIn(ctx.deps))
  },
  {
    id: 'user--is-logged-in--absent',
    flow: 'is-logged-in',
    run: (ctx) => Promise.resolve(LegendaryUser.isLoggedIn(ctx.deps))
  },
  {
    id: 'user--probe--signed-in',
    flow: 'probe',
    script: [{ argv: STATUS, transcript: 'status-json' }],
    run: probeRun()
  },
  {
    id: 'user--probe--expired-token',
    flow: 'probe',
    script: [{ argv: STATUS, transcript: 'status-json-expired-token' }],
    run: probeRun()
  },
  {
    id: 'user--probe--signed-out',
    flow: 'probe',
    script: [{ argv: STATUS, transcript: STATUS_NOT_LOGGED_IN }],
    run: probeRun()
  },
  {
    id: 'user--probe--runner-error',
    flow: 'probe',
    script: [{ argv: STATUS, transcript: STATUS_RUNNER_ERROR }],
    run: probeRun()
  },
  {
    id: 'user--probe--abort',
    flow: 'probe',
    abortId: 'signin-probe-legendary',
    script: [{ argv: STATUS, transcript: 'status-json' }],
    run: probeRun('signin-probe-legendary')
  },
  {
    id: 'user--probe--unparseable-output',
    flow: 'probe',
    script: [{ argv: STATUS, transcript: STATUS_UNPARSEABLE }],
    run: probeRun()
  }
]

/** `value` with the exchange code replaced by its placeholder in every string (the code stays on the `argv` line). */
function redactCode<T>(value: T): T {
  const walk = (entry: unknown): unknown => {
    if (typeof entry === 'string') {
      return entry.split(EXCHANGE_CODE).join(CODE_PLACEHOLDER)
    }
    if (Array.isArray(entry)) return entry.map(walk)
    if (entry !== null && typeof entry === 'object') {
      return Object.fromEntries(
        Object.entries(entry as Record<string, unknown>).map(([k, v]) => [
          k,
          walk(v)
        ])
      )
    }
    return entry
  }
  return walk(value) as T
}

const runUserCase = async (c: UserCase): Promise<void> => {
  const script = c.script ?? []
  await withUserCtx(
    {
      platform: 'mac',
      script,
      setup: ({ put }) => {
        if (c.userJson !== undefined) put('user.json', c.userJson)
      },
      afterRun: writesUserJson
    },
    async (ctx) => {
      let answer: unknown
      let threw: string | null = null
      try {
        answer = await c.run(ctx, c.abortId)
      } catch (error) {
        threw = String(error)
      }
      await settle()
      const rec = ctx.rig.record()
      const { kvs, legendary } = ctx.rig.deps.stores
      ctx.rig.runner?.expectAllConsumed()
      const body = {
        case: c.id,
        flow: c.flow,
        platform: 'mac',
        input: {
          exchangeCode: c.code ?? null,
          userJson: c.userJson ?? null,
          abortId: c.abortId ?? null,
          runnerScript: script.map(describeStep)
        },
        answer,
        threw,
        timeline: ctx.timeline,
        runnerCalls: rec.runnerCalls,
        logs: rec.logs,
        storeCalls: ctx.storeCalls,
        signIn: ctx.notes,
        after: {
          userInfo: kvs.configStore.get_nodefault('userInfo') ?? null,
          expiredPresent:
            legendary.legendaryConfigStore.get_nodefault('expired') !==
            undefined,
          userJsonPresent: existsSync(ctx.userJsonPath)
        }
      }
      // What the code under test wrote (its log lines, its answer, its error, its store calls) must not echo the
      // code. The argv it ran with is the one place the code is recorded: it is written once, on the `argv` line,
      // and everywhere else the argv shows the placeholder.
      expect(
        JSON.stringify({
          answer,
          threw,
          logs: rec.logs,
          storeCalls: ctx.storeCalls,
          signIn: ctx.notes,
          after: body.after
        })
      ).not.toContain(EXCHANGE_CODE)
      writeOrCompareGolden(USER, c.id, {
        ...ctx.rig.profile.normaliseValue(
          withOsUserPlaceholder(redactCode(body))
        ),
        ...(c.code ? { argv: ['auth', '--code', c.code].join(' ') } : {})
      })
    }
  )
}

const isRetired = (c: UserCase): boolean => c.flow === 'probe'
const RETIRED_AFTER_CUTOVER: readonly string[] = USER_CASES.filter(
  isRetired
).map((c) => c.id)

const RUST_CRATE = join(
  __dirname,
  ...Array<string>(6).fill('..'),
  'src-tauri',
  'crates',
  'gamelib-legendary',
  'tests'
)
const RUST_REPLAY = join(RUST_CRATE, 'golden_login.rs')
const GOLDEN_DIR = join(RUST_CRATE, 'fixtures', 'golden', USER)

describe('legendary sign-in and sign-out oracle: user', () => {
  it.each(
    USER_CASES.filter((c) => !isRetired(c)).map((c) => [c.id, c] as const)
  )('%s', async (_id, c) => {
    await runUserCase(c)
  })

  it('the probe cases are retired from compare mode: each golden stays and the Rust replay names them', () => {
    // Anti-vacuity: the retired list is exactly the probe cases and is not empty, and every other case still compares.
    expect(RETIRED_AFTER_CUTOVER).toHaveLength(6)
    expect(
      RETIRED_AFTER_CUTOVER.every((id) => id.startsWith('user--probe--'))
    ).toBe(true)
    expect(
      USER_CASES.filter((c) => !isRetired(c)).every(
        (c) => !c.id.startsWith('user--probe--')
      )
    ).toBe(true)
    for (const id of RETIRED_AFTER_CUTOVER) {
      expect({
        id,
        golden: existsSync(join(GOLDEN_DIR, `${id}.json`))
      }).toEqual({ id, golden: true })
    }
    // The Rust replay holds `auth::probe` to them: it replays the probe flow and as many cases.
    const replay = readFileSync(RUST_REPLAY, 'utf8')
    expect(replay).toContain('golden["flow"] == "probe"')
    expect(replay).toContain(
      `assert_eq!(all.len(), ${RETIRED_AFTER_CUTOVER.length}, "the probe cases");`
    )
  })

  it('has the vacuous-pass guards', () => {
    const ids = USER_CASES.map((c) => c.id)
    syncManifest(USER, ids, USER_FLOOR)
    assertManifest(USER, ids, USER_FLOOR)
  })

  it('an empty case list fails the floor', () => {
    expectEmptyCasesToFail(USER, USER_FLOOR)
  })

  it('every transcript a case scripts is committed and says whether it is real', () => {
    const names = new Set<string>()
    for (const c of USER_CASES) {
      for (const step of c.script ?? []) {
        if (typeof step.transcript === 'string') names.add(step.transcript)
      }
    }
    expect(names.size).toBeGreaterThan(0)
    for (const name of names) {
      expect(['real', 'synthetic']).toContain(loadTranscript(name).meta.source)
    }
  })
})
