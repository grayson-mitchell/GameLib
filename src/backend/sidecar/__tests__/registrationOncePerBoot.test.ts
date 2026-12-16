/**
 * D-66.4-01: the once-only registrations carry no module latch; single-run is owned by the
 * 'register-handlers' boot step. This pins that handlers.ts calls each of them exactly once, so
 * single-run cannot silently regress into a double registration (T-66.4-60).
 */
import { readFileSync } from 'fs'
import { join } from 'path'

import { assertAtOrAboveFloor } from '../../testUtils/censusFloor'
import {
  findIdentifiers,
  findTsRegistrations,
  walkStripped
} from '../../testUtils/infoPortGate'
import type { StrippedFile } from '../../testUtils/infoPortGate'
import { BACKEND_FILES_FLOOR } from '../../testUtils/portSliceGate'
import { stripSourceComments } from '../../testUtils/stripSourceComments'

const REGISTRATIONS = [
  'registerDevEpicCookieSweepFlow',
  'registerEngineWineResolvers',
  // Phase 94 Plan 22: the shortcuts registration is deleted; the `processShortcut` hotkey listener is the once-only
  // registration that moved (`appShellFlowRegistration.ts`), and handlers.ts calls it exactly once.
  'registerProcessShortcut',
  'registerStoreWriteHandlers',
  // 92.3 WR-14: the five Rust-frame listeners Phase 92.3 added. A second call double-registers the listener, so progress and
  // awaiting-user bus events would be emitted twice and the Steam lease drop run twice.
  'registerNileLibraryChangedListener',
  'registerNileProgressListener',
  'registerNileInstallAwaitingUserListener',
  'registerSteamLeaseDropListener',
  'registerSteamCredentialsMissingListener'
] as const

/** Names whose call-expression count in `source` is not exactly one. */
function callCountViolations(
  source: string,
  names: readonly string[]
): string[] {
  const stripped = stripSourceComments(source)
  return names.filter((name) => {
    const calls = stripped
      .split('\n')
      .filter((line) => !/^\s*import\b/.test(line))
      .join('\n')
      .match(new RegExp(`\\b${name}\\(`, 'g'))
    return (calls?.length ?? 0) !== 1
  })
}

describe('registrations are called once per boot (D-66.4-01)', () => {
  const handlersSource = readFileSync(
    join(__dirname, '..', 'handlers.ts'),
    'utf-8'
  )

  it('handlers.ts calls each latch-free registration exactly once', () => {
    expect(callCountViolations(handlersSource, REGISTRATIONS)).toEqual([])
  })

  it('reports a duplicated call', () => {
    const seeded = `${handlersSource}\nregisterStoreWriteHandlers({})\n`
    expect(callCountViolations(seeded, REGISTRATIONS)).toEqual([
      'registerStoreWriteHandlers'
    ])
  })

  it('reports a missing call', () => {
    expect(callCountViolations('', ['registerProcessShortcut'])).toEqual([
      'registerProcessShortcut'
    ])
  })
})

/**
 * 92.3 WR-14: one owner per sign-in frame, across the whole sidecar rather than file by file. The shell's sign-in owner consumes the GOG,
 * Amazon, Humble and Epic sign-in frames (92.3-14), so no non-test `src/backend` code may name those channels at all (a listener in any file,
 * literal or not, would be a second owner); the Steam frame's one TS listener, the lease drop, lives in `steam/session/signInFrames.ts`.
 */
describe('the sign-in frames have one owner across the sidecar (92.3-14)', () => {
  const SHELL_OWNED = [
    'gogSignInChanged',
    'nileSignInChanged',
    'humbleSignInChanged',
    'legendarySignInChanged'
  ] as const
  const STEAM_LISTENER =
    'src/backend/storeManagers/steam/session/signInFrames.ts'
  const backend = walkStripped(['src/backend'])

  it('the walk read the backend (anti-vacuity)', () => {
    assertAtOrAboveFloor(
      'registrationOncePerBoot src/backend walk',
      backend.count,
      BACKEND_FILES_FLOOR
    )
    expect(backend.files.some((f) => f.path === STEAM_LISTENER)).toBe(true)
  })

  it('no non-test backend code names a shell-owned sign-in channel', () => {
    expect(findIdentifiers(backend.files, SHELL_OWNED)).toEqual([])
  })

  it('steamSignInChanged is registered in signInFrames.ts and nowhere else', () => {
    expect(findTsRegistrations(backend.files, ['steamSignInChanged'])).toEqual([
      `${STEAM_LISTENER}: steamSignInChanged`
    ])
  })

  it('self-test: a planted listener in any file is found, literal or through a name', () => {
    const planted = (path: string, code: string): StrippedFile => ({
      path,
      raw: code,
      code
    })
    const files = [
      planted('src/backend/x/a.ts', "ipc.on('gogSignInChanged', listener)"),
      planted(
        'src/backend/x/b.ts',
        "const CH = 'humbleSignInChanged'\nipc.on(CH, l)"
      ),
      planted('src/backend/x/c.ts', "ipc.on(\n  'steamSignInChanged', l)")
    ]
    expect(findIdentifiers(files, SHELL_OWNED)).toEqual([
      'src/backend/x/a.ts: gogSignInChanged',
      'src/backend/x/b.ts: humbleSignInChanged'
    ])
    expect(findTsRegistrations(files, ['steamSignInChanged'])).toEqual([
      'src/backend/x/c.ts: steamSignInChanged'
    ])
  })
})
