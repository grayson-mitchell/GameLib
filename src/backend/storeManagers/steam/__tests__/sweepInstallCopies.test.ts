/**
 * 96.3-12 (STM-04): the body of the `steamRemoveAllCopies` handler. The sweep runs in Rust (`steambridge_remove_all_copies`,
 * held by the `remove_all_copies` goldens); what is proven here is the part only the TS does: refuse a payload that is not a
 * numeric app name before anything is read or sent, gather the facts, make the one Rust call with exactly those facts (the
 * bottle never among them), and turn every failure into the sweep's own words. The three fact readers are spied at their
 * module boundary (their own logic is covered by their suites); `requestRustInvoke` is scripted.
 */
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import * as logger from 'backend/logger'
import { RUST_STEAMBRIDGE_REMOVE_ALL_COPIES } from 'common/types/sidecarTransport'
import * as lifecycle from '../bridgeBottleLifecycle'
import { bridgeRemovalFacts } from '../bridgeBottleLifecycle'
import * as installRoot from '../library/installRoot'
import { isBridgeAuthoritativeForInstallState } from '../library/installRoot'
import * as rustSteamPoll from '../pollRust/rustSteamPoll'
import { pollRootsFor } from '../pollRust/rustSteamPoll'
import { sweepSteamInstallCopies } from '../sweepInstallCopies'

const ROOTS = {
  steamRoot: '/steam',
  bottleSteamappsRoot: '/bottle/steamapps',
  bridgeSteamappsRoot: null
}

const FACTS = {
  knownInstalls: [{ key: 'gog:1', path: '/Games/One' }],
  selfKey: 'steam:70',
  protectedRoots: ['/home/u'],
  protectedNames: ['GameLib']
}

function scripted(reply: unknown) {
  const calls: Array<{ channel: string; args: unknown[] }> = []
  const deps = {
    requestRustInvoke: (channel: string, args: unknown[]) => {
      calls.push({ channel, args })
      return reply instanceof Error
        ? Promise.reject(reply)
        : Promise.resolve(reply)
    }
  } as unknown as Parameters<typeof sweepSteamInstallCopies>[0] & RustInvokeDeps
  return { deps, calls }
}

describe('sweepSteamInstallCopies (96.3-12)', () => {
  let warn: jest.SpyInstance
  beforeEach(() => {
    warn = jest.spyOn(logger, 'logWarning').mockImplementation(() => undefined)
    jest.spyOn(rustSteamPoll, 'pollRootsFor').mockReturnValue(ROOTS)
    jest
      .spyOn(installRoot, 'isBridgeAuthoritativeForInstallState')
      .mockReturnValue(false)
    jest.spyOn(lifecycle, 'bridgeRemovalFacts').mockReturnValue(FACTS)
  })
  afterEach(() => {
    jest.restoreAllMocks()
  })

  it('sends the app name, the gathered removal facts and the native poll roots on one channel, and returns the tally', async () => {
    const { deps, calls } = scripted({ removed: 2, refused: 1 })
    await expect(sweepSteamInstallCopies(deps, '70')).resolves.toEqual({
      removed: 2,
      refused: 1
    })
    expect(calls).toEqual([
      {
        channel: RUST_STEAMBRIDGE_REMOVE_ALL_COPIES,
        args: [
          {
            appName: '70',
            removal: FACTS,
            observe: { roots: ROOTS, bridgeAuthoritative: false }
          }
        ]
      }
    ])
    expect(pollRootsFor).toHaveBeenCalledWith(deps, '70', 'native')
    expect(isBridgeAuthoritativeForInstallState).toHaveBeenCalledWith(
      deps,
      '70'
    )
    expect(bridgeRemovalFacts).toHaveBeenCalledWith(deps, '70')
  })

  it('carries bridgeAuthoritative as the reader answers it', async () => {
    jest.mocked(isBridgeAuthoritativeForInstallState).mockReturnValue(true)
    const { deps, calls } = scripted({ removed: 0, refused: 0 })
    await sweepSteamInstallCopies(deps, '70')
    const [{ observe }] = calls[0]?.args as [
      { observe: { bridgeAuthoritative: boolean } }
    ]
    expect(observe.bridgeAuthoritative).toBe(true)
  })

  it('never sends a bottle or any member beyond the three', async () => {
    const { deps, calls } = scripted({ removed: 0, refused: 0 })
    await sweepSteamInstallCopies(deps, '70')
    const [args] = calls[0]?.args as [Record<string, unknown>]
    expect(Object.keys(args).sort()).toEqual(['appName', 'observe', 'removal'])
    expect(Object.keys(args.removal as object).sort()).toEqual([
      'knownInstalls',
      'protectedNames',
      'protectedRoots',
      'selfKey'
    ])
  })

  it.each([
    ['a non-numeric name', '../70'],
    ['a name with a letter', '70a'],
    ['an empty name', ''],
    ['a padded name', ' 70'],
    ['a number', 70],
    ['an object', { appName: '70' }],
    ['null', null],
    ['undefined', undefined]
  ])(
    'answers invalid appId for %s before reading a fact or calling Rust',
    async (_label, appName) => {
      const { deps, calls } = scripted({ removed: 9, refused: 9 })
      await expect(sweepSteamInstallCopies(deps, appName)).resolves.toEqual({
        removed: 0,
        refused: 0,
        error: 'invalid appId'
      })
      expect(calls).toEqual([])
      expect(pollRootsFor).not.toHaveBeenCalled()
      expect(bridgeRemovalFacts).not.toHaveBeenCalled()
      expect(isBridgeAuthoritativeForInstallState).not.toHaveBeenCalled()
    }
  )

  it('sends the refusing facts when the removal facts cannot be read, so Rust refuses every copy', async () => {
    jest.mocked(bridgeRemovalFacts).mockImplementation(() => {
      throw new Error('/Users/someone/secret could not be read')
    })
    const { deps, calls } = scripted({ removed: 0, refused: 2 })
    await expect(sweepSteamInstallCopies(deps, '70')).resolves.toEqual({
      removed: 0,
      refused: 2
    })
    const [args] = calls[0]?.args as [{ removal: unknown }]
    expect(args.removal).toEqual({
      knownInstalls: null,
      selfKey: 'steam:70',
      protectedRoots: [],
      protectedNames: []
    })
    // The warning names a word, never the path in the message.
    for (const [line] of warn.mock.calls as unknown[][]) {
      expect(String(line)).not.toContain('/Users/')
    }
  })

  it('answers sweep failed, calling nothing, when the poll roots cannot be read', async () => {
    jest.mocked(pollRootsFor).mockImplementation(() => {
      throw new Error('bottle settings unreadable')
    })
    const { deps, calls } = scripted({ removed: 9, refused: 9 })
    await expect(sweepSteamInstallCopies(deps, '70')).resolves.toEqual({
      removed: 0,
      refused: 0,
      error: 'sweep failed'
    })
    expect(calls).toEqual([])
  })

  it.each([
    ['a sweep already running', new Error('steambridge_uninstall:busy')],
    ['the shell not ready', new Error('steambridge:not-ready')],
    ['a path-bearing rejection', new Error('/Users/someone/Games: nope')]
  ])('answers sweep failed when Rust rejects with %s', async (_l, error) => {
    const { deps } = scripted(error)
    await expect(sweepSteamInstallCopies(deps, '70')).resolves.toEqual({
      removed: 0,
      refused: 0,
      error: 'sweep failed'
    })
    for (const [line] of warn.mock.calls as unknown[][]) {
      expect(String(line)).not.toContain('/Users/')
    }
  })

  it.each([
    ['no tally', {}],
    ['a string count', { removed: '2', refused: 0 }],
    ['an unknown error word', { removed: 1, refused: 0, error: 'boom' }],
    ['null', null]
  ])('answers sweep failed for an unreadable reply: %s', async (_l, reply) => {
    const { deps } = scripted(reply)
    await expect(sweepSteamInstallCopies(deps, '70')).resolves.toEqual({
      removed: 0,
      refused: 0,
      error: 'sweep failed'
    })
  })

  it('passes the counts and the error word Rust answers for a failed closing observation', async () => {
    const { deps } = scripted({ removed: 2, refused: 0, error: 'sweep failed' })
    await expect(sweepSteamInstallCopies(deps, '70')).resolves.toEqual({
      removed: 2,
      refused: 0,
      error: 'sweep failed'
    })
  })
})
