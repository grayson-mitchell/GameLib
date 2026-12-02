/**
 * A fresh SteamSessionShim for consumer tests (D-66.3-16, P-01): the real shim over the given stores and a rustInvoke
 * that rejects unless the test supplies one (the Rust Steam services are the only engine). Pass `rustInvoke` to script
 * the `steamsvc_*` calls an acquire makes. Two calls never share a lease table.
 *
 * The shim module is required lazily so a suite that mocks it is not forced to load it.
 */
import type {
  SteamSessionShim,
  SteamSessionShimDeps
} from '../storeManagers/steam/session/sessionShim'

export type TestSteamUserOverrides = {
  stores: SteamSessionShimDeps['stores']
  rustInvoke?: SteamSessionShimDeps['rustInvoke']
}

function loadShim(): typeof import('../storeManagers/steam/session/sessionShim') {
  // eslint-disable-next-line @typescript-eslint/no-require-imports
  return require('../storeManagers/steam/session/sessionShim') as typeof import('../storeManagers/steam/session/sessionShim')
}

export function createTestSteamUser(
  overrides: TestSteamUserOverrides
): SteamSessionShim {
  return loadShim().createSteamSessionShim({
    stores: overrides.stores,
    rustInvoke: overrides.rustInvoke ?? {
      requestRustInvoke: () =>
        Promise.reject(new Error('rustInvoke is not wired in this test'))
    }
  })
}

/**
 * An inert SteamSessionShim for ManagerDeps bundles that never exercise the session: signed out, no
 * client, every acquire refused, nothing owed at shutdown. Plain object, no jest APIs, and the shim
 * module is not loaded. A suite that scripts the session builds its own with `createTestSteamUser` or
 * a jest-fn double.
 */
export function createInertTestSteamUser(
  overrides: Partial<Record<keyof SteamSessionShim, unknown>> = {}
): SteamSessionShim {
  const inert: Record<keyof SteamSessionShim, unknown> = {
    isLoggedIn: () => false,
    probeCredentialPresence: () => Promise.resolve('unknown'),
    getClient: () => null,
    getLogonFailure: () => null,
    acquireAuthenticated: () =>
      Promise.resolve({ ok: false, reason: 'client-not-ready' }),
    acquireOpenAuthenticated: () => Promise.resolve(null),
    getPersistedSteamId64: () => undefined,
    dropLeases: () => undefined,
    releaseForShutdown: () => Promise.resolve()
  }
  return { ...inert, ...overrides } as unknown as SteamSessionShim
}

/**
 * The inert SteamSessionShim with every member a jest.fn, defaulting to the inert behaviour, for suites
 * that script or assert on the session (`jest.mocked(steamUser.getClient).mockReturnValue(...)`).
 * Jest-only: import it from a test file, never from production code. Two calls share nothing.
 */
export function createMockSteamUser(
  overrides: Partial<Record<keyof SteamSessionShim, unknown>> = {}
): jest.Mocked<SteamSessionShim> {
  const inert = createInertTestSteamUser(overrides) as unknown as Record<
    string,
    (...args: unknown[]) => unknown
  >
  const mocked: Record<string, jest.Mock> = {}
  for (const name of Object.keys(inert)) {
    mocked[name] = jest.fn(inert[name])
  }
  return mocked as unknown as jest.Mocked<SteamSessionShim>
}
