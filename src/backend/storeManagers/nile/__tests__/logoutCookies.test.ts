/**
 * D-15 cookie-jar leak fix for Amazon (Nile) logout (Phase 40 plan 04, T-40-04-07/-08).
 *
 * See the GOG sibling of this file (`gog/__tests__/logoutCookies.test.ts`) for the full
 * rationale -- this file proves the identical five properties against `NileUser.logout(clearDeps)`:
 * credential cleanup runs first and unconditionally, `logout()` never rejects on a cookie-side
 * failure, the clear targets the sentinel no-window label one domain at a time, a zero
 * verified-delete count against a non-empty before-census warns, and off macOS no seam call is
 * attempted at all.
 *
 * Also proves this supersedes the prior `accept` disposition against this exact path
 * (T-34.5-37) -- see `runnerAuthFlowRegistration.ts`'s `logoutAmazon` handler comment.
 */

jest.mock('backend/logger', () => ({
  logDebug: jest.fn(),
  logInfo: jest.fn(),
  logError: jest.fn(),
  logWarning: jest.fn(),
  LogPrefix: { Nile: 'Nile' }
}))

const mockConfigStoreDelete = jest.fn<unknown, unknown[]>()
jest.mock('backend/storeManagers/nile/stores', () => ({
  configStore: {
    set: jest.fn(),
    get_nodefault: jest.fn(),
    delete: (...args: unknown[]) => mockConfigStoreDelete(...args)
  }
}))

const mockClearCache = jest.fn<unknown, unknown[]>()
jest.mock('backend/utils', () => ({
  clearCache: (...args: unknown[]) => mockClearCache(...args)
}))

jest.mock('backend/storeManagers/nile/constants', () => ({
  deriveNilePaths: () => ({
    nileUserData: '/tmp/gamelib-nile-logout-cookies-test/does-not-exist.json'
  })
}))

const mockRunRunnerCommand = jest.fn<Promise<unknown>, unknown[]>()

// See `epicLogoutDomains.test.ts`'s copy of this mock for why it must be a `defineProperty` and
// not an object-literal getter.
let mockIsMac = true
jest.mock('backend/constants/environment', () => {
  const actual = jest.requireActual<Record<string, unknown>>(
    'backend/constants/environment'
  )
  return Object.defineProperty({ ...actual }, 'isMac', {
    get: () => mockIsMac
  })
})

import { logWarning, logInfo } from 'backend/logger'
import { createTestSignInProbe } from 'backend/testUtils/testSignInProbe'
import { NileUser } from '../user'
import type { NileUserDeps } from '../user'
import type { ClearCacheDeps } from 'backend/utils'

// `clearCache` is mocked in this file, so only the nile config store is read.
const clearDeps = {
  get loginWindowSeam() {
    return seamSlot
  },
  signIn: createTestSignInProbe(),
  stores: {
    nile: jest.requireMock<Stores['nile']>('backend/storeManagers/nile/stores')
  },
  libraryManagers: {
    nile: {
      runRunnerCommand: (...args: unknown[]) => mockRunRunnerCommand(...args)
    }
  }
} as unknown as ClearCacheDeps & NileUserDeps
import {
  createLoginWindowSeamSlot,
  type LoginWindowSeam
} from '../../../login/loginWindowSeam'

// The boot's one login-window seam slot, per test file (66.3-17): the user modules read it through deps.
const seamSlot = createLoginWindowSeamSlot()
import type { Stores } from 'backend/services/types'

function makeMockSeam(
  overrides: Partial<LoginWindowSeam> = {}
): LoginWindowSeam & { clearCookies: jest.Mock; cookiesForDomain: jest.Mock } {
  return {
    open: jest.fn().mockResolvedValue('window-label-1'),
    cookies: jest.fn(),
    cookiesForDomain: jest.fn().mockResolvedValue({ total: 2, matched: [] }),
    takeEvents: jest.fn(),
    close: jest.fn().mockResolvedValue(true),
    clearCookies: jest.fn().mockResolvedValue(2),
    clearStorage: jest.fn(),
    ...overrides
  } as unknown as LoginWindowSeam & {
    clearCookies: jest.Mock
    cookiesForDomain: jest.Mock
  }
}

function allLoggedText(): string {
  const sinks = [logInfo, logWarning] as unknown as jest.Mock<
    unknown,
    unknown[]
  >[]
  return sinks
    .flatMap((sink) => sink.mock.calls)
    .map((call) => JSON.stringify(call))
    .join('\n')
}

beforeEach(() => {
  jest.clearAllMocks()
  mockIsMac = true
  seamSlot.install(null)
  mockRunRunnerCommand.mockResolvedValue({
    abort: false,
    stdout: '',
    stderr: ''
  })
})

afterEach(() => {
  seamSlot.install(null)
})

describe('NileUser.logout(clearDeps) credential cleanup runs first and unconditionally (D-15)', () => {
  it('clears credentials even when no login-window seam is installed at all', async () => {
    await expect(NileUser.logout(clearDeps)).resolves.toBeUndefined()

    expect(mockConfigStoreDelete).toHaveBeenCalledWith('userData')
    expect(mockClearCache).toHaveBeenCalledWith(clearDeps, 'nile', {
      keepInstalled: true
    })
  })

  it('clears credentials even when the cookie seam clearCookies() rejects', async () => {
    const seam = makeMockSeam({
      clearCookies: jest
        .fn()
        .mockRejectedValue(new Error('rust-side clear failed'))
    })
    seamSlot.install(seam)

    await expect(NileUser.logout(clearDeps)).resolves.toBeUndefined()

    expect(mockConfigStoreDelete).toHaveBeenCalledWith('userData')
    expect(mockClearCache).toHaveBeenCalledWith(clearDeps, 'nile', {
      keepInstalled: true
    })
  })

  it('never rejects -- a cookie-side failure must never surface as a rejected logout() promise', async () => {
    const seam = makeMockSeam({
      cookiesForDomain: jest.fn().mockRejectedValue(new Error('census failed')),
      clearCookies: jest.fn().mockRejectedValue(new Error('clear failed'))
    })
    seamSlot.install(seam)

    await expect(NileUser.logout(clearDeps)).resolves.toBeUndefined()
  })

  // INVERTED (Phase 40 CR-03): this test used to assert the opposite -- that
  // an abort skipped both credential cleanup and the cookie clear -- while
  // sitting inside a `describe` literally named "credential cleanup runs
  // first and unconditionally". It was a green test encoding the defect the
  // describe block's own name disclaimed. The flip is to match the spec and
  // the house pattern (`gog/user.ts` has no abort branch at all -- its
  // cleanup genuinely is unconditional), not a "fix" to prior behaviour. The
  // file header's claim at :5-6 ("credential cleanup runs first and
  // unconditionally") is TRUE as of this change and is deliberately left
  // byte-identical rather than edited.
  it('still clears credentials and still attempts the cookie clear when runRunnerCommand reports an abort', async () => {
    mockRunRunnerCommand.mockResolvedValue({
      abort: true,
      stdout: '',
      stderr: ''
    })
    const seam = makeMockSeam()
    seamSlot.install(seam)

    await expect(NileUser.logout(clearDeps)).resolves.toBeUndefined()

    expect(mockConfigStoreDelete).toHaveBeenCalledWith('userData')
    expect(mockClearCache).toHaveBeenCalledWith(clearDeps, 'nile', {
      keepInstalled: true
    })
    expect(seam.clearCookies).toHaveBeenCalled()
  })
})

describe('NileUser.logout(clearDeps) cookie clear (macOS)', () => {
  it('clears the Amazon apex domain against the sentinel no-window label, never a real window', async () => {
    const seam = makeMockSeam()
    seamSlot.install(seam)

    await NileUser.logout(clearDeps)

    expect(seam.clearCookies).toHaveBeenCalledTimes(1)
    expect(seam.clearCookies).toHaveBeenCalledWith(
      'amazon-cookie-clear-no-window',
      'amazon.com'
    )
    expect((seam as unknown as { open: jest.Mock }).open).not.toHaveBeenCalled()
  })

  it('consumes the verified-delete count and logs it per domain', async () => {
    const seam = makeMockSeam({
      clearCookies: jest.fn().mockResolvedValue(7)
    })
    seamSlot.install(seam)

    await NileUser.logout(clearDeps)

    expect(allLoggedText()).toContain('amazon.com')
    expect(allLoggedText()).toContain('7')
  })

  it('warns on a zero verified-delete count against a non-empty before-census', async () => {
    const seam = makeMockSeam({
      cookiesForDomain: jest.fn().mockResolvedValue({ total: 4, matched: [] }),
      clearCookies: jest.fn().mockResolvedValue(0)
    })
    seamSlot.install(seam)

    await NileUser.logout(clearDeps)

    expect(logWarning).toHaveBeenCalledWith(
      expect.stringContaining('amazon.com'),
      expect.anything()
    )
  })

  it('does NOT warn when a zero verified-delete count is against an EMPTY before-census', async () => {
    const seam = makeMockSeam({
      cookiesForDomain: jest.fn().mockResolvedValue({ total: 0, matched: [] }),
      clearCookies: jest.fn().mockResolvedValue(0)
    })
    seamSlot.install(seam)

    await NileUser.logout(clearDeps)

    expect(logWarning).not.toHaveBeenCalled()
  })
})

describe('NileUser.logout(clearDeps) cookie clear (off macOS)', () => {
  it('attempts no seam call at all -- no Tauri leg ships off macOS yet', async () => {
    mockIsMac = false
    const seam = makeMockSeam()
    seamSlot.install(seam)

    await NileUser.logout(clearDeps)

    expect(seam.clearCookies).not.toHaveBeenCalled()
    expect(seam.cookiesForDomain).not.toHaveBeenCalled()
    expect(mockConfigStoreDelete).toHaveBeenCalledWith('userData')
  })
})
