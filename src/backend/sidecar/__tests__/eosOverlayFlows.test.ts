/**
 * The sidecar no longer registers any EOS (Epic Online Services) overlay channel (Phase 91.1 Plan 22, D-22): all eight are native `legendary`
 * channels answered by the Rust shell, and `eosOverlayFlowRegistration.ts` is deleted (with it the sidecar's one place that wired them). Two
 * describe blocks:
 *
 *   1. Absence -- the registration module is gone, `handlers.ts` does not name it, and no sidecar source names an EOS channel in code (one owner
 *      per channel, D-12). The native router's manifest tests (`native_manifest_legendary_*`, Rust) prove the other side: each channel has a
 *      handler there.
 *   2. Fail-closed gate proof (Phase 35 plan 26, REQ-35-17, T-35-122) -- exercises the REAL `remove()`/`enable()` of the TypeScript original
 *      `eos_overlay.ts` (which the oracle tests still read until 91.2 deletes it) to prove the `confirmed !== true` gate refuses on every
 *      non-`true` shape and proceeds ONLY on the literal `true`, and that `enable()`'s not-installed branch reports `installNow: true`. The Rust
 *      twins of these gates are the crate's `golden_eos` replays and the shell's `legendary_native` tests; no real `eos-overlay` runs in either.
 */

// `backend/logger`'s real module requires an `initLogger()` call this suite never makes
// (`heroicLogWriter` is otherwise undefined) -- Describe 2's real `remove()` calls `logWarning`
// on refusal, so this must be mocked for that path to run at all. Mirrors
// `downloadmanager/__tests__/utils.test.ts`'s convention.
jest.mock('backend/logger', () => ({
  logError: jest.fn(),
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  LogPrefix: { Legendary: 'Legendary' }
}))

import { existsSync, readdirSync, readFileSync } from 'fs'
import { join } from 'path'

import { stripSourceComments } from 'backend/testUtils/stripSourceComments'

// The injected library managers: only `legendary` is reached by the EOS overlay functions.
const mockRunRunnerCommand = jest.fn()
const mockLibrary = {
  legendary: { runRunnerCommand: mockRunRunnerCommand }
}

const EOS_CHANNELS = [
  'getEosOverlayStatus',
  'getLatestEosOverlayVersion',
  'updateEosOverlayInfo',
  'installEosOverlay',
  'removeEosOverlay',
  'enableEosOverlay',
  'disableEosOverlay',
  'isEosOverlayEnabled'
]

const SIDECAR_DIR = join(__dirname, '..')

// ── Describe 1: absence ────────────────────────────────────────────────────────────────────────
describe('the sidecar registers no EOS overlay channel -- all eight are native `legendary` channels', () => {
  it('the registration module is deleted and handlers.ts does not name it', () => {
    expect(existsSync(join(SIDECAR_DIR, 'eosOverlayFlowRegistration.ts'))).toBe(
      false
    )
    const handlers = readFileSync(join(SIDECAR_DIR, 'handlers.ts'), 'utf-8')
    expect(handlers).not.toContain('registerEosOverlayFlows')
    expect(handlers).not.toContain('eosOverlayFlowRegistration')
  })

  it('no sidecar source file names an EOS overlay channel in code (comment-stripped)', () => {
    const sources = readdirSync(SIDECAR_DIR).filter((f) => f.endsWith('.ts'))
    // Anti-vacuity: the scan reads the family, not an empty directory.
    expect(sources.length).toBeGreaterThan(10)
    for (const file of sources) {
      const stripped = stripSourceComments(
        readFileSync(join(SIDECAR_DIR, file), 'utf-8')
      )
      for (const channel of EOS_CHANNELS) {
        expect({ file, channel, named: stripped.includes(channel) }).toEqual({
          file,
          channel,
          named: false
        })
      }
    }
  })

  it('gate self-test (anti-vacuity): a comment-only mention of a channel is not detected, a registration is', () => {
    expect(
      stripSourceComments(
        '// enableEosOverlay is native\nconst a = 1'
      ).includes('enableEosOverlay')
    ).toBe(false)
    expect(
      stripSourceComments(
        "ipc.handle('enableEosOverlay', async () => 1)"
      ).includes('enableEosOverlay')
    ).toBe(true)
  })
})

// ── Describe 2: Fail-closed gate proof (Phase 35 plan 26, REQ-35-17, T-35-122) ─────────────────
describe("fail-closed gate — real remove()/enable() from eos_overlay.ts (bypasses this file's top-level mock)", () => {
  const { remove: realRemove, enable: realEnable } = jest.requireActual<
    typeof import('../../storeManagers/legendary/eos_overlay/eos_overlay')
  >('../../storeManagers/legendary/eos_overlay/eos_overlay')

  const overlayDeps = {
    libraryManagers: mockLibrary,
    paths: { appFolder: '/nonexistent/app', toolsPath: '/nonexistent/tools' }
  } as unknown as Parameters<typeof realRemove>[0]

  beforeEach(() => {
    mockRunRunnerCommand.mockClear()
    mockRunRunnerCommand.mockResolvedValue({ error: undefined })
  })

  describe('remove(confirmed)', () => {
    it.each([
      ['undefined', undefined],
      ['false', false],
      ["the string 'true'", 'true'],
      ['the number 1', 1],
      ['an object', { yes: true }],
      ['null', null]
    ])(
      'REQ-35-17/T-35-122 refuses and calls NO runner command when confirmed is %s',
      async (_label, value) => {
        const result = await realRemove(overlayDeps, value as never)

        expect(mockRunRunnerCommand).not.toHaveBeenCalled()
        expect(result).toBe(false)
      }
    )

    it('REQ-35-17/T-35-122 proceeds ONLY when confirmed is the literal true, and forwards the exact remove command', async () => {
      const result = await realRemove(overlayDeps, true)

      expect(mockRunRunnerCommand).toHaveBeenCalledTimes(1)
      expect(mockRunRunnerCommand).toHaveBeenCalledWith(
        { '-y': true, subcommand: 'eos-overlay', action: 'remove' },
        { abortId: '98bc04bc842e4906993fd6d6644ffb8d' }
      )
      expect(result).toBe(true)
    })
  })

  describe("enable(appName)'s not-installed branch", () => {
    it('REQ-35-17 unconditionally reports installNow: true with no dialog involved, when the overlay is not installed', async () => {
      // `isInstalled()` reads `existsSync(installedVersionPath())` — force it deterministically
      // false rather than relying on real filesystem state, so this test is not a false-pass on
      // a dev machine that happens to have the EOS overlay installed.
      const gracefulFs =
        jest.requireActual<typeof import('graceful-fs')>('graceful-fs')
      const existsSyncSpy = jest
        .spyOn(gracefulFs, 'existsSync')
        .mockReturnValue(false)

      try {
        const result = await realEnable(overlayDeps, 'some-app-name')
        expect(result).toEqual({ wasEnabled: false, installNow: true })
        expect(mockRunRunnerCommand).not.toHaveBeenCalled()
      } finally {
        existsSyncSpy.mockRestore()
      }
    })
  })
})
