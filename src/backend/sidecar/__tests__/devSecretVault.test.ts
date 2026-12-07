/**
 * Unit tests for `devSecretVault.ts` (34.5 gap cycle 4 plan 36, Task 1) and its exclusive
 * wiring into `bootstrap.ts` (Task 2).
 *
 * This is the F-1 regression guard this module's own header promises: `safeStorage` under
 * Tauri silently persisted secrets in PLAINTEXT (finding F-1, closed by
 * `keyringTokenStore.ts`). This module is a DELIBERATE, narrow, opt-in
 * reintroduction of a plaintext store — every test below exists to prove its three guardrails
 * (env-exact-match opt-in, loud warnings that never leak a value, and packaged-build refusal)
 * hold, not merely that the vault "works".
 *
 * Every test hands the vault a `paths.temp` that is a disposable, per-test
 * `mkdtemp` directory (real `graceful-fs`, real filesystem — this project's established
 * black-box-over-mocking-fs precedent, `bootstrap.test.ts`'s own header) rather than the
 * developer's real `os.tmpdir()` shared across concurrent test runs.
 *
 * `../isPackagedSidecar` is mocked (Phase 35 plan 04 repointed this from
 * `../humbleFlowRegistration`, which now merely re-exports the symbol). The mock is a full
 * replacement, which is safe ONLY because that module has exactly one export. It was NOT safe
 * against `../humbleFlowRegistration`, and the reason is worth keeping: the second describe
 * block below (Task 2) drives the REAL `../bootstrap` `init`, whose `./handlers` import graph
 * calls the REAL `registerHumbleFlows()` at ITS OWN module scope (`handlers.ts:194`), so a
 * full-replacement mock of that module would leave the call undefined and throw the instant
 * `../bootstrap` — or anything importing it — is required. If this mock is ever pointed back at
 * a multi-export module, restore the `jest.requireActual(...)` spread with it.
 */

import { mkdtempSync, rmSync } from 'fs'
import { tmpdir } from 'os'
import { join } from 'path'

// ── logger — NOT `jest.mock()`'d at all (deliberately). `backend/logger` and `backend/config`
// have a real circular import (`config.ts` imports `logError`/`logInfo`/`LogPrefix` from
// `./logger`; `logger/index.ts` imports `GlobalConfig` from `backend/config`) — a
// `jest.mock('backend/logger', () => ({ ...jest.requireActual(...), ... }))` spread is fragile
// against that cycle: depending on which side of the cycle this file's larger import graph
// (Task 2's real `../bootstrap`) resolves FIRST, `jest.requireActual` can return the
// STILL-EVALUATING module's PARTIAL exports (its own `export { ... LogPrefix, RunnerToLogPrefixMap }`
// list runs at the very end of the file), silently spreading in an incomplete object. `jest.spyOn`
// on the REAL, already-fully-loaded module (mirrors `bootstrap.test.ts`'s own established
// `jest.spyOn(loggerModule, 'logInfo')` convention) sidesteps this: it mutates the ALREADY-real
// module's exports object in place after normal evaluation completed, never re-entering the
// cycle. `mockImplementation(() => {})` on top is required for TASK 1's tests specifically —
// they call `createDevSecretVault()` directly without ever calling `../bootstrap`'s `init`,
// so `heroicLogWriter` is never constructed and a REAL `logWarning`/`logError` call-through
// would throw (`sidecar-console-and-logger-are-invisible`, this project's own recorded gotcha).
// The real import lives in the "Imports (after mocks)" block below; only the spy handles are
// declared here. ─────────────────────────────────────────────────────────────────────────────
let mockLogInfo: jest.SpyInstance
let mockLogWarning: jest.SpyInstance
let mockLogError: jest.SpyInstance

// ── isPackagedSidecar mock — repointed by Phase 35 plan 04 from '../humbleFlowRegistration'
// to '../isPackagedSidecar', because that plan MOVED the function so app.isPackaged could
// become a third caller of one derivation rather than a second copy of it (T-35-11).
//
// A FULL replacement is correct here, unlike the requireActual-spread this previously needed:
// the reason for that spread was that '../humbleFlowRegistration' also exports the REAL
// registerHumbleFlows(), which the bootstrap-wiring describe block below drives through
// handlers.ts's module scope. '../isPackagedSidecar' exports this one function and nothing
// else, so replacing it wholesale strands nothing. humbleFlowRegistration re-exports the same
// symbol; because it re-exports from the module mocked here, the real registrar sees the
// scripted value too. ───────────────────────────────────────────────────────────────────────
const mockIsPackagedSidecar = jest.fn()
jest.mock('../isPackagedSidecar', () => ({
  isPackagedSidecar: () => mockIsPackagedSidecar()
}))

// ── graceful-fs — real implementation by default; `chmodSync` is individually overridable so
// one test can exercise the "file cannot be created with owner-only permissions" refusal path
// without touching real OS permission bits. Mirrors backend/__tests__/utils.test.ts's own
// `...jest.requireActual(...)` + selective-override convention. ────────────────────────────────
jest.mock('graceful-fs', () => ({
  ...jest.requireActual('graceful-fs'),
  chmodSync: jest.fn((...args: Parameters<typeof import('fs').chmodSync>) =>
    jest.requireActual('graceful-fs').chmodSync(...args)
  )
}))

// ── online_monitor — full-surface mock, identical to `bootstrap.test.ts`'s own block (needed
// ONLY by Task 2's bootstrap wiring describe block below, which drives the REAL `init`; see
// that file's header for why the real `initOnlineMonitor()` throws under the default 'electron'
// automock this project applies to every backend test file). ─────────────────────────────────

// ── Imports (after mocks) ────────────────────────────────────────────────────────────────────
import { statSync, readFileSync } from 'fs'
import { chmodSync as mockedChmodSync } from 'graceful-fs'
import * as loggerModule from 'backend/logger'
import { createDevSecretVault } from '../devSecretVault'
import * as devSecretVaultModule from '../devSecretVault'
import type * as keyringTokenStoreModule from '../keyringTokenStore'
import { bootFresh } from './helpers/sidecarHarness'

const ENV_VAR = 'GAMELIB_DEV_SECRET_VAULT'

describe('devSecretVault', () => {
  let savedEnvValue: string | undefined
  let vaultDir: string

  beforeEach(() => {
    savedEnvValue = process.env[ENV_VAR]
    delete process.env[ENV_VAR]

    vaultDir = mkdtempSync(join(tmpdir(), 'gamelib-dev-secret-vault-test-'))

    mockIsPackagedSidecar.mockReset()
    ;(mockedChmodSync as jest.Mock).mockImplementation(
      (...args: Parameters<typeof import('fs').chmodSync>) =>
        jest.requireActual('graceful-fs').chmodSync(...args)
    )

    // See the module-scope comment above `let mockLogInfo: jest.SpyInstance` for why this is a
    // real jest.spyOn(), not a jest.mock() factory. `mockImplementation(() => {})` suppresses
    // the real write path (Task 1's tests never call `../bootstrap`'s `init`, so
    // `heroicLogWriter` is never constructed) while still recording every call for the leak-scan
    // and receipt-line assertions below.
    mockLogInfo = jest
      .spyOn(loggerModule, 'logInfo')
      .mockImplementation(() => {})
    mockLogWarning = jest
      .spyOn(loggerModule, 'logWarning')
      .mockImplementation(() => {})
    mockLogError = jest
      .spyOn(loggerModule, 'logError')
      .mockImplementation(() => {})
  })

  afterEach(() => {
    if (savedEnvValue === undefined) {
      delete process.env[ENV_VAR]
    } else {
      process.env[ENV_VAR] = savedEnvValue
    }
    rmSync(vaultDir, { recursive: true, force: true })

    mockLogInfo.mockRestore()
    mockLogWarning.mockRestore()
    mockLogError.mockRestore()
  })

  // ── Guardrail (a): exact-'1' env opt-in ────────────────────────────────────────────────────

  it('unset: returns null and builds nothing (the F-1 regression guard)', () => {
    expect(createDevSecretVault({ temp: vaultDir })).toBeNull()
  })

  it.each(['0', 'false'])(
    "'%s' does not enable the vault (proves exact-'1' match, not truthiness)",
    (value) => {
      process.env[ENV_VAR] = value

      expect(createDevSecretVault({ temp: vaultDir })).toBeNull()
    }
  )

  // ── Guardrail (c): production-refused, fail-closed ─────────────────────────────────────────

  it('packaged build: refuses, builds nothing, and logs REFUSED', () => {
    process.env[ENV_VAR] = '1'
    mockIsPackagedSidecar.mockReturnValue(true)

    expect(createDevSecretVault({ temp: vaultDir })).toBeNull()
    expect(
      mockLogError.mock.calls.some(([message]) =>
        String(message).includes('[dev-secret-vault] REFUSED')
      )
    ).toBe(true)
  })

  it('isPackagedSidecar() throwing: refuses (fail-closed), builds nothing', () => {
    process.env[ENV_VAR] = '1'
    mockIsPackagedSidecar.mockImplementation(() => {
      throw new Error('build-kind detector exploded')
    })

    expect(createDevSecretVault({ temp: vaultDir })).toBeNull()
  })

  it('vault file cannot be created with owner-only permissions: refuses and logs REFUSED', () => {
    process.env[ENV_VAR] = '1'
    mockIsPackagedSidecar.mockReturnValue(false)
    ;(mockedChmodSync as jest.Mock).mockImplementation(() => {
      throw new Error('EPERM: operation not permitted, chmod')
    })

    expect(createDevSecretVault({ temp: vaultDir })).toBeNull()
    expect(
      mockLogError.mock.calls.some(([message]) =>
        String(message).includes('[dev-secret-vault] REFUSED')
      )
    ).toBe(true)
  })

  // ── Guardrail (b): loud, value-free logging + successful install ──────────────────────────

  it("'1' in a dev build: selects the vault file once, logs INSTALLED + PLAINTEXT, and holds no secret slot (94-30)", () => {
    process.env[ENV_VAR] = '1'
    mockIsPackagedSidecar.mockReturnValue(false)

    const vault = createDevSecretVault({ temp: vaultDir })
    if (!vault) throw new Error('expected the dev vault to be built')
    expect(vault).toEqual({
      path: join(vaultDir, 'gamelib-dev-secret-vault.json')
    })
    // The Humble slots are Rust's (`DevVaultHumbleSecretSource`); the sidecar's vault reads and writes nothing.
    expect(
      mockLogWarning.mock.calls.some(([message]) =>
        /\[dev-secret-vault\] (read|write) key=/.test(String(message))
      )
    ).toBe(false)

    const installedLine = mockLogWarning.mock.calls
      .map(([message]) => String(message))
      .find((message) => message.includes('[dev-secret-vault] INSTALLED'))
    expect(installedLine).toBeDefined()
    expect(installedLine).toContain('PLAINTEXT')
  })

  it('the vault file is created with mode 0o600', () => {
    process.env[ENV_VAR] = '1'
    mockIsPackagedSidecar.mockReturnValue(false)

    const vault = createDevSecretVault({ temp: vaultDir })
    if (!vault) throw new Error('expected the dev vault to be built')

    const vaultPath = join(vaultDir, 'gamelib-dev-secret-vault.json')
    const mode = statSync(vaultPath).mode & 0o777
    expect(mode).toBe(0o600)
  })

  // ── Import-time discipline: no file I/O before createDevSecretVault() is called ──────────

  it('performs no file I/O at module import — no vault file exists until createDevSecretVault() is called', () => {
    process.env[ENV_VAR] = '1'
    // No install call in this test. `../devSecretVault` was already imported at the top of
    // this file (before this test's own `beforeEach` made this fresh
    // `vaultDir`) — if the module performed any file I/O at import time, a file would already
    // sit at this path despite `createDevSecretVault()` never having been called here.
    const vaultPath = join(vaultDir, 'gamelib-dev-secret-vault.json')
    expect(() => readFileSync(vaultPath)).toThrow()
  })

  // ── Task 2: the exclusive branch in bootstrap.ts's init ─────────────────────────────────
  //
  // Drives the REAL `../bootstrap` `init` (nested inside this describe block so it inherits
  // the outer `beforeEach`'s fresh `vaultDir`/mock-reset setup, even though these
  // tests mock `createDevSecretVault` directly rather than driving it through a real env var).
  // `createDevSecretVault` itself is spied and forced to a fixed return value per test — Task 1
  // above already proves its OWN real behavior; this block proves only which arm `init` takes
  // given that return value, and that the branch is exclusive (never both, never neither).
  describe('bootstrap wiring — exclusive secret-store branch (Task 2)', () => {
    // D-08: one boot per case in a fresh registry. The spied modules are required from THAT
    // registry (a top-level import would be a stale instance after resetModules), the logger
    // spies are re-pointed at the fresh logger, then the boot happens exactly once.
    function freshRegistry() {
      jest.resetModules()
      /* eslint-disable @typescript-eslint/no-require-imports */
      const freshLogger = require('backend/logger') as typeof loggerModule
      const freshVault =
        require('../devSecretVault') as typeof devSecretVaultModule
      const freshKeyringTokenStore =
        require('../keyringTokenStore') as typeof keyringTokenStoreModule
      /* eslint-enable @typescript-eslint/no-require-imports */
      mockLogInfo = jest
        .spyOn(freshLogger, 'logInfo')
        .mockImplementation(() => {})
      mockLogWarning = jest
        .spyOn(freshLogger, 'logWarning')
        .mockImplementation(() => {})
      mockLogError = jest
        .spyOn(freshLogger, 'logError')
        .mockImplementation(() => {})
      return { freshVault, freshKeyringTokenStore }
    }

    it('vault disabled: emits the keyring receipt line and the sidecar builds no Humble services or secret store (94-30)', () => {
      const { freshVault } = freshRegistry()
      const createDevSecretVaultSpy = jest
        .spyOn(freshVault, 'createDevSecretVault')
        .mockReturnValue(null)

      try {
        const { services } = bootFresh({ reuseRegistry: true })

        // 94-30: the Humble services and the sidecar's keyring-backed Humble store are Rust's (D-18, D-23).
        expect('humble' in services).toBe(false)
        // 90-17: the Steam arm is gone, so the sidecar builds and configures no Steam token store.
        expect('tokenStore' in services).toBe(false)
        expect(
          mockLogInfo.mock.calls.some(
            ([message]) => message === '[bootstrap] secret stores: keyring'
          )
        ).toBe(true)
        expect(
          mockLogInfo.mock.calls.some(
            ([message]) => message === '[bootstrap] secret stores: dev-vault'
          )
        ).toBe(false)
      } finally {
        createDevSecretVaultSpy.mockRestore()
      }
    })

    it('vault enabled: emits the dev-vault receipt line and builds no secret store of its own', () => {
      const { freshVault } = freshRegistry()
      const createDevSecretVaultSpy = jest
        .spyOn(freshVault, 'createDevSecretVault')
        .mockReturnValue({
          path: join(vaultDir, 'gamelib-dev-secret-vault.json')
        })

      try {
        const { services } = bootFresh({ reuseRegistry: true })

        expect('humble' in services).toBe(false)
        expect('tokenStore' in services).toBe(false)
        expect(
          mockLogInfo.mock.calls.some(
            ([message]) => message === '[bootstrap] secret stores: dev-vault'
          )
        ).toBe(true)
        expect(
          mockLogInfo.mock.calls.some(
            ([message]) => message === '[bootstrap] secret stores: keyring'
          )
        ).toBe(false)
      } finally {
        createDevSecretVaultSpy.mockRestore()
      }
    })
  })
})
