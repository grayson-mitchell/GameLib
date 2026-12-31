/**
 * Task 2 (34.13-15) — D-29: Console Mode gets D-24's local check, no options
 * path.
 *
 * `InstallOverlay/index.tsx` imports `./index.scss` at line 5 and there is
 * no jsdom in this jest project (`src/frontend/jest.config.js` docstring,
 * `testEnvironment: 'node'`), so the component cannot be rendered or
 * imported here — Group D below is a source-text gate by necessity, not by
 * preference, following `framelessWindowCopy.test.ts`'s idiom over
 * `stripSourceComments`-stripped text.
 *
 * VACUITY BOUNDARY: a green run here proves `consoleSteamTarget.ts`'s three
 * decision functions and the overlay's wiring SHAPE (which identifiers
 * appear, in what textual order). It proves NOTHING about whether the
 * failure card is legible on a TV, is announced correctly, or is reachable
 * with a real controller — that is 34.13-13's manual gate.
 *
 * D-29's failure shape is an in-place terminal message BY DECISION (see this
 * plan's `<d29_resolution>`) — a future reader finding no dialog/options
 * surface here is looking at the design, not an omission.
 */
import { readFileSync } from 'fs'
import { join } from 'path'
import { stripSourceComments } from 'common/testUtils/stripSourceComments'
import type { Runner } from 'common/types'
import type {
  SteamInstallLibraryTarget,
  SteamQuickInstallDegrade
} from 'frontend/state/InstallGameModal'
import { useSteamClientSetup } from 'frontend/state/SteamClientSetup'
import type { SteamBridgeRouteVerdict } from 'common/types/steam'
import {
  consoleSteamWindowsChosen,
  handOffSteamClientSetupToDesktop,
  isConsoleSteamDualBuild,
  resolveConsoleSteamPlatformOffer,
  probeSteamQuickInstallTarget,
  releaseUnclaimedSteamClientSetup,
  resolveConsoleActionIntent,
  steamBlockedMessageKey
} from '../consoleSteamTarget'
import { at, defined } from '../../../__tests__/fixtures/indexed'

// Quick 261029-s5l: InstallGameModal now imports the stores helper,
// which opens a Tauri-backed store at import. Mocked here as in
// signInInputs.test.ts.
jest.mock('frontend/helpers/stores', () => ({
  legendaryConfigStore: { get_nodefault: jest.fn() },
  gogConfigStore: { get_nodefault: jest.fn() },
  nileConfigStore: { get_nodefault: jest.fn() },
  steamConfigStore: { get_nodefault: jest.fn() }
}))

const OVERLAY_PATH = join(__dirname, '..', 'index.tsx')

const TARGET_MODULE_PATH = join(__dirname, '..', 'consoleSteamTarget.ts')

const CONSOLE_MODE_PATH = join(__dirname, '..', '..', 'index.tsx')

// Whitespace is collapsed (and padding inside parentheses removed) so the
// gates see one canonical spelling however prettier wraps a call.
function readStrippedOverlay(): string {
  return stripSourceComments(readFileSync(OVERLAY_PATH, 'utf8'))
    .replace(/\s+/g, ' ')
    .replace(/\( /g, '(')
    .replace(/ \)/g, ')')
}

function readStrippedTargetModule(): string {
  return stripSourceComments(readFileSync(TARGET_MODULE_PATH, 'utf8'))
}

// --- Throwing gate helpers (34.13 review C-08) ----------------------------
//
// Every source gate below is a plain THROWING function, so the SAME code
// path can be driven against the real source (expected not to throw) and
// against a known-bad specimen (expected to throw). The previous shape --
// an inline `expect(source).toContain(...)` in the gate spec, plus a
// separate "RED" spec asserting that a hand-written string literal contains
// a substring -- proved only that `String.prototype.includes` works. It
// never invoked the gate, so nothing demonstrated the gate could trip.
// This is the identical treatment commit 8d2a84839 applied to
// `steamDialogSource.test.ts`'s `assertSingleEligibilityDisabledTerm`.

function assertNoOptionsPath(source: string) {
  for (const forbidden of [
    'startSteamQuickInstall',
    'openSteamInstallOptions'
  ]) {
    if (source.includes(forbidden)) {
      throw new Error(
        `assertNoOptionsPath: D-29 forbids an options path in Console Mode, found "${forbidden}"`
      )
    }
  }
}

function assertNoFilesystemPathOnScreen(source: string) {
  if (source.includes('libraryPath')) {
    throw new Error(
      "assertNoFilesystemPathOnScreen: the D-29 degrade record's libraryPath reaches the Console Mode overlay -- the failure card must stay path-free"
    )
  }
}

/**
 * The identifiers `resolveConsoleActionIntent` destructures from its single
 * object parameter, sorted. 34.13 review C-24: an ALLOWLIST, so a drift named
 * anything at all is caught — the previous denylist (`/blocked|degrade/`) let
 * a fourth parameter through as long as it was spelled differently.
 */
function destructuredIntentParams(source: string): string[] {
  const signature = source.match(/resolveConsoleActionIntent\(\{([^}]*)\}/)?.[1]
  if (signature === undefined) {
    throw new Error(
      'destructuredIntentParams: resolveConsoleActionIntent signature not locatable'
    )
  }
  return signature
    .split(',')
    .map((p) => defined(p.split(':')[0], 'param name').trim())
    .filter(Boolean)
    .sort()
}

function assertNoAutoInstallOnMount(source: string) {
  if (source.includes('setTimeout(')) {
    throw new Error(
      'assertNoAutoInstallOnMount: the overlay arms a timer -- nothing may auto-dismiss'
    )
  }
  const installIdx = source.indexOf('installSteamGame(')
  const handlerIdx = source.indexOf('const installGame')
  if (installIdx === -1 || handlerIdx === -1 || installIdx < handlerIdx) {
    throw new Error(
      'assertNoAutoInstallOnMount: installSteamGame( is called before installGame -- the Steam install must fire only from the Install handler'
    )
  }
}

function assertSteamNeverWritesWineConfig(source: string) {
  const installIdx = source.indexOf('installSteamGame(')
  const writeIdx = source.indexOf('writeConfig(')
  if (installIdx === -1 || writeIdx === -1 || installIdx > writeIdx) {
    throw new Error(
      'assertSteamNeverWritesWineConfig: installSteamGame( must appear before writeConfig( so the Steam branch returns before any Wine write'
    )
  }
}

function assertCopyResolvedThroughTable(source: string) {
  if (!source.includes('steamBlockedMessage(')) {
    throw new Error(
      'assertCopyResolvedThroughTable: the render site does not call steamBlockedMessage('
    )
  }
  // 34.13 review C-24: the denylist below screened only the two `===`
  // equality forms, so a `switch (steamBlocked.reason) { case
  // 'library-missing': ... }` re-branch passed cleanly -- the SAME class of
  // defect the gate exists to stop, spelled differently. `switch (` on the
  // reason is now forbidden too, and the primary obligation is now positive
  // and counting rather than a list of banned spellings: `reason` may appear
  // exactly once at the render site, as the argument to steamBlockedMessage.
  for (const localBranch of [
    "reason === 'library-missing'",
    "reason === 'library-full'"
  ]) {
    if (source.includes(localBranch)) {
      throw new Error(
        `assertCopyResolvedThroughTable: the render site re-branches locally on "${localBranch}" -- a third reason would fall into the wrong copy`
      )
    }
  }
  if (/switch\s*\(\s*[\w.?]*reason\s*\)/.test(source)) {
    throw new Error(
      'assertCopyResolvedThroughTable: the render site re-branches on `reason` with a switch -- a third reason would fall into the wrong copy'
    )
  }
  const reasonMentions = source.match(/\breason\b/g)?.length ?? 0
  if (reasonMentions !== 1) {
    throw new Error(
      `assertCopyResolvedThroughTable: \`reason\` appears ${reasonMentions} times at the render site -- it may appear exactly once, as the argument to steamBlockedMessage(`
    )
  }
  if (!/steamBlockedMessage\([^)]*reason/.test(source)) {
    throw new Error(
      'assertCopyResolvedThroughTable: the single `reason` mention is not the argument to steamBlockedMessage('
    )
  }
}

function assertSteamBranchMarshalsThroughInstallSteamGame(source: string) {
  if (
    !source.includes(
      'installSteamGame(game.app_name, game, undefined, steamWindowsChosen)'
    )
  ) {
    throw new Error(
      'assertSteamBranchMarshalsThroughInstallSteamGame: the Steam branch does not marshal through installSteamGame( with no path argument (undefined keeps the default)'
    )
  }
  if (source.includes("installPath: 'default'")) {
    throw new Error(
      'assertSteamBranchMarshalsThroughInstallSteamGame: the Steam branch still passes installPath: \'default\' -- a second renderer-side definition of "primary" (D-23)'
    )
  }
}

// Quick 261102-pgy: the hand-off wiring gates. Same THROWING-helper idiom.

function assertClientSetupHandOffWired(source: string) {
  if (
    !/handOffSteamClientSetupToDesktop\(\s*game\.app_name,\s*clientSetupHandOff,\s*onExitConsole\s*\)/.test(
      source
    )
  ) {
    throw new Error(
      'assertClientSetupHandOffWired: the overlay does not call handOffSteamClientSetupToDesktop(game.app_name, clientSetupHandOff, onExitConsole)'
    )
  }
  if (!/\{\s*clientSetupHandOff\s*&&\s*\(/.test(source)) {
    throw new Error(
      'assertClientSetupHandOffWired: the hand-off chip is not conditional on clientSetupHandOff'
    )
  }
  if (!source.includes("'gamelib:consoleMode.steamClientSetupHandOff'")) {
    throw new Error(
      'assertClientSetupHandOffWired: the chip label key is missing'
    )
  }
  const writes = source.match(/setClientSetupHandOff\(/g)?.length ?? 0
  if (writes !== 1) {
    throw new Error(
      `assertClientSetupHandOffWired: setClientSetupHandOff( appears ${writes} times -- only the verdict may write it`
    )
  }
  if (
    !/setClientSetupHandOff\(\s*verdict\.clientSetup\s*\?\?\s*null\s*\)/.test(
      source
    )
  ) {
    throw new Error(
      'assertClientSetupHandOffWired: the single write is not setClientSetupHandOff(verdict.clientSetup ?? null)'
    )
  }
  if (source.includes('useSteamClientSetup')) {
    throw new Error(
      'assertClientSetupHandOffWired: the overlay reaches useSteamClientSetup directly -- go through the tested helpers'
    )
  }
}

function assertConsoleExitWired(source: string) {
  if (
    !source.includes(
      "const quit = useCallback(() => navigate('/'), [navigate])"
    )
  ) {
    throw new Error(
      'assertConsoleExitWired: ConsoleMode no longer defines quit as navigate(/)'
    )
  }
  if (!source.includes('onExitConsole={quit}')) {
    throw new Error(
      'assertConsoleExitWired: InstallOverlay does not receive onExitConsole={quit}'
    )
  }
}

function stubWindowApi(overrides: {
  listSteamLibraryTargets?: jest.Mock
  checkDiskSpace?: jest.Mock
  steamClientSetupRecheck?: jest.Mock
}) {
  ;(global as unknown as { window: unknown }).window = {
    api: {
      listSteamLibraryTargets:
        overrides.listSteamLibraryTargets ?? jest.fn().mockResolvedValue([]),
      checkDiskSpace:
        overrides.checkDiskSpace ?? jest.fn().mockResolvedValue(undefined),
      steamClientSetupRecheck:
        overrides.steamClientSetupRecheck ??
        jest.fn().mockResolvedValue({ status: 'ready', ready: true })
    }
  }
}

function teardownWindowApi() {
  delete (global as unknown as { window?: unknown }).window
}

function makeTargets(n: number): SteamInstallLibraryTarget[] {
  return Array.from({ length: n }, (_, i) => ({
    path: `/steam/library-${i}`,
    steamappsDir: `/steam/library-${i}/steamapps`,
    isPrimary: i === 0
  })) as SteamInstallLibraryTarget[]
}

function makeDisk(overrides: { free?: number; validPath?: boolean }): {
  free: number
  diskSize: number
  message: string
  validPath: boolean
  validFlatpakPath: boolean
} {
  return {
    free: overrides.free ?? 2 * 1024 ** 3,
    diskSize: 100 * 1024 ** 3,
    message: '',
    validPath: overrides.validPath ?? true,
    validFlatpakPath: true
  }
}

const LOW_SPACE_FLOOR_BYTES = 1024 ** 3

beforeEach(() => {
  teardownWindowApi()
})

afterAll(() => {
  teardownWindowApi()
})

describe('probeSteamQuickInstallTarget (D-29 inheriting D-24)', () => {
  it('A1: 0 libraries -> ok, and checkDiskSpace was NOT called', async () => {
    const checkDiskSpace = jest.fn().mockResolvedValue(undefined)
    stubWindowApi({
      listSteamLibraryTargets: jest.fn().mockResolvedValue([]),
      checkDiskSpace
    })
    const verdict = await probeSteamQuickInstallTarget()
    expect(verdict).toEqual({ ok: true })
    expect(checkDiskSpace).not.toHaveBeenCalled()
  })

  it('A1b (quick 261030-o77): the appName is forwarded to listSteamLibraryTargets', async () => {
    const listSteamLibraryTargets = jest.fn().mockResolvedValue([])
    stubWindowApi({ listSteamLibraryTargets })
    await probeSteamQuickInstallTarget('570')
    expect(listSteamLibraryTargets).toHaveBeenCalledWith('570')
  })

  it('A2: 1 valid library -> ok, carrying the resolved library root as targetPath', async () => {
    const targets = makeTargets(1)
    stubWindowApi({
      listSteamLibraryTargets: jest.fn().mockResolvedValue(targets),
      checkDiskSpace: jest.fn().mockResolvedValue(makeDisk({}))
    })
    const verdict = await probeSteamQuickInstallTarget()
    expect(verdict).toEqual({ ok: true, targetPath: at(targets, 0).path })
  })

  it('A14: two libraries, index 1 primary, disk ok -> targetPath is the primary library root, never its steamappsDir', async () => {
    const targets = makeTargets(2)
    at(targets, 0).isPrimary = false
    at(targets, 1).isPrimary = true
    stubWindowApi({
      listSteamLibraryTargets: jest.fn().mockResolvedValue(targets),
      checkDiskSpace: jest.fn().mockResolvedValue(makeDisk({}))
    })
    const verdict = await probeSteamQuickInstallTarget()
    expect(verdict).toEqual({ ok: true, targetPath: at(targets, 1).path })
    expect(verdict).not.toEqual(
      expect.objectContaining({ targetPath: at(targets, 1).steamappsDir })
    )
  })

  it("A3: validPath false -> not ok, 'library-missing', degrade.libraryPath equals the resolved primary's path", async () => {
    const targets = makeTargets(1)
    stubWindowApi({
      listSteamLibraryTargets: jest.fn().mockResolvedValue(targets),
      checkDiskSpace: jest
        .fn()
        .mockResolvedValue(makeDisk({ validPath: false }))
    })
    const verdict = await probeSteamQuickInstallTarget()
    expect(verdict.ok).toBe(false)
    if (!verdict.ok) {
      expect(verdict.degrade.reason).toBe('library-missing')
      expect(verdict.degrade.libraryPath).toBe(at(targets, 0).path)
    }
  })

  it('A4: free space boundary asserted on both sides', async () => {
    const targets = makeTargets(1)
    stubWindowApi({
      listSteamLibraryTargets: jest.fn().mockResolvedValue(targets),
      checkDiskSpace: jest
        .fn()
        .mockResolvedValue(makeDisk({ free: LOW_SPACE_FLOOR_BYTES - 1 }))
    })
    const belowFloor = await probeSteamQuickInstallTarget()
    expect(belowFloor.ok).toBe(false)
    if (!belowFloor.ok) {
      expect(belowFloor.degrade.reason).toBe('library-full')
    }

    stubWindowApi({
      listSteamLibraryTargets: jest.fn().mockResolvedValue(targets),
      checkDiskSpace: jest
        .fn()
        .mockResolvedValue(makeDisk({ free: LOW_SPACE_FLOOR_BYTES }))
    })
    const atFloor = await probeSteamQuickInstallTarget()
    expect(atFloor).toEqual({ ok: true, targetPath: at(targets, 0).path })
  })

  it("A5: probes the RESOLVED primary's steamappsDir, never .path, exactly once", async () => {
    const targets = makeTargets(2)
    // Make index 1 primary so a naive at(targets, 0) read would be caught.
    at(targets, 0).isPrimary = false
    at(targets, 1).isPrimary = true
    const checkDiskSpace = jest.fn().mockResolvedValue(makeDisk({}))
    stubWindowApi({
      listSteamLibraryTargets: jest.fn().mockResolvedValue(targets),
      checkDiskSpace
    })
    await probeSteamQuickInstallTarget()
    expect(checkDiskSpace).toHaveBeenCalledTimes(1)
    expect(checkDiskSpace).toHaveBeenCalledWith(at(targets, 1).steamappsDir)
    expect(checkDiskSpace).not.toHaveBeenCalledWith(at(targets, 1).path)
  })

  // 34.13 review B-WR-01: this spec used to assert that `onlyLibrary` was
  // carried through, true with one library and false with two. That field is
  // GONE -- it was computed from the probe's own library count while the copy
  // it selected depends on `gating.libraryDropdown`, a different predicate
  // resolved in `steamSectionGating.ts`, so the dialog was branching on a
  // field that could not answer the question. The obligation that replaces it
  // is the one that still matters here: the degrade record the Console Mode
  // probe produces carries EXACTLY the two fields the overlay renders from,
  // independent of how many libraries exist.
  it('A6: the degrade record carries exactly {reason, libraryPath}, for one library and for two', async () => {
    for (const libraryCount of [1, 2]) {
      stubWindowApi({
        listSteamLibraryTargets: jest
          .fn()
          .mockResolvedValue(makeTargets(libraryCount)),
        checkDiskSpace: jest
          .fn()
          .mockResolvedValue(makeDisk({ validPath: false }))
      })
      const verdict = await probeSteamQuickInstallTarget()
      expect(verdict.ok).toBe(false)
      if (!verdict.ok) {
        expect(Object.keys(verdict.degrade).sort()).toEqual([
          'libraryPath',
          'reason'
        ])
        expect(verdict.degrade).not.toHaveProperty('onlyLibrary')
      }
    }
  })

  it('A7 DISCRIMINATOR: an UNKNOWN disk verdict is not a failed one -- a rejected checkDiskSpace yields ok, with the resolved targetPath', async () => {
    const targets = makeTargets(1)
    stubWindowApi({
      listSteamLibraryTargets: jest.fn().mockResolvedValue(targets),
      checkDiskSpace: jest.fn().mockRejectedValue(new Error('probe failed'))
    })
    const verdict = await probeSteamQuickInstallTarget()
    expect(verdict).toEqual({ ok: true, targetPath: at(targets, 0).path })
  })

  it('A8: a rejected listSteamLibraryTargets yields ok (the A1 shape, reached by failure)', async () => {
    const checkDiskSpace = jest.fn().mockResolvedValue(undefined)
    stubWindowApi({
      listSteamLibraryTargets: jest
        .fn()
        .mockRejectedValue(new Error('ipc failed')),
      checkDiskSpace
    })
    const verdict = await probeSteamQuickInstallTarget()
    expect(verdict).toEqual({ ok: true })
    expect(checkDiskSpace).not.toHaveBeenCalled()
  })

  it('A9: probeSteamQuickInstallTarget never rejects, even when both channels reject', async () => {
    stubWindowApi({
      listSteamLibraryTargets: jest
        .fn()
        .mockRejectedValue(new Error('ipc failed')),
      checkDiskSpace: jest.fn().mockRejectedValue(new Error('probe failed'))
    })
    await expect(probeSteamQuickInstallTarget()).resolves.toBeDefined()
  })
})

describe('probeSteamQuickInstallTarget client cause (quick 261102-pgy)', () => {
  const missingDisk = () =>
    jest.fn().mockResolvedValue(makeDisk({ validPath: false }))

  it("A10 (261102-pgy): library-missing + recheck needs-install -> clientSetup 'install', recheck called once with the appName", async () => {
    const targets = makeTargets(1)
    const steamClientSetupRecheck = jest
      .fn()
      .mockResolvedValue({ status: 'needs-install', ready: false })
    stubWindowApi({
      listSteamLibraryTargets: jest.fn().mockResolvedValue(targets),
      checkDiskSpace: missingDisk(),
      steamClientSetupRecheck
    })
    const verdict = await probeSteamQuickInstallTarget('570')
    expect(verdict).toEqual({
      ok: false,
      degrade: { reason: 'library-missing', libraryPath: at(targets, 0).path },
      clientSetup: 'install'
    })
    expect(steamClientSetupRecheck).toHaveBeenCalledTimes(1)
    expect(steamClientSetupRecheck).toHaveBeenCalledWith('570')
  })

  it("A11 (261102-pgy): recheck needs-launch -> clientSetup 'launch-once'", async () => {
    const targets = makeTargets(1)
    stubWindowApi({
      listSteamLibraryTargets: jest.fn().mockResolvedValue(targets),
      checkDiskSpace: missingDisk(),
      steamClientSetupRecheck: jest
        .fn()
        .mockResolvedValue({ status: 'needs-launch', ready: false })
    })
    const verdict = await probeSteamQuickInstallTarget('570')
    expect(verdict).toEqual({
      ok: false,
      degrade: { reason: 'library-missing', libraryPath: at(targets, 0).path },
      clientSetup: 'launch-once'
    })
  })

  it.each([
    [
      'a ready recheck',
      jest.fn().mockResolvedValue({ status: 'ready', ready: true })
    ],
    [
      'an invalid-app-id recheck (a non-numeric appId)',
      jest.fn().mockResolvedValue({
        status: 'invalid-app-id',
        ready: false,
        error: 'Invalid appId: "x"'
      })
    ],
    [
      'an invalid-app-id recheck with no error',
      jest.fn().mockResolvedValue({ status: 'invalid-app-id', ready: false })
    ],
    ['a rejected recheck', jest.fn().mockRejectedValue(new Error('ipc failed'))]
  ])(
    'A12 (261102-pgy): %s keeps the existing library-missing card, no clientSetup',
    async (_label, steamClientSetupRecheck) => {
      stubWindowApi({
        listSteamLibraryTargets: jest.fn().mockResolvedValue(makeTargets(1)),
        checkDiskSpace: missingDisk(),
        steamClientSetupRecheck
      })
      const verdict = await probeSteamQuickInstallTarget('570')
      expect(verdict.ok).toBe(false)
      if (!verdict.ok) {
        expect(verdict.degrade.reason).toBe('library-missing')
      }
      expect(verdict).not.toHaveProperty('clientSetup')
    }
  )

  it('A13 (261102-pgy): library-full, ok, 0 libraries and an appName-less probe never call the recheck', async () => {
    const recheck = () =>
      jest.fn().mockResolvedValue({ status: 'needs-install', ready: false })

    const full = recheck()
    stubWindowApi({
      listSteamLibraryTargets: jest.fn().mockResolvedValue(makeTargets(1)),
      checkDiskSpace: jest
        .fn()
        .mockResolvedValue(makeDisk({ free: LOW_SPACE_FLOOR_BYTES - 1 })),
      steamClientSetupRecheck: full
    })
    const fullVerdict = await probeSteamQuickInstallTarget('570')
    expect(fullVerdict).not.toHaveProperty('clientSetup')
    expect(full).not.toHaveBeenCalled()

    const okCheck = recheck()
    stubWindowApi({
      listSteamLibraryTargets: jest.fn().mockResolvedValue(makeTargets(1)),
      checkDiskSpace: jest.fn().mockResolvedValue(makeDisk({})),
      steamClientSetupRecheck: okCheck
    })
    const okVerdict = await probeSteamQuickInstallTarget('570')
    expect(okVerdict).toEqual({ ok: true, targetPath: '/steam/library-0' })
    expect(okCheck).not.toHaveBeenCalled()

    const zero = recheck()
    stubWindowApi({
      listSteamLibraryTargets: jest.fn().mockResolvedValue([]),
      steamClientSetupRecheck: zero
    })
    const zeroVerdict = await probeSteamQuickInstallTarget('570')
    expect(zeroVerdict).toEqual({ ok: true })
    expect(zero).not.toHaveBeenCalled()

    const noName = recheck()
    stubWindowApi({
      listSteamLibraryTargets: jest.fn().mockResolvedValue(makeTargets(1)),
      checkDiskSpace: missingDisk(),
      steamClientSetupRecheck: noName
    })
    const noNameVerdict = await probeSteamQuickInstallTarget()
    expect(noNameVerdict.ok).toBe(false)
    expect(noNameVerdict).not.toHaveProperty('clientSetup')
    expect(noName).not.toHaveBeenCalled()
  })
})

type ConsoleFocusKeyLike = 'platform' | 'wine' | 'cancel' | 'install'
// The four original keys. 'setupSteam' (quick 261102-pgy) is the one exception
// for runner 'steam' and is pinned separately in B5.
const ALL_FOCUS_KEYS: ConsoleFocusKeyLike[] = [
  'platform',
  'wine',
  'cancel',
  'install'
]
const NON_STEAM_RUNNERS: Runner[] = ['gog', 'legendary', 'nile', 'sideload']

describe('resolveConsoleActionIntent (the A-button bypass gate)', () => {
  it("B1: { runner: 'steam', focused: 'install' } -> 'install' (quick 261107-kn8)", () => {
    expect(
      resolveConsoleActionIntent({ runner: 'steam', focused: 'install' })
    ).toBe('install')
  })

  it.each(ALL_FOCUS_KEYS)(
    "B2: runner 'steam' with focused '%s' resolves exactly like a non-Steam runner (the hand-off key 'setupSteam' is the one exception, see B5)",
    (focused) => {
      const expected = {
        install: 'install',
        cancel: 'dismiss',
        platform: 'none',
        wine: 'none'
      }[focused]
      expect(resolveConsoleActionIntent({ runner: 'steam', focused })).toBe(
        expected
      )
      expect(resolveConsoleActionIntent({ runner: 'gog', focused })).toBe(
        expected
      )
    }
  )

  it.each(NON_STEAM_RUNNERS)(
    "B3 DISCRIMINATOR: D-28 -- non-Steam runner (%s) keeps today's behavior exactly",
    (runner) => {
      expect(resolveConsoleActionIntent({ runner, focused: 'install' })).toBe(
        'install'
      )
      expect(resolveConsoleActionIntent({ runner, focused: 'cancel' })).toBe(
        'dismiss'
      )
      expect(resolveConsoleActionIntent({ runner, focused: 'platform' })).toBe(
        'none'
      )
      expect(resolveConsoleActionIntent({ runner, focused: 'wine' })).toBe(
        'none'
      )
    }
  )

  it("B5 (261102-pgy): the hand-off key is 'handoff' for steam and 'none' for every other runner", () => {
    expect(
      resolveConsoleActionIntent({ runner: 'steam', focused: 'setupSteam' })
    ).toBe('handoff')
    for (const runner of NON_STEAM_RUNNERS) {
      expect(
        resolveConsoleActionIntent({ runner, focused: 'setupSteam' })
      ).toBe('none')
    }
  })

  // B4: the function takes no "blocked" input. The answer is 'dismiss' for
  // Steam in BOTH the transient "Opening Steam…" state and the D-29 failure
  // state -- an input the result does not depend on would invite a future
  // reader to treat it as load-bearing when it never was.
  //
  // 34.13 review C-07: this used to assert
  // `resolveConsoleActionIntent.length <= 1`. The function takes a SINGLE
  // DESTRUCTURED OBJECT, so `Function.prototype.length` is 1 no matter how
  // many properties that object grows -- adding `blocked:
  // SteamQuickInstallDegrade` to the parameter, the exact drift the spec is
  // named for, left `.length` at 1 and the spec green. It could not fail for
  // the reason its name gave. Measure the destructured SHAPE instead.
  // 34.13 review C-24: the reworked B4 screened a DENYLIST
  // (`not.toMatch(/blocked|degrade/)`), so a fourth parameter named anything
  // else -- `verdict` was the concrete counter-example -- passed cleanly. The
  // spec's own name is "carries no blocked/degrade key", so the name and the
  // assertion agreed; the residual risk was that the drift need not be spelled
  // `blocked` or `degrade`. Assert the key SET is exactly {runner, focused}
  // instead: an allowlist cannot be defeated by choosing a different name.
  it('B4: the parameter object destructures EXACTLY {runner, focused}', () => {
    expect(destructuredIntentParams(readStrippedTargetModule())).toEqual([
      'focused',
      'runner'
    ])
  })

  it.each(['blocked', 'degrade', 'verdict'])(
    'B4-C24-RED: a fourth parameter named "%s" DERIVED FROM THE REAL SOURCE trips the allowlist',
    (extraName) => {
      const knownBad = readStrippedTargetModule().replace(
        /(resolveConsoleActionIntent\(\{[^}]*)\}/,
        `$1,\n  ${extraName}\n}`
      )
      expect(knownBad).not.toBe(readStrippedTargetModule())
      expect(destructuredIntentParams(knownBad)).not.toEqual([
        'focused',
        'runner'
      ])
      // `verdict` is the one the denylist version could NOT see -- proof the
      // allowlist strictly dominates it.
      if (extraName === 'verdict') {
        const signature =
          knownBad.match(/resolveConsoleActionIntent\(\{[^}]*\}/)?.[0] ?? ''
        expect(signature).not.toMatch(/blocked|degrade/)
      }
    }
  )

  it('B4-RED: the reworked gate trips against a signature DERIVED FROM THE REAL SOURCE with a blocked key added', () => {
    const knownBad = readStrippedTargetModule().replace(
      'resolveConsoleActionIntent({\n  runner,\n  focused\n}',
      'resolveConsoleActionIntent({\n  runner,\n  focused,\n  blocked\n}'
    )
    const signature =
      knownBad.match(/resolveConsoleActionIntent\(\{[^}]*\}/)?.[0] ?? ''
    expect(signature).toMatch(/blocked/)
    // ...and the OLD assertion would still have passed on that same input,
    // which is the whole finding.
    expect(resolveConsoleActionIntent.length).toBeLessThanOrEqual(1)
  })
})

describe('steamBlockedMessageKey', () => {
  it("C1: 'library-missing' -> 'consoleMode.steamInstallLibraryMissing'", () => {
    expect(steamBlockedMessageKey('library-missing')).toBe(
      'consoleMode.steamInstallLibraryMissing'
    )
  })

  it("C2: 'library-full' -> 'consoleMode.steamInstallLibraryFull'", () => {
    expect(steamBlockedMessageKey('library-full')).toBe(
      'consoleMode.steamInstallLibraryFull'
    )
  })

  // 34.13 review C-07: this used to build a hand-written array typed with a
  // hand-written union (`Array<'library-missing' | 'library-full'>`) and loop
  // over it. A third reason added to `SteamQuickInstallDegrade` upstream left
  // that literal untouched and the spec green -- it could not observe the
  // exhaustiveness it was named for. Two independent replacements, because
  // ts-jest here is TRANSPILE-ONLY and only one of them is visible to jest:
  //
  //  (1) a compile-time bidirectional-assignability pin, which `tsc --noEmit`
  //      (the ONLY real type gate in this repo) must satisfy, and
  //  (2) a runtime gate on the source, which jest can actually fail.
  const ALL_REASONS = ['library-missing', 'library-full'] as const

  // (1) Both directions: a NEW union member makes `_ForwardExhaustive` fail
  // (the union no longer extends the literal tuple), and a member DELETED
  // from ALL_REASONS makes `_BackwardExhaustive` fail. Invisible to jest; a
  // `pnpm codecheck` obligation.
  type _ForwardExhaustive =
    SteamQuickInstallDegrade['reason'] extends (typeof ALL_REASONS)[number]
      ? true
      : never
  type _BackwardExhaustive =
    (typeof ALL_REASONS)[number] extends SteamQuickInstallDegrade['reason']
      ? true
      : never
  const _forward: _ForwardExhaustive = true
  const _backward: _BackwardExhaustive = true

  it('C3: every member of the real union resolves to a real key (compile-pinned above)', () => {
    expect(_forward).toBe(true)
    expect(_backward).toBe(true)
    for (const reason of ALL_REASONS) {
      expect(typeof steamBlockedMessageKey(reason)).toBe('string')
      expect(steamBlockedMessageKey(reason).length).toBeGreaterThan(0)
    }
  })

  it('C3b: the source-level exhaustiveness mechanism is the Record<union, ...> type, not a hand-listed object', () => {
    // This is the half jest CAN fail. If someone widens the table's type to
    // `Partial<Record<...>>` or to a plain object literal type, the compile
    // error a third reason would have produced disappears silently -- and
    // ts-jest's transpile-only mode means no test would notice.
    const source = readStrippedTargetModule()
    expect(source).toMatch(
      /Record<\s*SteamQuickInstallDegrade\['reason'\],\s*\[string, string\]\s*>/
    )
    expect(source).not.toMatch(/Partial<\s*Record<\s*SteamQuickInstallDegrade/)
  })

  it('C3b-RED: the C3b gate trips against a widening DERIVED FROM THE REAL SOURCE', () => {
    const knownBad = readStrippedTargetModule().replace(
      'Record<',
      'Partial<Record<'
    )
    expect(knownBad).not.toMatch(
      /(?<!Partial<)Record<\s*SteamQuickInstallDegrade\['reason'\],\s*\[string, string\]\s*>/
    )
  })
})

describe('InstallOverlay/index.tsx source gates (D-29, comment-stripped)', () => {
  it('D1: contains probeSteamQuickInstallTarget and resolveConsoleActionIntent', () => {
    const source = readStrippedOverlay()
    expect(source).toMatch(/probeSteamQuickInstallTarget/)
    expect(source).toMatch(/resolveConsoleActionIntent/)
  })

  it('D2: the D-29 "no options path" proof -- zero startSteamQuickInstall, zero openSteamInstallOptions', () => {
    expect(() => assertNoOptionsPath(readStrippedOverlay())).not.toThrow()
  })

  it('D2-RED: the gate itself trips on a known-bad input DERIVED FROM THE REAL SOURCE', () => {
    // Derived: the real overlay with its `installSteamGame(` call swapped for
    // the D-29-forbidden options door, i.e. the regression this guards.
    const knownBad = readStrippedOverlay().replace(
      'installSteamGame(game.app_name, game, undefined, steamWindowsChosen)',
      'openSteamInstallOptions(game.app_name, game)'
    )
    expect(knownBad).not.toBe(readStrippedOverlay())
    expect(() => assertNoOptionsPath(knownBad)).toThrow(
      /openSteamInstallOptions/
    )
  })

  it("D3: the D-29 degrade record's libraryPath never reaches the overlay, so the failure card stays path-free", () => {
    expect(() =>
      assertNoFilesystemPathOnScreen(readStrippedOverlay())
    ).not.toThrow()
  })

  it('D3-RED: the gate itself trips on a known-bad input DERIVED FROM THE REAL SOURCE', () => {
    // Derived: the real overlay with the degrade record's path interpolated
    // into the failure card, which is exactly how this leaks in practice.
    const knownBad = readStrippedOverlay().replace(
      'steamBlockedMessage(',
      '(steamBlocked.libraryPath, steamBlockedMessage)('
    )
    expect(knownBad).not.toBe(readStrippedOverlay())
    expect(() => assertNoFilesystemPathOnScreen(knownBad)).toThrow(
      /libraryPath/
    )
  })

  it('D4: the non-Steam path is untouched', () => {
    const source = readStrippedOverlay()
    expect(source).toContain("installPath: installPath || 'default'")
    // CORRECTED by 34.13 review WR-02: this assertion used to read
    // `toContain("platformToInstall: 'Windows'")` and was described as
    // proving "the non-Steam path is untouched" -- but the non-Steam
    // call passes the `platformToInstall` VARIABLE (line 225), never the
    // literal. The only literal `platformToInstall: 'Windows'` in this
    // file lived in the STEAM branch, so this assertion was measuring the
    // opposite of the property it named, and WR-02's removal of that
    // Steam-branch call is what exposed it. The non-Steam call's real
    // shape is the variable pass-through.
    expect(source).toContain('platformToInstall,')
  })

  it('D5: nothing installs or auto-dismisses on mount -- no setTimeout(, and installSteamGame( appears only after the installGame handler begins', () => {
    expect(() =>
      assertNoAutoInstallOnMount(readStrippedOverlay())
    ).not.toThrow()
  })

  it('D5-RED-a: an install fired from the mount probe is rejected, DERIVED FROM THE REAL SOURCE', () => {
    const real = readStrippedOverlay()
    const knownBad = real.replace(
      'probeSteamQuickInstallTarget(',
      'probeSteamQuickInstallTarget(installSteamGame(game.app_name, game).catch(x);'
    )
    expect(knownBad).not.toBe(real)
    expect(() => assertNoAutoInstallOnMount(knownBad)).toThrow(
      /before installGame/
    )
  })

  it('D5-RED-b: a restored auto-dismiss timer is rejected, DERIVED FROM THE REAL SOURCE', () => {
    const real = readStrippedOverlay()
    const knownBad = `${real}\nsetTimeout(() => onDismiss(), 1500)`
    expect(() => assertNoAutoInstallOnMount(knownBad)).toThrow(/timer/)
  })

  it('D12: Steam never writes a Wine config -- installSteamGame( precedes writeConfig(', () => {
    expect(() =>
      assertSteamNeverWritesWineConfig(readStrippedOverlay())
    ).not.toThrow()
  })

  it('D12-RED: moving the Steam call after writeConfig( is rejected, DERIVED FROM THE REAL SOURCE', () => {
    const real = readStrippedOverlay()
    const knownBad = `${real.replace(
      'installSteamGame(game.app_name, game, undefined, steamWindowsChosen)',
      'noop(game.app_name, game)'
    )}\ninstallSteamGame(game.app_name, game)`
    expect(knownBad).not.toBe(real)
    expect(() => assertSteamNeverWritesWineConfig(knownBad)).toThrow(
      /before writeConfig/
    )
  })

  // WR-01 (34.13 review): the exhaustive mapping is only worth anything if
  // the RENDER SITE uses it. Before this gate, `steamBlockedMessageKey` was
  // imported nowhere outside this test file and the overlay inlined its own
  // `reason === 'library-missing' ? ... : ...` ternary -- which routes any
  // future third reason into the library-full copy, i.e. exactly the defect
  // the exhaustive mapping advertises that it prevents.
  it('D7: the overlay RESOLVES the copy through steamBlockedMessage( and carries no local reason ternary', () => {
    expect(() =>
      assertCopyResolvedThroughTable(readStrippedOverlay())
    ).not.toThrow()
  })

  it('D7-RED: the D7 gate itself trips against the pre-fix render site, DERIVED FROM THE REAL SOURCE', () => {
    // 34.13 review C-08: the previous version of this spec asserted that a
    // hand-written string literal three lines above it contained a
    // substring. It never invoked the gate, so nothing proved the gate could
    // trip. Now the real source is mutated back into the pre-fix shape and
    // driven through the identical helper the real gate uses.
    const knownBad = readStrippedOverlay().replace(
      'steamBlockedMessage(',
      "steamBlocked.reason === 'library-missing' ? a : b; noSuchLookup("
    )
    expect(knownBad).not.toBe(readStrippedOverlay())
    expect(() => assertCopyResolvedThroughTable(knownBad)).toThrow(
      /does not call steamBlockedMessage/
    )
  })

  it('D7-RED-b: a render site that keeps the lookup but ALSO re-branches locally is rejected', () => {
    const knownBad =
      readStrippedOverlay() +
      "\nconst x = steamBlocked.reason === 'library-full'"
    expect(() => assertCopyResolvedThroughTable(knownBad)).toThrow(
      /re-branches locally/
    )
  })

  // ── 34.13 review C-24 ────────────────────────────────────────────────────
  // The denylist above screened only the two `===` equality forms, so a
  // `switch` re-branch — the SAME defect, spelled differently — passed
  // cleanly. These two known-bads are the ones that defeated the pre-C-24
  // gate; both are now rejected.
  it('D7-C24-RED-a: a `switch (steamBlocked.reason)` re-branch is rejected', () => {
    const knownBad =
      readStrippedOverlay() +
      "\nswitch (steamBlocked.reason) { case 'library-missing': return a; default: return b }"
    // Proof the PRE-C24 gate could not see it: neither banned equality form
    // appears anywhere in this input.
    expect(knownBad).not.toContain("reason === 'library-missing'")
    expect(knownBad).not.toContain("reason === 'library-full'")
    expect(() => assertCopyResolvedThroughTable(knownBad)).toThrow(
      /re-branches on `reason` with a switch|appears \d+ times/
    )
  })

  it('D7-C24-RED-b: any SECOND mention of `reason` at the render site is rejected, however it is spelled', () => {
    const knownBad =
      readStrippedOverlay() + '\nconst copy = TABLE[steamBlocked.reason]'
    expect(knownBad).not.toContain("reason === 'library-missing'")
    expect(knownBad).not.toContain("reason === 'library-full'")
    expect(knownBad).not.toMatch(/switch\s*\(\s*[\w.?]*reason\s*\)/)
    expect(() => assertCopyResolvedThroughTable(knownBad)).toThrow(
      /appears 2 times at the render site/
    )
  })

  // NARROWED BY 34.13 review WR-02 (was: `toBe(2)`). The Steam branch's
  // generic `install({ ... installPath: 'default' ... })` call is GONE --
  // it resolved to `AppSettings.defaultInstallPath` (GameLib's generic
  // install dir), not the Steam library the free-space check above had just
  // validated, contradicting D-23. The Steam branch now calls
  // `installSteamGame(...)` with no path, so exactly ONE `install({`
  // remains: the pre-existing, untouched non-Steam `installGame()` call.
  // The plan's original intent ("no second install path on the Steam
  // branch") is now proven more directly by D8 below.
  it('D6: exactly ONE occurrence of install({ -- only the pre-existing non-Steam installGame() call survives', () => {
    const source = readStrippedOverlay()
    const count = (source.match(/install\(\{/g) ?? []).length
    expect(count).toBe(1)
  })

  it('D8: the Steam branch marshals through installSteamGame( with no path argument (D-23) and never the generic helper', () => {
    expect(() =>
      assertSteamBranchMarshalsThroughInstallSteamGame(readStrippedOverlay())
    ).not.toThrow()
  })

  it('D8-RED: the D8 gate itself trips against the pre-fix Steam-branch call, DERIVED FROM THE REAL SOURCE', () => {
    const knownBad = readStrippedOverlay().replace(
      'installSteamGame(game.app_name, game, undefined, steamWindowsChosen)',
      "install({ gameInfo: game, installPath: 'default' })"
    )
    expect(knownBad).not.toBe(readStrippedOverlay())
    expect(() =>
      assertSteamBranchMarshalsThroughInstallSteamGame(knownBad)
    ).toThrow(/does not marshal through installSteamGame/)
  })

  it("D8-RED-b: a Steam branch that keeps the call but re-adds installPath: 'default' is rejected", () => {
    const knownBad =
      readStrippedOverlay() + "\nconst y = { installPath: 'default' }"
    expect(() =>
      assertSteamBranchMarshalsThroughInstallSteamGame(knownBad)
    ).toThrow(/installPath/)
  })
})

describe('handOffSteamClientSetupToDesktop (quick 261102-pgy)', () => {
  beforeEach(() => {
    useSteamClientSetup.setState({
      isOpen: false,
      appName: undefined,
      reason: undefined
    })
  })

  it.each(['install', 'launch-once'] as const)(
    "H1/H2: hand-off with '%s' opens the store with the appName BEFORE exiting, and exits once",
    (clientSetup) => {
      const snapshots: ReturnType<typeof useSteamClientSetup.getState>[] = []
      const exitConsole = jest.fn(() => {
        snapshots.push(useSteamClientSetup.getState())
      })
      handOffSteamClientSetupToDesktop('570', clientSetup, exitConsole)
      const state = useSteamClientSetup.getState()
      expect(state.isOpen).toBe(true)
      expect(state.appName).toBe('570')
      expect(state.reason).toBe(clientSetup)
      expect(exitConsole).toHaveBeenCalledTimes(1)
      const snapshot = at(snapshots, 0)
      expect(snapshot.isOpen).toBe(true)
      expect(snapshot.appName).toBe('570')
      expect(snapshot.reason).toBe(clientSetup)
    }
  )
})

describe('Console Mode hand-off wiring gates (quick 261102-pgy, comment-stripped)', () => {
  it('D9: the overlay offers the hand-off only from the verdict, through the tested helper', () => {
    expect(() =>
      assertClientSetupHandOffWired(readStrippedOverlay())
    ).not.toThrow()
  })

  it('D9-RED-a: a chip rendered unconditionally is rejected', () => {
    const real = readStrippedOverlay()
    const knownBad = real.replace(/\{\s*clientSetupHandOff\s*&&\s*\(/, '{(')
    expect(knownBad).not.toBe(real)
    expect(() => assertClientSetupHandOffWired(knownBad)).toThrow(
      /not conditional/
    )
  })

  it('D9-RED-b: opening the store directly from the overlay is rejected', () => {
    const real = readStrippedOverlay()
    const knownBad = real.replace(
      /handOffSteamClientSetupToDesktop\(\s*game\.app_name,\s*clientSetupHandOff,\s*onExitConsole\s*\)/,
      'useSteamClientSetup.getState().open(game.app_name, clientSetupHandOff)'
    )
    expect(knownBad).not.toBe(real)
    expect(() => assertClientSetupHandOffWired(knownBad)).toThrow(
      /does not call handOffSteamClientSetupToDesktop/
    )
  })

  it('D10: ConsoleMode hands its existing quit to the overlay as onExitConsole', () => {
    const source = stripSourceComments(readFileSync(CONSOLE_MODE_PATH, 'utf8'))
    expect(() => assertConsoleExitWired(source)).not.toThrow()
  })

  it('D10-RED: an overlay given a no-op exit is rejected', () => {
    const real = stripSourceComments(readFileSync(CONSOLE_MODE_PATH, 'utf8'))
    const knownBad = real.replace(
      'onExitConsole={quit}',
      'onExitConsole={() => undefined}'
    )
    expect(knownBad).not.toBe(real)
    expect(() => assertConsoleExitWired(knownBad)).toThrow(/onExitConsole/)
  })
})

describe('releaseUnclaimedSteamClientSetup (quick 261102-pgy)', () => {
  beforeEach(() => {
    useSteamClientSetup.setState({
      isOpen: false,
      appName: undefined,
      reason: undefined
    })
  })

  it('H3: closes a store open for the same appName, leaves another game and a closed store alone', () => {
    useSteamClientSetup.getState().open('570', 'install')
    releaseUnclaimedSteamClientSetup('570')
    expect(useSteamClientSetup.getState().isOpen).toBe(false)

    useSteamClientSetup.getState().open('999', 'launch-once')
    releaseUnclaimedSteamClientSetup('570')
    const other = useSteamClientSetup.getState()
    expect(other.isOpen).toBe(true)
    expect(other.appName).toBe('999')
    expect(other.reason).toBe('launch-once')

    useSteamClientSetup.setState({ isOpen: false })
    releaseUnclaimedSteamClientSetup('999')
    expect(useSteamClientSetup.getState().isOpen).toBe(false)
  })
})

function assertUnclaimedSetupReleased(source: string) {
  const releases =
    source.match(/releaseUnclaimedSteamClientSetup\(\s*game\.app_name\s*\)/g)
      ?.length ?? 0
  if (releases !== 2) {
    throw new Error(
      `assertUnclaimedSetupReleased: releaseUnclaimedSteamClientSetup(game.app_name) appears ${releases} times, expected 2 (in-flight cancelled branch + effect cleanup)`
    )
  }
  if (!source.includes('!handedOffRef.current')) {
    throw new Error(
      'assertUnclaimedSetupReleased: the cleanup is not guarded by !handedOffRef.current'
    )
  }
  const flagIdx = source.indexOf('handedOffRef.current = true')
  const callIdx = source.indexOf('handOffSteamClientSetupToDesktop(')
  if (flagIdx === -1 || callIdx === -1 || flagIdx > callIdx) {
    throw new Error(
      'assertUnclaimedSetupReleased: handedOffRef.current = true must come BEFORE the hand-off call'
    )
  }
}

describe('Console Mode unclaimed-store release gates (quick 261102-pgy, comment-stripped)', () => {
  it('D11: the overlay releases a store it did not hand off, on both unmount paths', () => {
    expect(() =>
      assertUnclaimedSetupReleased(readStrippedOverlay())
    ).not.toThrow()
  })

  it('D11-RED-a: dropping the handed-off flag assignment is rejected', () => {
    const real = readStrippedOverlay()
    const knownBad = real.replace('handedOffRef.current = true', '')
    expect(knownBad).not.toBe(real)
    expect(() => assertUnclaimedSetupReleased(knownBad)).toThrow(
      /must come BEFORE/
    )
  })

  it('D11-RED-b: a renamed release call is rejected', () => {
    const real = readStrippedOverlay()
    const knownBad = real.replace(
      'releaseUnclaimedSteamClientSetup(',
      'releaseSomethingElse('
    )
    expect(knownBad).not.toBe(real)
    expect(() => assertUnclaimedSetupReleased(knownBad)).toThrow(/expected 2/)
  })
})

describe('en catalog (quick 261102-pgy)', () => {
  it('I1: consoleMode.steamClientSetupHandOff matches the overlay in-code default', () => {
    const catalog = JSON.parse(
      readFileSync(
        join(
          __dirname,
          '..',
          '..',
          '..',
          '..',
          '..',
          '..',
          'public',
          'locales',
          'en',
          'gamelib.json'
        ),
        'utf8'
      )
    ) as { consoleMode: Record<string, string> }
    const match = readFileSync(OVERLAY_PATH, 'utf8').match(
      /'gamelib:consoleMode\.steamClientSetupHandOff',\s*'([^']+)'/
    )
    expect(match).not.toBeNull()
    expect(catalog.consoleMode.steamClientSetupHandOff).toBe(match?.[1])
  })
})

describe('en catalog (quick 261107-kn8)', () => {
  it('I2: consoleMode.steamInstallTargetDefault matches the overlay in-code default', () => {
    const catalog = JSON.parse(
      readFileSync(
        join(
          __dirname,
          '..',
          '..',
          '..',
          '..',
          '..',
          '..',
          'public',
          'locales',
          'en',
          'gamelib.json'
        ),
        'utf8'
      )
    ) as { consoleMode: Record<string, string> }
    const match = readFileSync(OVERLAY_PATH, 'utf8').match(
      /'gamelib:consoleMode\.steamInstallTargetDefault',\s*'([^']+)'/
    )
    expect(match).not.toBeNull()
    expect(catalog.consoleMode.steamInstallTargetDefault).toBe(match?.[1])
  })
})

describe('en catalog (quick 261107-mr0)', () => {
  it('I3: consoleMode.steamInstallTargetBridgeBottle matches the overlay in-code default', () => {
    const catalog = JSON.parse(
      readFileSync(
        join(
          __dirname,
          '..',
          '..',
          '..',
          '..',
          '..',
          '..',
          'public',
          'locales',
          'en',
          'gamelib.json'
        ),
        'utf8'
      )
    ) as { consoleMode: Record<string, string> }
    const match = readFileSync(OVERLAY_PATH, 'utf8').match(
      /'gamelib:consoleMode\.steamInstallTargetBridgeBottle',\s*'([^']+)'/
    )
    expect(match).not.toBeNull()
    expect(catalog.consoleMode.steamInstallTargetBridgeBottle).toBe(match?.[1])
  })
})

describe('Console Steam platform offer (quick 261107-mr0)', () => {
  const dualSeed = {
    is_windows_native: true,
    is_mac_native: true,
    steamPlatformsCaptured: true
  }
  const emptySeed = {}
  const dualElig = {
    pending: false,
    bottleRequired: false,
    hasWindowsDepot: true,
    hasMacDepot: true,
    depotSignalCaptured: true
  }
  const verdict = (
    route: SteamBridgeRouteVerdict['route'],
    reason: SteamBridgeRouteVerdict['reason'],
    knownBadReason: SteamBridgeRouteVerdict['knownBadReason'] = null
  ): SteamBridgeRouteVerdict => ({
    route,
    reason,
    knownBadReason,
    missingSymbols: [],
    noticeRequired: false,
    stubbedInterfaces: [],
    identityFallback: false,
    autoCloud: false,
    userRoute: null,
    installedIn: null
  })

  it('P1: darwin + dual seed + dual eligibility -> dual-build', () => {
    expect(
      isConsoleSteamDualBuild({
        hostPlatform: 'darwin',
        game: dualSeed,
        eligibility: dualElig
      })
    ).toBe(true)
  })

  it('P2: uncaptured seed but captured eligibility -> dual-build', () => {
    expect(
      isConsoleSteamDualBuild({
        hostPlatform: 'darwin',
        game: emptySeed,
        eligibility: dualElig
      })
    ).toBe(true)
  })

  it.each([
    ['win32 host', 'win32', dualSeed, dualElig],
    ['linux host', 'linux', dualSeed, dualElig],
    ['pending', 'darwin', dualSeed, { ...dualElig, pending: true }],
    [
      'bottleRequired',
      'darwin',
      dualSeed,
      { ...dualElig, bottleRequired: true }
    ],
    [
      'no windows depot',
      'darwin',
      emptySeed,
      { ...dualElig, hasWindowsDepot: false }
    ],
    ['no mac depot', 'darwin', emptySeed, { ...dualElig, hasMacDepot: false }],
    [
      'settled but uncaptured',
      'darwin',
      emptySeed,
      {
        ...dualElig,
        hasWindowsDepot: false,
        hasMacDepot: false,
        depotSignalCaptured: false
      }
    ]
  ])(
    'P3 known-bad: %s -> not dual-build',
    (_l, hostPlatform, game, eligibility) => {
      expect(isConsoleSteamDualBuild({ hostPlatform, game, eligibility })).toBe(
        false
      )
    }
  )

  it.each(['pending-scan', 'scan-clean', 'seed'] as const)(
    'P4: bridge verdict (%s) offers Mac then Windows',
    (reason) => {
      expect(
        resolveConsoleSteamPlatformOffer({
          dualBuild: true,
          bridgeVerdict: verdict('bridge', reason)
        })
      ).toEqual({ offered: true, options: ['Mac', 'Windows'] })
    }
  )

  it.each([
    ['user-forced-bottle', true, verdict('bottle', 'user-forced-bottle')],
    [
      'known-bad drm-wrapped',
      true,
      verdict('bottle', 'known-bad', 'drm-wrapped')
    ],
    ['win64-no-shim', true, verdict('bottle', 'win64-no-shim')],
    ['failed-this-session', true, verdict('bottle', 'failed-this-session')],
    ['not-eligible', true, verdict('not-eligible', null)],
    ['undefined verdict', true, undefined],
    ['not dual-build', false, verdict('bridge', 'scan-clean')]
  ])('P5 known-bad: %s -> no offer', (_l, dualBuild, bridgeVerdict) => {
    expect(
      resolveConsoleSteamPlatformOffer({ dualBuild, bridgeVerdict })
    ).toEqual({ offered: false, options: [] })
  })

  it('P6: Windows is chosen only when offered and selected', () => {
    const offered = {
      offered: true,
      options: ['Mac', 'Windows'] as Array<'Mac' | 'Windows'>
    }
    const none = { offered: false, options: [] }
    expect(consoleSteamWindowsChosen(offered, 'Windows')).toBe(true)
    expect(consoleSteamWindowsChosen(offered, 'Mac')).toBe(false)
    expect(consoleSteamWindowsChosen(none, 'Windows')).toBe(false)
    expect(consoleSteamWindowsChosen(offered, undefined)).toBe(false)
  })
})

describe('InstallOverlay/index.tsx Steam Platform row contract (quick 261107-mr0)', () => {
  const real = () => readStrippedOverlay()

  it('D13: the real overlay satisfies the contract', () => {
    expect(() => assertConsoleSteamPlatformContract(real())).not.toThrow()
  })

  it.each([
    [
      'D13-RED-a',
      '!isSteam && platformToInstall',
      'platformToInstall',
      /hasWine/
    ],
    [
      'D13-RED-b',
      'undefined, steamWindowsChosen)',
      'undefined, true)',
      /installSteamGame/
    ],
    [
      'D13-RED-d',
      'isSteam ? steamOffer.offered',
      'isSteam ? steamDualBuild',
      /showPlatform/
    ],
    [
      'D13-RED-e',
      'getSteamBridgeRoute(game.app_name, true)',
      'getSteamBridgeRoute(game.app_name)',
      /getSteamBridgeRoute/
    ]
  ])('%s: a derived known-bad trips', (_n, from, to, pattern) => {
    const knownBad = real().replace(from, to)
    expect(knownBad).not.toBe(real())
    expect(() => assertConsoleSteamPlatformContract(knownBad)).toThrow(pattern)
  })

  it('D13-RED-c: a Windows choice not routed through consoleSteamWindowsChosen trips', () => {
    const knownBad = real().replace(
      /const steamWindowsChosen = .*?(?= const )/,
      "const steamWindowsChosen = platformToInstall === 'Windows'"
    )
    expect(knownBad).not.toBe(real())
    expect(() => assertConsoleSteamPlatformContract(knownBad)).toThrow(
      /steamWindowsChosen/
    )
  })

  it('D13-RED-f: a forceWindowsViaBottle token trips', () => {
    const knownBad = `${real()} const f = forceWindowsViaBottle`
    expect(() => assertConsoleSteamPlatformContract(knownBad)).toThrow(
      /forceWindowsViaBottle/
    )
  })
})

function assertConsoleSteamPlatformContract(source: string) {
  const hasWine = source.match(/const hasWine = .*?(?= const )/)
  if (!hasWine || !hasWine[0].includes('!isSteam')) {
    throw new Error('hasWine declaration must contain !isSteam')
  }
  const calls = source.match(/installSteamGame\([^)]*\)/g) ?? []
  if (
    calls.length !== 1 ||
    calls[0] !==
      'installSteamGame(game.app_name, game, undefined, steamWindowsChosen)'
  ) {
    throw new Error(
      `installSteamGame calls must be exactly one (game.app_name, game, undefined, steamWindowsChosen); found ${JSON.stringify(calls)}`
    )
  }
  if (
    !source.includes('const steamWindowsChosen = consoleSteamWindowsChosen(')
  ) {
    throw new Error(
      'steamWindowsChosen must be declared via consoleSteamWindowsChosen('
    )
  }
  const showPlatform = source.match(/const showPlatform = .*?(?= const )/)
  if (
    !showPlatform ||
    !showPlatform[0].includes('isSteam ? steamOffer.offered')
  ) {
    throw new Error(
      'showPlatform declaration must contain isSteam ? steamOffer.offered'
    )
  }
  const bridgeCalls = source.match(/getSteamBridgeRoute\(/g)?.length ?? 0
  const exact =
    source.match(/getSteamBridgeRoute\(game\.app_name, true\)/g)?.length ?? 0
  if (bridgeCalls !== 1 || exact !== 1) {
    throw new Error(
      'getSteamBridgeRoute( must appear exactly once, as getSteamBridgeRoute(game.app_name, true)'
    )
  }
  if (source.includes('forceWindowsViaBottle')) {
    throw new Error('forceWindowsViaBottle appears in the Console overlay')
  }
}
