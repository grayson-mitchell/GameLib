/**
 * The recorder for the focus-reconcile goldens (98.2-17).
 *
 * It drives the REAL `refreshInstallState` over a fake `requestRustInvoke` that answers each op from the case's script, and records
 * the ops called, their arguments and the warnings and info lines written. The Rust port (`gamelib_app::install_reconcile`) is held
 * to those bytes by `tests/golden_install_reconcile.rs`. No expected value is typed by hand:
 * `GAMELIB_WRITE_INSTALL_RECONCILE_GOLDEN=1` writes the goldens, and the default mode compares against them.
 *
 * The TypeScript starts the arch checks of several apps without awaiting them, so how the apps' calls interleave is the scheduler's,
 * not behaviour. The calls are therefore recorded as the pass-wide ones in order, then each app's own in order.
 *
 * The reconcile's arguments are recorded as its mode alone: the roots, the in-flight list and the bridge allowlist are host facts the
 * Rust shell derives itself (`steam_refresh_facts`, pinned by the `refresh_roots` goldens).
 */
import { join } from 'path'
import * as logger from 'backend/logger'
import { refreshInstallState } from 'backend/storeManagers/steam/library/installReconcile'
import {
  nextSteamLibraryTestRev,
  steamLibraryTestHandle
} from 'backend/testUtils/steamLibrarySeed'
import { steamGameInfoFixture } from 'backend/testUtils/gameInfoFixtures'
import { createTestGlobalConfig } from 'backend/testUtils/testConfig'
import { createTestManagerDeps } from 'backend/testUtils/testServices'
import {
  assertManifest,
  syncManifest,
  writeOrCompareGolden,
  type GoldenMode
} from 'backend/testUtils/goldenIo'

/** The family folder under the crate's `tests/fixtures/golden`. */
const FAMILY = 'install_reconcile'

const FIXTURES_ROOT = join(
  __dirname,
  '..',
  '..',
  '..',
  '..',
  'src-tauri',
  'crates',
  'gamelib-app',
  'tests',
  'fixtures'
)

/** `GAMELIB_WRITE_INSTALL_RECONCILE_GOLDEN=1` writes the goldens, anything else compares. */
function goldenOptions(): { root: string; mode: GoldenMode } {
  return {
    root: FIXTURES_ROOT,
    mode:
      process.env.GAMELIB_WRITE_INSTALL_RECONCILE_GOLDEN === '1'
        ? 'write'
        : 'compare'
  }
}

/** One scripted answer: a reply, or the fixed error the call rejects with. */
export type Answer<T> = { reply: T } | { error: string }

/** One app the reconcile flipped to native. */
export interface FlippedApp {
  appId: string
  /** The install path in the library, `null` when the entry has none. */
  installPath: string | null
  /** Whether an install poll is running for it. */
  polling?: boolean
  check?: Answer<{ needed: boolean }>
  verdict?: Answer<'32' | '64' | null>
  apply?: Answer<null>
}

export interface ReconcileCase {
  /** The golden's file name: a plain name. */
  id: string
  description: string
  platform: 'darwin' | 'linux'
  reconcile?: { error: string }
  status?: { error: string }
  flipped: FlippedApp[]
}

type Call = [string, unknown?]

interface Line {
  level: 'info' | 'warning'
  message: string
  error?: string
}

export interface ReconcileGolden extends ReconcileCase {
  kind: 'focus'
  calls: Call[]
  appCalls: Record<string, Call[]>
  logs: Line[]
}

function answer<T>(scripted: Answer<T> | undefined, op: string): Promise<T> {
  if (!scripted) return Promise.reject(new Error(`unscripted ${op}`))
  return 'error' in scripted
    ? Promise.reject(new Error(scripted.error))
    : Promise.resolve(scripted.reply)
}

/** A logged message as the golden holds it: the text, and the error's message when one rode along. */
function lineOf(level: Line['level'], message: unknown): Line {
  if (!Array.isArray(message)) return { level, message: String(message) }
  const [text, error] = message as [string, unknown]
  return {
    level,
    message: text,
    error: error instanceof Error ? error.message : String(error)
  }
}

/** Runs one case through the real TypeScript and answers what it did. */
export async function record(one: ReconcileCase): Promise<ReconcileGolden> {
  const calls: Call[] = []
  const appCalls: Record<string, Call[]> = {}
  const logs: Line[] = []
  const appOf = (appId: string): FlippedApp => {
    const found = one.flipped.find((app) => app.appId === appId)
    if (!found) throw new Error(`no scripted app ${appId}`)
    return found
  }
  const appCall = (appId: string, call: Call): FlippedApp => {
    ;(appCalls[appId] ??= []).push(call)
    return appOf(appId)
  }

  const requestRustInvoke = (
    channel: string,
    argv: readonly unknown[]
  ): Promise<unknown> => {
    const args = (argv[0] ?? {}) as Record<string, unknown>
    switch (channel) {
      case 'steamlib_reconcile': {
        calls.push([channel, { mode: args['mode'] }])
        if (one.reconcile) return Promise.reject(new Error(one.reconcile.error))
        return Promise.resolve({
          rev: nextSteamLibraryTestRev(),
          upserts: [],
          surfaced: [],
          flippedNative: one.flipped.map((app) => app.appId),
          complete: true,
          skipped: false
        })
      }
      case 'steampoll_status': {
        calls.push([channel])
        if (one.status) return Promise.reject(new Error(one.status.error))
        return Promise.resolve({
          installs: one.flipped
            .filter((app) => app.polling)
            .map((app) => ({
              appId: app.appId,
              delegatedToSteamClient: false,
              awaitingUpdate: false
            })),
          uninstalls: []
        })
      }
      case 'steamlib_mac_arch': {
        const app = appCall(String(args['appId']), [channel, args])
        if (args['op'] === 'check') return answer(app.check, 'check')
        return answer(app.apply, 'apply').then(() => ({
          rev: nextSteamLibraryTestRev(),
          entry: null
        }))
      }
      case 'steampoll_mac_arch_verdict': {
        const app = one.flipped.find(
          (flipped) => flipped.installPath === args['installPath']
        )
        if (!app) throw new Error('a probe of an unscripted path')
        appCall(app.appId, [channel, args])
        return answer(app.verdict, 'verdict')
      }
      default:
        return Promise.reject(new Error(`unscripted channel ${channel}`))
    }
  }

  const deps = createTestManagerDeps({
    config: createTestGlobalConfig({ defaultSteamPath: '/steam' }),
    requestRustInvoke: requestRustInvoke as never,
    // Unprovisioned: the reconcile's roots are then the native one on every host.
    steamBottle: { isSteamBottleProvisioned: () => false } as never
  })
  const library = steamLibraryTestHandle(deps.steamSession.libraryState)
  library.clear()
  for (const app of one.flipped) {
    library.set(
      app.appId,
      steamGameInfoFixture({
        app_name: app.appId,
        is_installed: true,
        install: app.installPath ? { install_path: app.installPath } : {}
      })
    )
  }

  const warning = jest
    .spyOn(logger, 'logWarning')
    .mockImplementation((message) => {
      logs.push(lineOf('warning', message))
    })
  const info = jest.spyOn(logger, 'logInfo').mockImplementation((message) => {
    logs.push(lineOf('info', message))
  })
  try {
    await refreshInstallState(deps, one.platform === 'darwin')
    // The arch checks are not awaited by the pass: let every one of them settle.
    for (let turn = 0; turn < 5; turn++) {
      await new Promise<void>((resolve) => setImmediate(resolve))
    }
  } finally {
    warning.mockRestore()
    info.mockRestore()
  }

  return { kind: 'focus', ...one, calls, appCalls, logs }
}

/** Records (or compares) one case's golden. */
export async function recordOrCompare(one: ReconcileCase): Promise<void> {
  writeOrCompareGolden(FAMILY, one.id, await record(one), goldenOptions())
}

/** Writes the manifest (write mode) and holds the family to its floor. */
export function holdToFloor(ids: readonly string[], floor: number): void {
  syncManifest(FAMILY, ids, floor, goldenOptions())
  assertManifest(FAMILY, ids, floor, goldenOptions())
}
