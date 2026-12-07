/**
 * A fresh anonymous PICS source fake for consumer tests (D-66.3-14, 90-17). `get` resolves null (no CM
 * connection) until a test scripts it; a test that asserts on it passes its own member. Plain object,
 * no jest APIs.
 */
import type { AnonymousPicsSource } from '../storeManagers/steam/session/anonPics'

export function createTestAnonymousClient(
  overrides: Partial<AnonymousPicsSource> = {}
): AnonymousPicsSource {
  return {
    get: overrides.get ?? (() => Promise.resolve(null))
  }
}
