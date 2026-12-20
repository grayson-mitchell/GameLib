/**
 * The Steam `credentialsMissing` flag oracle (98.3-14): the config file the TypeScript listener leaves, recorded for
 * the Rust flag store that replaces it. The recorder is `../harness.ts`.
 */
import {
  assertSteamCredentialsFlagManifest,
  expectEmptySteamCredentialsFlagCasesToFail,
  runSteamCredentialsFlagCase,
  type SteamCredentialsFlagCase
} from '../harness'
import { registerSteamCredentialsMissingListener } from 'backend/storeManagers/steam/session/signInFrames'

/** The count of goldens in this family; lowering the committed MANIFEST alone cannot weaken the guard. */
const CASE_FLOOR = 4

/** Synthetic account keys: they stand for everything else in the file, which a flag write must preserve. */
const OTHER_KEYS = {
  isLoggedIn: true,
  userData: { steamId: '76561190000000001', username: 'oracle-user' }
}

const CASES: SteamCredentialsFlagCase[] = [
  {
    id: 'true-on-absent',
    description: 'true sets the key and keeps the other keys',
    seed: OTHER_KEYS,
    credentialsMissing: true
  },
  {
    id: 'true-on-present',
    description: 'true over a latched flag leaves it latched',
    seed: { ...OTHER_KEYS, credentialsMissing: true },
    credentialsMissing: true
  },
  {
    id: 'false-on-present',
    description: 'false removes the key, it never stores false',
    seed: { ...OTHER_KEYS, credentialsMissing: true },
    credentialsMissing: false
  },
  {
    id: 'false-on-absent',
    description: 'false with no key leaves the file without it',
    seed: OTHER_KEYS,
    credentialsMissing: false
  }
]

describe('steam credentials flag oracle', () => {
  it.each(CASES)('$id: $description', (testCase) => {
    runSteamCredentialsFlagCase(
      registerSteamCredentialsMissingListener,
      testCase
    )
  })

  it('the manifest matches the case list', () => {
    assertSteamCredentialsFlagManifest(
      CASES.map((testCase) => testCase.id),
      CASE_FLOOR
    )
  })

  it('an empty case list fails the floor', () => {
    expectEmptySteamCredentialsFlagCasesToFail(CASE_FLOOR)
  })
})
