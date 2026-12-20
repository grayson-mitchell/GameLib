/**
 * The recorder of the Phase 98.3 `mac32_offer` goldens (98.3-11): see `../harness.ts`. No `jest.mock`; every
 * collaborator is injected or spied. `GAMELIB_WRITE_MAC32_OFFER_GOLDEN=1` writes the goldens, a plain run compares.
 */
import i18next from 'i18next'
import * as logger from 'backend/logger'
import { offerWindowsReinstall } from 'backend/macArch/recovery'
import type { MacArchRecoveryDeps } from 'backend/macArch/recovery'
import { registerSteamMacArchVerdictListener } from 'backend/storeManagers/steam/mirror/oneWayFrames'
import { SteamRouterGame } from 'backend/storeManagers/steam/router/steamRouter'
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  writeOrCompareGolden
} from 'backend/testUtils/goldenIo'
import { steamLibraryTestHandle } from 'backend/testUtils/steamLibrarySeed'
import { createTestManagerDeps } from 'backend/testUtils/testServices'
import type { ManagerDeps } from 'backend/services/types'
import {
  answerCall,
  FAMILY,
  goldenOptions,
  plain,
  type Answer,
  type CaseSpec,
  type Golden
} from '../harness'

const FLOOR = 28

const WINDOWS_INFO: Answer = { reply: { game: { buildId: '1' } } }
const YES: Answer = { reply: 0 }
const NO: Answer = { reply: 1 }
const OK: Answer = { reply: null }

function game(
  runner: 'gog' | 'legendary',
  appName: string,
  install: Record<string, unknown>,
  extra: Record<string, unknown> = {}
): Answer {
  return {
    reply: {
      runner,
      app_name: appName,
      title: 'Old Game',
      is_installed: true,
      install,
      ...extra
    }
  }
}

const storeCases: CaseSpec[] = (['gog', 'legendary'] as const).flatMap(
  (runner) => {
    const appName = runner === 'gog' ? '1207658930' : 'Quail'
    const installed = game(runner, appName, {
      install_path: '/Users/x/Games/GameLib/Old Game',
      language: 'en-US',
      installedDLCs: ['dlc-1', 'dlc-2']
    })
    const removed = game(runner, appName, {}, { is_installed: false })
    const base: Omit<CaseSpec, 'name'> = {
      runner,
      appName,
      title: 'Old Game',
      installInfo: WINDOWS_INFO,
      dialog: YES,
      before: installed,
      uninstall: OK,
      after: removed,
      enqueue: OK
    }
    return [
      {
        ...base,
        name: `${runner}--no-windows-info`,
        installInfo: { reply: null }
      },
      {
        ...base,
        name: `${runner}--info-throws`,
        installInfo: { reject: 'offline' }
      },
      { ...base, name: `${runner}--declined`, dialog: NO },
      {
        ...base,
        name: `${runner}--dialog-throws`,
        dialog: { reject: 'no window' }
      },
      {
        ...base,
        name: `${runner}--no-install-path`,
        before: game(runner, appName, { language: 'en-US' })
      },
      { ...base, name: `${runner}--still-installed`, after: installed },
      {
        ...base,
        name: `${runner}--uninstall-throws`,
        uninstall: { reject: 'uninstall:not-ready' }
      },
      { ...base, name: `${runner}--enqueued` },
      {
        // The entry after the uninstall has no title, so the one from before it is queued.
        ...base,
        name: `${runner}--enqueued-with-the-earlier-info`,
        after: game(runner, appName, {}, { is_installed: false, title: '' })
      },
      {
        // No title: the dialog carries no detail. No language and no DLCs: the element carries neither.
        ...base,
        name: `${runner}--enqueued-untitled`,
        title: undefined,
        before: game(runner, appName, {
          install_path: '/Volumes/Games/Old/'
        })
      },
      {
        ...base,
        name: `${runner}--enqueue-throws`,
        enqueue: { reject: 'downloads_enqueue:busy' }
      }
    ]
  }
)

const steamBase: Omit<CaseSpec, 'name'> = {
  runner: 'steam',
  appName: '220',
  title: 'Half-Life 2',
  dialog: YES,
  // The owner's `{ rev, entry }`, which the shim applies to its mirror.
  clear: { reply: { rev: 1, entry: null } },
  install: { reply: { status: 'done' } }
}

const CASES: CaseSpec[] = [
  ...storeCases,
  { ...steamBase, name: 'steam--declined', dialog: NO },
  { ...steamBase, name: 'steam--dialog-throws', dialog: { reject: 'gone' } },
  { ...steamBase, name: 'steam--confirmed' },
  { ...steamBase, name: 'steam--confirmed-untitled', title: undefined },
  { ...steamBase, name: 'steam--clear-fails', clear: { reject: 'refused' } },
  {
    ...steamBase,
    name: 'steam--install-fails',
    install: { reject: 'no bottle' }
  }
]

/** `String(e)`: what the store path's log line carries. */
const asString = (error: Error): string => String(error)
/** `err.name`: what the Steam path's log line carries. */
const asName = (error: Error): string => error.name

type Effects = Record<string, unknown>[]

/** The i18n keys and defaults of the dialog, in place of the rendered words. */
function spyWording(): void {
  jest.spyOn(i18next, 't').mockImplementation(((
    key: string,
    fallback: string
  ) => ({
    key,
    default: fallback
  })) as never)
}

function spyLogs(effects: Effects): void {
  const record =
    (level: string) =>
    (message: unknown, prefix?: unknown): void => {
      effects.push({ log: { level, prefix, message: String(message) } })
    }
  jest.spyOn(logger, 'logInfo').mockImplementation(record('info') as never)
  jest
    .spyOn(logger, 'logWarning')
    .mockImplementation(record('warning') as never)
  jest.spyOn(logger, 'logError').mockImplementation(record('error') as never)
}

/** `answerCall` as the promise the TypeScript awaits: a thrown answer rejects it. */
const answered = (...call: Parameters<typeof answerCall>): Promise<unknown> =>
  new Promise((resolve) => resolve(answerCall(...call)))

function dialogsOf(spec: CaseSpec, effects: Effects) {
  return {
    showMessageBox: async (options: unknown) => ({
      response: await answered(
        effects,
        { dialog: plain(options) },
        spec.dialog,
        asString
      )
    })
  }
}

async function recordStore(spec: CaseSpec, effects: Effects): Promise<void> {
  const manager = {
    getInstallInfo: async (appName: string, platform: string) =>
      (await answered(
        effects,
        { installInfo: { appName, platform } },
        spec.installInfo,
        asString
      )) ?? undefined,
    getGameInfo: (appName: string, refreshed?: boolean) =>
      answerCall(
        effects,
        { gameInfo: { appName, refreshed: refreshed === true } },
        refreshed ? spec.after : spec.before,
        asString
      )
  }
  const deps = {
    dialogs: dialogsOf(spec, effects),
    libraryManagers: { [spec.runner]: manager },
    requestRustInvoke: (channel: string, args: unknown[]) =>
      answered(
        effects,
        { uninstall: plain(args[0]), channel },
        spec.uninstall,
        asString
      ),
    getQueueClient: () => ({
      enqueue: (element: Record<string, unknown>) =>
        answered(
          effects,
          { enqueue: plain({ ...element, addToQueueTime: 0 }) },
          spec.enqueue,
          asString
        )
    })
  } as unknown as MacArchRecoveryDeps

  await offerWindowsReinstall(deps, spec.runner, spec.appName, spec.title)
}

async function recordSteam(spec: CaseSpec, effects: Effects): Promise<void> {
  let listener: ((event: unknown, ...args: unknown[]) => void) | undefined
  const deps: ManagerDeps = createTestManagerDeps({
    dialogs: dialogsOf(spec, effects) as never,
    requestRustInvoke: ((channel: string) =>
      answered(
        effects,
        { steamClear: spec.appName, channel },
        spec.clear,
        asName
      )) as never
  })
  if (spec.title !== undefined) {
    steamLibraryTestHandle(deps.steamSession.libraryState).set(spec.appName, {
      title: spec.title
    } as never)
  }
  jest.spyOn(SteamRouterGame.prototype, 'install').mockImplementation(function (
    this: SteamRouterGame
  ) {
    return answered(
      effects,
      { steamInstall: this.appId },
      spec.install,
      asName
    ) as never
  })
  registerSteamMacArchVerdictListener(
    {
      on: (_channel: string, registered: typeof listener) => {
        listener = registered
      }
    } as never,
    () => deps
  )
  listener?.({}, { appId: spec.appName, verdict: '32' })
  // The listener does not await the recovery: let its chain of settled promises run out.
  for (let turn = 0; turn < 10; turn++) {
    await new Promise((resolve) => setImmediate(resolve))
  }
}

async function record(spec: CaseSpec): Promise<Golden> {
  const effects: Effects = []
  spyWording()
  spyLogs(effects)
  try {
    if (spec.runner === 'steam') await recordSteam(spec, effects)
    else await recordStore(spec, effects)
  } finally {
    jest.restoreAllMocks()
  }
  return {
    case: spec.name,
    input: plain({
      runner: spec.runner,
      appName: spec.appName,
      title: spec.title ?? null
    }),
    effects
  }
}

describe('the mac32_offer goldens (98.3-11)', () => {
  const options = goldenOptions()

  test('every case name is distinct', () => {
    expect(new Set(CASES.map((spec) => spec.name)).size).toBe(CASES.length)
  })

  test.each(CASES.map((spec) => [spec.name, spec] as const))(
    '%s',
    async (name, spec) => {
      const golden = await record(spec)
      // Anti-vacuity: a run that recorded nothing is not a recording.
      expect(golden.effects.length).toBeGreaterThan(0)
      writeOrCompareGolden(FAMILY, name, golden, options)
    }
  )

  // After the cases, so a write run's manifest sweep sees every golden.
  test('the manifest holds the family and its floor', () => {
    const ids = CASES.map((spec) => spec.name)
    syncManifest(FAMILY, ids, FLOOR, options)
    assertManifest(FAMILY, ids, FLOOR, options)
    expectEmptyCasesToFail(FAMILY, FLOOR, options)
  })
})
