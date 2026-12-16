/**
 * The Amazon library and game transport shims (Phase 92.3, 92.3-07): `nilerust/libraryShims.ts`. The shape of each shim and the phase that
 * deletes it are pinned by `nileShimSchedule.test.ts`; this file pins the channel and the arguments that cross, that the arguments pass
 * the same zod tuples the sidecar checks before the frame is written, and that a rejection is the caller's (no TypeScript fallback).
 */
import { rustInvokeArgs } from 'common/types/ipc/rustInvoke'
import {
  RUST_NILE_CHANGE_INSTALL_PATH,
  RUST_NILE_CHANGE_VERSION_PINNED_STATUS,
  RUST_NILE_FORCE_UNINSTALL,
  RUST_NILE_IMPORT,
  RUST_NILE_INSTALL_INFO,
  RUST_NILE_INSTALL_STATE,
  RUST_NILE_LIBRARY_SNAPSHOT,
  RUST_NILE_LIST_UPDATES,
  RUST_NILE_MOVE_INSTALL,
  RUST_NILE_REFRESH,
  RUST_NILE_REFRESH_INSTALLED,
  RUST_NILE_REPAIR,
  RUST_NILE_STOP,
  RUST_NILE_STOP_GAME,
  RUST_NILE_UNINSTALL
} from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

import {
  nileChangeInstallPath,
  nileChangeVersionPinnedStatus,
  nileForceUninstall,
  nileImport,
  nileInstallInfo,
  nileInstallState,
  nileLibrarySnapshot,
  nileListUpdates,
  nileMoveInstall,
  nileRefresh,
  nileRefreshInstalled,
  nileRepair,
  nileStop,
  nileStopGame,
  nileUninstall
} from '../libraryShims'

function fakeTransport(answer: unknown): RustInvokeDeps & {
  calls: Array<[string, unknown[]]>
} {
  const calls: Array<[string, unknown[]]> = []
  return {
    calls,
    requestRustInvoke: ((channel: string, args: unknown[]) => {
      calls.push([channel, args])
      return answer instanceof Error
        ? Promise.reject(answer)
        : Promise.resolve(answer)
    }) as unknown as RustInvokeDeps['requestRustInvoke']
  }
}

const CENSUS = { protectedRoots: ['/e'] }

/** Every shim: its channel, the arguments it is called with, and the frame args it must send. */
const REQUEST_CASES: Array<{
  name: string
  channel: string
  call: (deps: RustInvokeDeps) => Promise<unknown>
  args: unknown[]
}> = [
  {
    name: 'nileLibrarySnapshot',
    channel: RUST_NILE_LIBRARY_SNAPSHOT,
    call: (d) => nileLibrarySnapshot(d),
    args: []
  },
  {
    name: 'nileChangeInstallPath',
    channel: RUST_NILE_CHANGE_INSTALL_PATH,
    call: (d) => nileChangeInstallPath(d, ['A', '/new']),
    args: ['A', '/new']
  },
  {
    name: 'nileChangeVersionPinnedStatus',
    channel: RUST_NILE_CHANGE_VERSION_PINNED_STATUS,
    call: (d) => nileChangeVersionPinnedStatus(d, ['A', true]),
    args: ['A', true]
  },
  {
    name: 'nileForceUninstall',
    channel: RUST_NILE_FORCE_UNINSTALL,
    call: (d) => nileForceUninstall(d, ['A']),
    args: ['A']
  },
  {
    name: 'nileImport',
    channel: RUST_NILE_IMPORT,
    call: (d) => nileImport(d, ['A', '/g/x']),
    args: ['A', '/g/x']
  },
  {
    name: 'nileInstallInfo',
    channel: RUST_NILE_INSTALL_INFO,
    call: (d) => nileInstallInfo(d, ['A']),
    args: ['A']
  },
  {
    name: 'nileInstallState',
    channel: RUST_NILE_INSTALL_STATE,
    call: (d) => nileInstallState(d, ['A', false]),
    args: ['A', false]
  },
  {
    name: 'nileListUpdates',
    channel: RUST_NILE_LIST_UPDATES,
    call: (d) => nileListUpdates(d),
    args: []
  },
  {
    name: 'nileMoveInstall',
    channel: RUST_NILE_MOVE_INSTALL,
    call: (d) => nileMoveInstall(d, ['A', '/new', CENSUS]),
    args: ['A', '/new', CENSUS]
  },
  {
    name: 'nileRefresh',
    channel: RUST_NILE_REFRESH,
    call: (d) => nileRefresh(d),
    args: []
  },
  {
    name: 'nileRefreshInstalled',
    channel: RUST_NILE_REFRESH_INSTALLED,
    call: (d) => nileRefreshInstalled(d),
    args: []
  },
  {
    name: 'nileRepair',
    channel: RUST_NILE_REPAIR,
    call: (d) => nileRepair(d, ['A']),
    args: ['A']
  },
  {
    name: 'nileStop',
    channel: RUST_NILE_STOP,
    call: (d) => nileStop(d, ['A']),
    args: ['A']
  },
  {
    name: 'nileStopGame',
    channel: RUST_NILE_STOP_GAME,
    call: (d) => nileStopGame(d, ['A', true]),
    args: ['A', true]
  },
  {
    name: 'nileUninstall',
    channel: RUST_NILE_UNINSTALL,
    call: (d) => nileUninstall(d, ['A']),
    args: ['A']
  }
]

describe('nile libraryShims', () => {
  it.each(REQUEST_CASES)(
    '$name sends one $channel call carrying exactly its arguments and answers what Rust did',
    async ({ channel, call, args }) => {
      const reply = { marker: channel }
      const deps = fakeTransport(reply)
      expect(await call(deps)).toBe(reply)
      expect(deps.calls).toEqual([[channel, args]])
    }
  )

  it.each(REQUEST_CASES)(
    '$name sends arguments that pass the channel schema',
    async ({ channel, call }) => {
      const deps = fakeTransport(null)
      await call(deps)
      const schema = rustInvokeArgs[channel as keyof typeof rustInvokeArgs]
      for (const [, args] of deps.calls)
        expect(() => schema.parse(args)).not.toThrow()
    }
  )

  it.each(REQUEST_CASES)(
    '$name rejects with what the transport rejected with, with no TypeScript fallback',
    async ({ channel, call }) => {
      const deps = fakeTransport(new Error(`${channel}:not-ready`))
      await expect(call(deps)).rejects.toThrow(`${channel}:not-ready`)
    }
  )

  it('nileMoveInstall passes the inputs object through untouched', async () => {
    const deps = fakeTransport(null)
    const inputs = { protectedRoots: ['/r'] }
    await nileMoveInstall(deps, ['A', '/new', inputs])
    expect(deps.calls[0]?.[1][2]).toBe(inputs)
  })

  it("the census is the shell's: a sidecar-sent knownInstalls or a stray key is refused, and so is a missing inputs object (92.3-13)", () => {
    expect(() =>
      rustInvokeArgs[RUST_NILE_MOVE_INSTALL].parse([
        'A',
        '/new',
        { protectedRoots: [] }
      ])
    ).not.toThrow()
    expect(() =>
      rustInvokeArgs[RUST_NILE_MOVE_INSTALL].parse([
        'A',
        '/new',
        { knownInstalls: null }
      ])
    ).toThrow()
    expect(() =>
      rustInvokeArgs[RUST_NILE_MOVE_INSTALL].parse([
        'A',
        '/new',
        { protectedRoots: [], extra: 1 }
      ])
    ).toThrow()
    expect(() =>
      rustInvokeArgs[RUST_NILE_MOVE_INSTALL].parse(['A', '/new'])
    ).toThrow()
  })

  it('every shim has its own channel: fifteen distinct wire names', () => {
    expect(new Set(REQUEST_CASES.map((c) => c.channel)).size).toBe(15)
  })

  it('the channel names are the wire names the crate answers', () => {
    expect(RUST_NILE_LIBRARY_SNAPSHOT).toBe('nile_library_snapshot')
    expect(RUST_NILE_REFRESH_INSTALLED).toBe('nile_refresh_installed')
    expect(RUST_NILE_STOP_GAME).toBe('nile_stop_game')
  })
})
