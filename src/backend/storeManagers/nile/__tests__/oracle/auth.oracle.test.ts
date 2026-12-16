/**
 * The nile auth oracle (92.2-04, D-13, D-15, D-18): what `NileUser.getLoginData`, `login`, `logout` and
 * `getUserData` do and return, failure paths included, recorded from the TypeScript before 92.2 ports them
 * into `gamelib-nile`. Every case is a golden `auth/<case>.json` under the gamelib-nile fixtures.
 *
 * No expected value is typed by hand: `GAMELIB_WRITE_NILE_GOLDEN=1` writes the goldens and the default run
 * compares. Each case runs on a fresh `withNileOracleProfile` (two-profile rule, isolated arm) on an injected
 * platform, over the real runner adapter and a scripted transport. Every nile reply is a labelled synthetic
 * one in nile's output shape with obviously fake values (`synthetic-...`): the real `auth-login-data`
 * transcript is replayed by the parser tests of 92.2-13, so this file does not wait for 92.2-03. A golden
 * carries what the entry returned or threw, the stores it left, the probe outcomes, the frames sent to the
 * renderer, the login-window seam calls and the general-log lines (level, prefix and message).
 *
 * Case ids are `<what>--<platform>`. A malformed-JSON reply is an empty one, whose parse message is the same
 * on every Node this repo supports.
 */
import { mkdirSync, writeFileSync } from 'fs'
import { join } from 'path'
import { bindLogTransport, flushLogForwarder } from 'backend/logger'
import type { LogFrame } from 'common/types/sidecarTransport'
import { NileUser } from 'backend/storeManagers/nile/user'
import { deriveNilePaths } from 'backend/storeManagers/nile/constants'
import type { AppSettings } from 'common/types'
import type {
  NileLoginData,
  NileRegisterData,
  NileUserData
} from 'common/types/nile'
import type {
  LoginWindowCookieRead,
  LoginWindowSeam
} from 'backend/login/loginWindowSeam'
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  withNileOracleProfile,
  writeOrCompareGolden,
  type NileOracleProfile,
  type OraclePlatform
} from 'backend/testUtils/nileOracle/harness'
import {
  createNileCaseRig,
  nileGolden,
  settle,
  type NileCaseRig,
  type NileRunnerStep
} from 'backend/testUtils/nileOracle/scriptedRunner'

const FAMILY = 'auth'
/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const CASE_FLOOR = 51

const PLATFORMS: readonly OraclePlatform[] = ['darwin', 'linux', 'win32']

const USER: NileUserData = { user_id: 'synthetic-user', name: 'Synthetic User' }
const REGISTER: NileRegisterData = {
  code: 'synthetic-code-0001',
  code_verifier: 'synthetic-verifier-0001',
  serial: 'synthetic-serial-0001',
  client_id: 'synthetic-client-0001'
}
const LOGIN_DATA: NileLoginData = {
  url: 'https://example.invalid/ap/signin?synthetic=1',
  client_id: 'synthetic-client-0001',
  code_verifier: 'synthetic-verifier-0001',
  serial: 'synthetic-serial-0001'
}
const REGISTER_ARGV = [
  'register',
  '--code',
  REGISTER.code,
  '--code-verifier',
  REGISTER.code_verifier,
  '--serial',
  REGISTER.serial,
  '--client-id',
  REGISTER.client_id
]
const SUCCESS_LINE =
  '[AUTH_MANAGER]: Succesfully registered a device with synthetic-device'

const loginDataStep = (label: string): NileRunnerStep => ({
  label,
  argv: ['auth', '--login', '--non-interactive'],
  reply: { stdout: JSON.stringify(LOGIN_DATA), stderr: '' }
})

// ---------------------------------------------------------------------------------------------
// Seams a case reads
// ---------------------------------------------------------------------------------------------

/** The general-log lines, read from the logger's own transport bound to a recorder (no module is mocked). */
const frames: LogFrame[] = []
beforeAll(() => {
  bindLogTransport({
    send(frame, onWritten) {
      frames.push(frame)
      onWritten()
      return true
    },
    onReady() {
      // Never backed up.
    }
  })
})

/** The general-log lines sent since the last call, as `LEVEL prefix: message`. */
async function takeLog(): Promise<string[]> {
  await flushLogForwarder()
  const lines = frames
    .splice(0)
    .flatMap((frame) => frame.batch)
    .filter((batch) => batch.target.kind === 'general')
    .flatMap((batch) =>
      batch.entries.flatMap((entry) =>
        'line' in entry
          ? [`${entry.line.level} ${entry.line.prefix}: ${entry.line.msg}`]
          : []
      )
    )
  return lines
}

interface SeamPlan {
  /** The unfiltered jar size the census reads. */
  before?: number
  /** What the verified delete reports. */
  deleted?: number
  rejectClear?: boolean
  rejectCensus?: boolean
}

/** A login-window seam that records the calls the cookie clear makes. */
function createRecordingSeam(plan: SeamPlan): {
  seam: LoginWindowSeam
  calls: Array<{ op: string; label: string; domain: string }>
} {
  const calls: Array<{ op: string; label: string; domain: string }> = []
  const unscripted = (op: string) => () =>
    Promise.reject(new Error(`unscripted seam call: ${op}`))
  const seam = {
    open: unscripted('open'),
    cookies: unscripted('cookies'),
    takeEvents: unscripted('takeEvents'),
    close: unscripted('close'),
    cookiesForDomain: (label: string, domain: string) => {
      calls.push({ op: 'cookiesForDomain', label, domain })
      if (plan.rejectCensus) return Promise.reject(new Error('census failed'))
      const read: LoginWindowCookieRead = {
        total: plan.before ?? 0,
        matched: []
      }
      return Promise.resolve(read)
    },
    clearCookies: (label: string, domain: string) => {
      calls.push({ op: 'clearCookies', label, domain })
      if (plan.rejectClear) return Promise.reject(new Error('clear failed'))
      return Promise.resolve(plan.deleted ?? 0)
    }
  } as unknown as LoginWindowSeam
  return { seam, calls }
}

// ---------------------------------------------------------------------------------------------
// The cases
// ---------------------------------------------------------------------------------------------

interface AuthCase {
  /** The case id without its platform suffix. */
  name: string
  /** The entry driven, as `Class.method`. */
  entry: string
  input: Record<string, unknown>
  /** The labelled synthetic replies, in call order. */
  script: readonly NileRunnerStep[]
  settings?: Partial<AppSettings>
  /** The cookie seam installed for the case; none installs nothing. */
  seam?: SeamPlan
  /** Seeds the profile and the stores before the entry runs. */
  prepare?(profile: NileOracleProfile, rig: NileCaseRig): void
  drive(rig: NileCaseRig): Promise<unknown>
}

const userFile = (profile: NileOracleProfile) =>
  deriveNilePaths(profile.paths).nileUserData

const writeUserFile = (profile: NileOracleProfile, text: string) =>
  writeFileSync(userFile(profile), text)

/** A latched expiry flag, so a case shows whether the entry clears it or leaves it. */
const latchExpired = (rig: NileCaseRig) =>
  rig.deps.stores.nile.configStore.set('expired', true)

const signedIn = (rig: NileCaseRig) => {
  rig.deps.stores.nile.configStore.set('userData', USER)
  latchExpired(rig)
}

const EMPTY = { stdout: '', stderr: '' }

const CASES: AuthCase[] = [
  {
    name: 'login-data',
    entry: 'NileUser.getLoginData',
    input: {},
    script: [loginDataStep('synthetic: the PKCE login data nile prints')],
    drive: (rig) => NileUser.getLoginData(rig.deps)
  },
  {
    name: 'login-data-concurrent',
    entry: 'NileUser.getLoginData x2',
    input: { calls: 2 },
    script: [loginDataStep('synthetic: one spawn answers both callers')],
    drive: async (rig) => {
      const first = NileUser.getLoginData(rig.deps)
      const second = NileUser.getLoginData(rig.deps)
      return Promise.all([first, second])
    }
  },
  {
    name: 'login-data-retry-after-failure',
    entry: 'NileUser.getLoginData then getLoginData',
    input: { calls: 2 },
    script: [
      {
        label: 'synthetic: nile prints nothing, the parse fails',
        argv: ['auth', '--login', '--non-interactive'],
        reply: { ...EMPTY }
      },
      loginDataStep('synthetic: the retry mints fresh data')
    ],
    drive: async (rig) => [
      await settle(() => NileUser.getLoginData(rig.deps)),
      await settle(() => NileUser.getLoginData(rig.deps))
    ]
  },
  {
    name: 'login-ok',
    entry: 'NileUser.login',
    input: { ...REGISTER, expiredLatched: true },
    script: [
      {
        label: 'synthetic: register succeeds, its output is on stderr',
        argv: REGISTER_ARGV,
        reply: { stdout: '', stderr: SUCCESS_LINE }
      }
    ],
    prepare: (profile, rig) => {
      writeUserFile(profile, JSON.stringify(USER))
      latchExpired(rig)
    },
    drive: (rig) => NileUser.login(rig.deps, REGISTER)
  },
  {
    name: 'login-refused',
    entry: 'NileUser.login',
    input: { ...REGISTER, expiredLatched: true },
    script: [
      {
        label:
          'synthetic: register exits 0 with an ERROR line and no success line',
        argv: REGISTER_ARGV,
        reply: {
          stdout: '',
          stderr: 'ERROR [AUTH_MANAGER]: synthetic: the code was refused'
        }
      }
    ],
    prepare: (_profile, rig) => latchExpired(rig),
    drive: (rig) => NileUser.login(rig.deps, REGISTER)
  },
  {
    name: 'login-no-user-file',
    entry: 'NileUser.login',
    input: { ...REGISTER, expiredLatched: true },
    script: [
      {
        label: 'synthetic: register succeeds but writes no current_user.json',
        argv: REGISTER_ARGV,
        reply: { stdout: '', stderr: SUCCESS_LINE }
      }
    ],
    prepare: (_profile, rig) => latchExpired(rig),
    drive: (rig) => NileUser.login(rig.deps, REGISTER)
  },
  {
    name: 'logout',
    entry: 'NileUser.logout',
    input: { cookieJar: 3 },
    script: [
      {
        label: 'synthetic: the sign-out succeeds',
        argv: ['auth', '--logout'],
        reply: { ...EMPTY }
      }
    ],
    seam: { before: 3, deleted: 3 },
    prepare: (_profile, rig) => signedIn(rig),
    drive: (rig) => NileUser.logout(rig.deps)
  },
  {
    name: 'logout-aborted',
    entry: 'NileUser.logout',
    input: { cookieJar: 3 },
    script: [
      {
        label: 'synthetic: the sign-out is cancelled by the app quit',
        argv: ['auth', '--logout'],
        reply: { ...EMPTY, abort: true }
      }
    ],
    seam: { before: 3, deleted: 3 },
    prepare: (_profile, rig) => signedIn(rig),
    drive: (rig) => NileUser.logout(rig.deps)
  },
  {
    name: 'logout-no-seam',
    entry: 'NileUser.logout',
    input: { seamInstalled: false },
    script: [
      {
        label: 'synthetic: the sign-out succeeds',
        argv: ['auth', '--logout'],
        reply: { ...EMPTY }
      }
    ],
    prepare: (_profile, rig) => signedIn(rig),
    drive: (rig) => NileUser.logout(rig.deps)
  },
  {
    name: 'logout-cookie-clear-rejects',
    entry: 'NileUser.logout',
    input: { cookieClear: 'rejects' },
    script: [
      {
        label: 'synthetic: the sign-out succeeds',
        argv: ['auth', '--logout'],
        reply: { ...EMPTY }
      }
    ],
    seam: { before: 3, rejectClear: true },
    prepare: (_profile, rig) => signedIn(rig),
    drive: (rig) => NileUser.logout(rig.deps)
  },
  {
    name: 'logout-zero-deleted',
    entry: 'NileUser.logout',
    input: { cookieJar: 5, verifiedDeleted: 0 },
    script: [
      {
        label: 'synthetic: the sign-out succeeds',
        argv: ['auth', '--logout'],
        reply: { ...EMPTY }
      }
    ],
    seam: { before: 5, deleted: 0 },
    prepare: (_profile, rig) => signedIn(rig),
    drive: (rig) => NileUser.logout(rig.deps)
  },
  {
    name: 'user-data',
    entry: 'NileUser.getUserData',
    input: { file: 'current_user.json' },
    script: [],
    prepare: (profile) => writeUserFile(profile, JSON.stringify(USER)),
    drive: (rig) => NileUser.getUserData(rig.deps)
  },
  {
    name: 'user-data-nested-legacy',
    entry: 'NileUser.getUserData',
    input: { file: 'current_user.json', shape: 'pre-1.2.0 nested' },
    script: [],
    prepare: (profile) =>
      writeUserFile(
        profile,
        JSON.stringify({ extensions: { customer_info: USER } })
      ),
    drive: (rig) => NileUser.getUserData(rig.deps)
  },
  {
    name: 'user-data-empty-object',
    entry: 'NileUser.getUserData',
    input: { file: 'current_user.json', shape: '{}' },
    script: [],
    prepare: (profile, rig) => {
      writeUserFile(profile, '{}')
      rig.deps.stores.nile.configStore.set('userData', USER)
    },
    drive: (rig) => NileUser.getUserData(rig.deps)
  },
  {
    name: 'user-data-missing',
    entry: 'NileUser.getUserData',
    input: { file: null },
    script: [],
    prepare: (_profile, rig) =>
      rig.deps.stores.nile.configStore.set('userData', USER),
    drive: (rig) => NileUser.getUserData(rig.deps)
  },
  {
    name: 'user-data-corrupt',
    entry: 'NileUser.getUserData',
    input: { file: 'current_user.json', shape: 'empty file' },
    script: [],
    prepare: (profile) => writeUserFile(profile, ''),
    drive: (rig) => NileUser.getUserData(rig.deps)
  },
  {
    name: 'user-data-old-file-name',
    entry: 'NileUser.getUserData',
    input: { file: 'user.json (pre-1.2.0 name only)' },
    script: [],
    prepare: (profile, rig) => {
      writeFileSync(
        join(deriveNilePaths(profile.paths).nileConfigPath, 'user.json'),
        JSON.stringify(USER)
      )
      rig.deps.stores.nile.configStore.set('userData', USER)
    },
    drive: (rig) => NileUser.getUserData(rig.deps)
  }
]

const caseIds = CASES.flatMap((c) => PLATFORMS.map((p) => `${c.name}--${p}`))

describe('golden/auth', () => {
  it.each(
    CASES.flatMap((c) =>
      PLATFORMS.map(
        (platform) => [`${c.name}--${platform}`, c, platform] as const
      )
    )
  )('%s', async (caseId, c, platform) => {
    await withNileOracleProfile(
      async (profile) => {
        const recorder =
          c.seam === undefined ? undefined : createRecordingSeam(c.seam)
        const rig = createNileCaseRig(profile, c.script, {
          settings: c.settings,
          loginWindowSeam: recorder?.seam
        })
        mkdirSync(deriveNilePaths(profile.paths).nileConfigPath, {
          recursive: true
        })
        c.prepare?.(profile, rig)
        // Lines logged while seeding are not the entry's.
        await takeLog()
        const result = await settle(() => c.drive(rig))
        rig.runner.expectAllConsumed()
        // 92.3-14: `NileUser` notes no outcome any more; the shell's sign-in owner does, from the `signedIn` and `signedOut` frames Rust's
        // Amazon sign-in sends (Decision B). The goldens stay as recorded (Rust's `golden_auth` replays `probeOutcomes.nile` as that
        // frame), so the oracle applies the note the owner applies.
        if ('returned' in result) {
          const returned = result.returned as { status?: string } | null
          if (c.entry === 'NileUser.login' && returned?.status === 'done') {
            rig.deps.signIn.outcomes.noteSignInSucceeded('nile')
          } else if (c.entry === 'NileUser.logout') {
            rig.deps.signIn.outcomes.noteSignedOut('nile')
          }
        }
        const configStore = rig.deps.stores.nile.configStore
        const state = {
          userData: configStore.get_nodefault('userData') ?? null,
          expired: configStore.get_nodefault('expired') ?? null,
          probeOutcomes: rig.deps.signIn.outcomes.get(),
          seamCalls: recorder?.calls ?? []
        }
        writeOrCompareGolden(
          FAMILY,
          caseId,
          nileGolden(
            profile,
            rig,
            { family: FAMILY, caseId, entry: c.entry, input: c.input },
            result,
            { emits: true, state, log: await takeLog() }
          )
        )
      },
      { platform }
    )
  })

  it('records the manifest and holds one golden per case', () => {
    syncManifest(FAMILY, caseIds, CASE_FLOOR)
    assertManifest(FAMILY, caseIds, CASE_FLOOR)
  })

  it('an empty case list fails the floor guard', () => {
    expectEmptyCasesToFail(FAMILY, CASE_FLOOR)
  })
})
