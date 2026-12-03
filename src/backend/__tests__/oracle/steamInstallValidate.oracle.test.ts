/**
 * The Steam Verify oracle (Phase 90.1, D-14): the golden/validate family, recorded from the TypeScript
 * before the Rust `validate.rs` port (90.1-13).
 *
 * Drives the real `validateRegisteredSteamGame` (`validateNative.ts`) on a real `SteamGame` for a
 * Steam-registered install over a fake HOME, through its real collaborators: the running-game read
 * (`steampoll_read_running_app_id`), the `--steam-validateapp <id> --wait` helper run (a scripted
 * spawn whose `timeoutMs` is `VALIDATE_WAIT_TIMEOUT_MS`) under the game's abort signal, and the
 * `steam://validate/<id>` fallback (`opens`) when the helper cannot reach Steam. `input = { appId,
 * platform }`; the result is the `ExecResult`, or the thrown error as `{ threw, message }`, plus
 * whether the abort registry still holds the game's controller afterwards.
 *
 * `process.platform` is pinned per case (darwin, or linux for the unsupported-platform fallback), so
 * every CI host records the same answer. Every case is tagged `none`.
 * `GAMELIB_WRITE_STEAMINSTALL_GOLDEN=1` records, the default compares.
 */
import { existsSync } from 'fs'
import SteamGame from 'backend/storeManagers/steam/games'
import type { ManagerDeps } from 'backend/services/types'
import { validateRegisteredSteamGame } from 'backend/storeManagers/steam/validateNative'
import { VALIDATE_WAIT_TIMEOUT_MS } from 'backend/storeManagers/steam/steamInstallApp'
import type { AbortRegistry } from 'backend/utils/aborthandler/aborthandler'
import { createTestAbortRegistry } from 'backend/testUtils/testAbortRegistry'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  retiredCases,
  steamInstallGoldenMode,
  syncManifest,
  withSteamInstallOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type GoldenSeed,
  type GoldenStep,
  type SteamInstallOracleProfile
} from 'backend/testUtils/steamInstallOracle/harness'
import { HELPER, nativeAcf, updateWorld } from './steamInstallUpdateWorld'
import { thrown } from './steamInstallCm'

const FAMILY = 'validate'
const MODE = steamInstallGoldenMode()

/** The floor the test itself carries (82 D-05); the recorded count is the floor. */
export const VALIDATE_FLOOR = 14

/** `getSteamLibraries` reads this unconditionally; a host that has it would record its own Steam. */
const HOST_SYSTEM_STEAM = '/usr/share/steam'

const APP = '333300'

type Platform = 'darwin' | 'linux'

interface ValidateOpts {
  appId?: string
  platform?: Platform
  /** Seed the bridge helper binary (default true). */
  helper?: boolean
  /** The helper reply (a value, or a function of the abort registry, run when the helper "runs"). */
  spawn?: Record<string, unknown> | ((aborts: AbortRegistry) => unknown)
  /** The `steampoll_read_running_app_id` reply (a value, or a function that may throw). */
  runningAppId?: unknown
  /** A controller the game already holds when Verify starts (a live install or update's). */
  existingController?: boolean
}

/** A helper run's reply: one JSON result line. */
const helperReply = (fields: Record<string, unknown>, code = 0) => ({
  stdout: `${JSON.stringify(fields)}\n`,
  stderr: '',
  code
})

/** Runs `fn` with `process.platform` reading `platform`, whatever the host. */
async function asPlatform<T>(
  platform: Platform,
  fn: () => Promise<T>
): Promise<T> {
  const original = Object.getOwnPropertyDescriptor(process, 'platform')
  Object.defineProperty(process, 'platform', { value: platform })
  try {
    return await fn()
  } finally {
    if (original) Object.defineProperty(process, 'platform', original)
  }
}

interface ValidateRun {
  seed: Partial<GoldenSeed>
  steps: GoldenStep[]
}

async function runValidate(
  p: SteamInstallOracleProfile,
  opts: ValidateOpts
): Promise<ValidateRun> {
  const appId = opts.appId ?? APP
  const platform = opts.platform ?? 'darwin'
  const w = updateWorld(p, {
    library: [appId],
    files: {
      ...nativeAcf({ appId, buildid: '100' }),
      ...(opts.helper === false ? {} : { [HELPER]: '#!/bin/sh\n' })
    }
  })
  const aborts = createTestAbortRegistry()
  w.deps.aborts = aborts
  p.scriptRust('steampoll_read_running_app_id', opts.runningAppId ?? 0)
  if (opts.spawn !== undefined) {
    const spawn = opts.spawn
    p.scriptSpawn(() => (typeof spawn === 'function' ? spawn(aborts) : spawn))
  }
  const existing = opts.existingController ? aborts.create(appId) : null

  const game = new SteamGame(appId, w.deps as unknown as ManagerDeps)
  let result: unknown
  try {
    result = await asPlatform(platform, () => validateRegisteredSteamGame(game))
  } catch (error) {
    result = thrown(error)
  }
  const step = recordStep(
    p,
    'validateRegistered',
    {
      appId,
      platform,
      existingController: existing !== null
    },
    { result, abortHeld: aborts.has(appId) }
  )
  return { seed: w.seed, steps: [step] }
}

interface OracleCase {
  id: string
  tag: GateTag
  /** The harness platform (the host flags); `process.platform` follows the case's `platform`. */
  host?: Platform
  run(p: SteamInstallOracleProfile): Promise<ValidateRun>
}

const validateCase = (id: string, opts: ValidateOpts): OracleCase => ({
  id,
  tag: 'none',
  ...(opts.platform ? { host: opts.platform } : {}),
  run: (p) => runValidate(p, opts)
})

const CASES: readonly OracleCase[] = [
  // Steam tracked the validation to the end and the files are whole.
  validateCase('validate--ok-finished', {
    spawn: helperReply({
      result: 'ok',
      tracked: true,
      finished: true,
      installState: 4
    })
  }),
  validateCase('validate--ok-finished-no-install-state', {
    spawn: helperReply({ result: 'ok', tracked: true, finished: true })
  }),
  // Finished, but Steam still reports files missing (0x20) or corrupt (0x80).
  validateCase('validate--finished-files-missing', {
    spawn: helperReply({
      result: 'ok',
      tracked: true,
      finished: true,
      installState: 4 | 0x20
    })
  }),
  validateCase('validate--finished-files-corrupt', {
    spawn: helperReply({
      result: 'ok',
      tracked: true,
      finished: true,
      installState: 4 | 0x80
    })
  }),
  // Steam took it but the helper could not follow it: handed off, no "finished" claim.
  validateCase('validate--ok-untracked-handed-off', {
    spawn: helperReply({
      result: 'ok',
      tracked: false,
      finished: false,
      reason: 'app-state-unavailable'
    })
  }),
  validateCase('validate--refused', {
    spawn: helperReply({ result: 'refused' })
  }),
  // The helper cannot reach Steam: the steam://validate fallback.
  validateCase('validate--unavailable-steam-validate-fallback', {
    spawn: helperReply({ result: 'unavailable', reason: 'steam-not-running' })
  }),
  validateCase('validate--helper-missing-steam-validate-fallback', {
    helper: false
  }),
  validateCase('validate--helper-no-result-line-fallback', {
    spawn: { stdout: '', stderr: 'segfault', code: null }
  }),
  validateCase('validate--unsupported-platform-fallback', {
    platform: 'linux'
  }),
  // The game is running: refused before any helper run.
  validateCase('validate--refused-running', { runningAppId: 333300 }),
  validateCase('validate--other-game-running-proceeds', {
    runningAppId: 440,
    spawn: helperReply({
      result: 'ok',
      tracked: true,
      finished: true,
      installState: 4
    })
  }),
  // Stop pressed while Steam validates: the game's existing controller is reused and aborted, the
  // helper's wait ends, and the result is an abort (no steam:// fallback).
  validateCase('validate--aborted-while-waiting', {
    existingController: true,
    spawn: (aborts: AbortRegistry) => {
      void aborts.call(APP)
      return { stdout: '', stderr: '', code: null }
    }
  }),
  validateCase('validate--invalid-app-id', { appId: '33x' })
]

const CASE_IDS = CASES.map((c) => c.id)

describe(`steam install oracle: ${FAMILY}`, () => {
  const retired = retiredCases(FAMILY, [], MODE)

  beforeAll(() => {
    if (existsSync(HOST_SYSTEM_STEAM)) {
      throw new Error(
        `${HOST_SYSTEM_STEAM} exists on this host: getSteamLibraries would read the host's Steam, so this family cannot be recorded or compared here`
      )
    }
  })

  it.each(CASES.filter((c) => !retired.has(c.id)).map((c) => [c.id, c]))(
    '%s',
    async (_id, c) => {
      await withSteamInstallOracleProfile(
        async (p) => {
          const { seed, steps } = await c.run(p)
          const golden = goldenCase(p, {
            family: FAMILY,
            case: c.id,
            tag: c.tag,
            seed,
            steps
          })
          // Every helper run waits with the validate bound.
          for (const s of golden.steps[0]!.spawns) {
            expect(s.argv.slice(1)).toEqual(
              expect.arrayContaining(['--steam-validateapp', '--wait'])
            )
            expect(s.timeoutMs).toBe(VALIDATE_WAIT_TIMEOUT_MS)
          }
          writeOrCompareGolden(FAMILY, c.id, golden, MODE)
        },
        c.host ? { platform: c.host } : {}
      )
    }
  )

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, VALIDATE_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, VALIDATE_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, VALIDATE_FLOOR)
  })
})
