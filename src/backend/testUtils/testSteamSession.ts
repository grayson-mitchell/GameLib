/**
 * A fresh, isolated Steam session cluster for consumer tests (D-66.3-13). Plain object, no jest
 * APIs. Two calls never share state. The factories are required lazily so importing this fake
 * does not pull the Steam chain into a suite that mocks one of those modules.
 */
import type { RustInvokeDeps } from '../host/rustInvokeDeps'
import type { SteamSessionServices } from '../services/types'

/**
 * The auth-trigger slot is a shim over the `steamsvc_note_*` channels. By default they answer `{}` (what Rust answers),
 * so a suite that does not care about the trigger sees none of it; pass `rustInvoke` to script or record the calls.
 */
const NOTE_ANSWERS_EMPTY: RustInvokeDeps = {
  requestRustInvoke: () => Promise.resolve({} as never)
}

export function createTestSteamSession(
  rustInvoke: RustInvokeDeps = NOTE_ANSWERS_EMPTY
): SteamSessionServices {
  /* eslint-disable @typescript-eslint/no-require-imports */
  const { createAuthTriggerShim } =
    require('../storeManagers/steam/session/authTriggerShim') as typeof import('../storeManagers/steam/session/authTriggerShim')
  const { createSteamLibraryState } =
    require('../storeManagers/steam/state') as typeof import('../storeManagers/steam/state')
  const { createSteamGameSessionState } =
    require('../storeManagers/steam/gameSessionState') as typeof import('../storeManagers/steam/gameSessionState')
  /* eslint-enable @typescript-eslint/no-require-imports */
  return {
    authTrigger: createAuthTriggerShim(rustInvoke),
    libraryState: createSteamLibraryState(),
    gameSession: createSteamGameSessionState()
  }
}
