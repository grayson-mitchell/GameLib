/**
 * The Steam native-update oracle (Phase 90.1, D-14): the golden/update_native family.
 *
 * Drives the real `updateRegisteredSteamGame` (`updateNative.ts`) on a real `SteamGame` for a
 * Steam-registered install over a fake HOME, and records what it hands to Steam: the running-game
 * check (`steampoll_read_running_app_id`), the ACF read, the owner's known state (seeded into the
 * mirror), the InstallApp helper run (scripted spawns) or the `steam://nav/games/details/<id>`
 * hand-off (`opens`), the update-aware poll start (`steampoll_install_start`, with its
 * `awaitingUpdate` and `installAppRetry` options) and the owner invalidate on an already-current
 * game. `input = { appId, experimentalInstallApp }`.
 *
 * Every case is tagged `update-badge` (D-12 item 2). `GAMELIB_WRITE_STEAMINSTALL_GOLDEN=1` records,
 * the default compares.
 */
import { existsSync } from 'fs'
import SteamGame from 'backend/storeManagers/steam/games'
import type { ManagerDeps } from 'backend/services/types'
import { updateRegisteredSteamGame } from 'backend/storeManagers/steam/updateNative'
import type { SteamUpdateState } from 'backend/storeManagers/steam/mirror/updateTypes'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  PINNED_NOW_MS,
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
import {
  HELPER,
  nativeAcf,
  updateWorld,
  type AcfSpec,
  type OwnerPrior
} from './steamInstallUpdateWorld'

const FAMILY = 'update_native'
const MODE = steamInstallGoldenMode()

/** The floor the test itself carries (82 D-05); the recorded count is the floor. */
export const UPDATE_NATIVE_FLOOR = 15

/** `getSteamLibraries` reads this unconditionally; a host that has it would record its own Steam. */
const HOST_SYSTEM_STEAM = '/usr/share/steam'

const REG = '730'

type CaseResult = { seed?: Partial<GoldenSeed>; steps: GoldenStep[] }

interface OracleCase {
  id: string
  tag: GateTag
  run(p: SteamInstallOracleProfile): Promise<CaseResult>
}

/** A helper run's reply: one JSON result line. */
const helperReply = (fields: Record<string, unknown>, code = 0) => ({
  stdout: `${JSON.stringify(fields)}\n`,
  stderr: '',
  code
})

/** A known owner state for the app (the PICS target the last detection pass found). */
const known = (
  installed: string,
  target: string,
  extra: Partial<SteamUpdateState> = {}
): Record<string, OwnerPrior> => ({
  [REG]: {
    state: {
      appId: REG,
      kind: 'registered',
      state: 'stale',
      installedBuild: installed,
      targetBuild: target,
      branch: 'public',
      checkedAt: PINNED_NOW_MS - 60_000,
      ...extra
    },
    picsAt: PINNED_NOW_MS - 60_000
  }
})

function nativeCase(
  id: string,
  opts: {
    appId?: string
    /** The ACF, or `null` for none. */
    acf?: Partial<AcfSpec> | null
    experimentalInstallApp?: boolean
    /** Seed the bridge helper binary (InstallApp needs it). */
    helper?: boolean
    spawns?: unknown[]
    priors?: Record<string, OwnerPrior>
    runningAppId?: number
    /** The `steampoll_install_start` reply (a value, or a function that may throw). */
    pollStart?: unknown
  }
): OracleCase {
  return {
    id,
    tag: 'update-badge',
    run: async (p) => {
      const appId = opts.appId ?? REG
      const experimentalInstallApp = opts.experimentalInstallApp ?? false
      const files: Record<string, string> = {
        ...(opts.acf === null
          ? {}
          : nativeAcf({ appId: REG, buildid: '100', ...(opts.acf ?? {}) })),
        ...(opts.helper ? { [HELPER]: '#!/bin/sh\n' } : {})
      }
      const w = updateWorld(p, {
        library: [REG],
        files,
        settings: { steamExperimentalInstallApp: experimentalInstallApp },
        ...(opts.priors ? { priors: opts.priors } : {})
      })
      p.scriptRust('steampoll_read_running_app_id', opts.runningAppId ?? 0)
      p.scriptRust(
        'steampoll_install_start',
        opts.pollStart === undefined ? true : opts.pollStart
      )
      for (const reply of opts.spawns ?? []) p.scriptSpawn(reply)

      const game = new SteamGame(appId, w.deps as unknown as ManagerDeps)
      const result = await updateRegisteredSteamGame(game)
      const step = recordStep(
        p,
        'updateRegisteredSteamGame',
        { appId, experimentalInstallApp },
        {
          result,
          mirror:
            (
              w.deps.steamSession as {
                libraryState: {
                  library: { updateState(id: string): unknown }
                }
              }
            ).libraryState.library.updateState(REG) ?? null
        }
      )
      return { seed: w.seed, steps: [step] }
    }
  }
}

const CASES: readonly OracleCase[] = [
  nativeCase('update_native--running-refusal', {
    runningAppId: 730,
    priors: known('100', '200')
  }),
  nativeCase('update_native--other-game-running-hands-off', {
    runningAppId: 570,
    acf: { stateFlags: 6, targetBuildId: '300' }
  }),
  nativeCase('update_native--already-current-invalidates', {
    // ACF fully installed, nothing pending, no newer PICS build: nothing to hand to Steam.
    acf: { buildid: '200' },
    priors: known('200', '200', { state: 'current' })
  }),
  nativeCase('update_native--pics-newer-steam-details-handoff', {
    // ACF says current, PICS says 200: the details link starts Steam, the poll waits for 200.
    priors: known('100', '200')
  }),
  nativeCase('update_native--acf-pending-target', {
    acf: {
      stateFlags: 6,
      targetBuildId: '300',
      bytesToDownload: 5000,
      bytesDownloaded: 1000
    }
  }),
  nativeCase('update_native--acf-pending-target-equal-build-uses-pics', {
    // WR-02: pending through StateFlags alone, TargetBuildID == buildid is no target.
    acf: { stateFlags: 6, targetBuildId: '100' },
    priors: known('100', '250')
  }),
  nativeCase('update_native--acf-pending-target-zero-no-target', {
    acf: { stateFlags: 6, targetBuildId: '0' }
  }),
  nativeCase('update_native--no-acf-hands-off', {
    acf: null
  }),
  nativeCase('update_native--installapp-ok', {
    experimentalInstallApp: true,
    helper: true,
    priors: known('100', '200'),
    spawns: [helperReply({ result: 'ok', folderIndex: 0 })]
  }),
  nativeCase('update_native--installapp-error', {
    experimentalInstallApp: true,
    helper: true,
    priors: known('100', '200'),
    spawns: [helperReply({ result: 'error', eAppUpdateError: 7 })]
  }),
  nativeCase('update_native--installapp-unavailable-retry', {
    // Steam is closed: the details link starts it, and the poll retries InstallApp once it is up.
    experimentalInstallApp: true,
    helper: true,
    priors: known('100', '200'),
    spawns: [
      helperReply({ result: 'unavailable', reason: 'steam-not-running' })
    ]
  }),
  nativeCase('update_native--installapp-helper-missing-retry', {
    experimentalInstallApp: true,
    helper: false,
    priors: known('100', '200')
  }),
  nativeCase('update_native--handoff-poll-not-owned', {
    priors: known('100', '200'),
    pollStart: false
  }),
  nativeCase('update_native--handoff-poll-start-rejected', {
    // The hand-off has happened: a rejected poll start is not an error, only not owned.
    priors: known('100', '200'),
    pollStart: () => {
      throw new Error('poll registry unavailable')
    }
  }),
  nativeCase('update_native--invalid-app-id', {
    appId: '73x'
  })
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
      await withSteamInstallOracleProfile(async (p) => {
        const { seed, steps } = await c.run(p)
        writeOrCompareGolden(
          FAMILY,
          c.id,
          goldenCase(p, {
            family: FAMILY,
            case: c.id,
            tag: c.tag,
            seed,
            steps
          }),
          MODE
        )
      })
    }
  )

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, UPDATE_NATIVE_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, UPDATE_NATIVE_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, UPDATE_NATIVE_FLOOR)
  })
})
