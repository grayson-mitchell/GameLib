/**
 * The GOG library and game transport shims (Phase 92.1, 92.1-03): `gogrust/libraryShims.ts`. The shape of each shim and the phase that
 * deletes it are pinned by `gogShimSchedule.test.ts`; this file pins the channel and the arguments that cross, that the arguments pass
 * the same zod tuples the sidecar checks before the frame is written, and that a rejection is the caller's (no TypeScript fallback).
 */
import { rustInvokeArgs } from 'common/types/ipc/rustInvoke'
import {
  RUST_GOG_APPLY_MAC_ARCH,
  RUST_GOG_CHANGE_PINNED_STATUS,
  RUST_GOG_CHECK_OFFLINE_INSTALLER,
  RUST_GOG_EXECUTABLE,
  RUST_GOG_EXTRA_INFO,
  RUST_GOG_FORCE_UNINSTALL,
  RUST_GOG_IMPORT,
  RUST_GOG_INSTALL_INFO,
  RUST_GOG_LAUNCH_OPTIONS,
  RUST_GOG_LIBRARY_SNAPSHOT,
  RUST_GOG_LIST_UPDATEABLE,
  RUST_GOG_MOVE_INSTALL,
  RUST_GOG_PRODUCT_API,
  RUST_GOG_REDIST_QUEUE_ELEMENT,
  RUST_GOG_REFRESH,
  RUST_GOG_REFRESH_INSTALLED,
  RUST_GOG_REPAIR,
  RUST_GOG_UNINSTALL
} from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

import {
  gogApplyMacArch,
  gogChangePinnedStatus,
  gogCheckOfflineInstaller,
  gogExecutable,
  gogExtraInfo,
  gogForceUninstall,
  gogImport,
  gogInstallInfo,
  gogLaunchOptions,
  gogLibrarySnapshot,
  gogListUpdateable,
  gogMoveInstall,
  gogProductApi,
  gogRedistQueueElement,
  gogRefresh,
  gogRefreshInstalled,
  gogRepair,
  gogUninstall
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

/** Every shim: its channel, the arguments it is called with, and the frame args it must send. */
const REQUEST_CASES: Array<{
  name: string
  channel: string
  call: (deps: RustInvokeDeps) => Promise<unknown>
  args: unknown[]
}> = [
  {
    name: 'gogUninstall',
    channel: RUST_GOG_UNINSTALL,
    call: (d) => gogUninstall(d, ['123', {}, { protectedRoots: ['/r'] }]),
    args: ['123', {}, { protectedRoots: ['/r'] }]
  },
  {
    name: 'gogLibrarySnapshot',
    channel: RUST_GOG_LIBRARY_SNAPSHOT,
    call: (d) => gogLibrarySnapshot(d),
    args: []
  },
  {
    name: 'gogInstallInfo',
    channel: RUST_GOG_INSTALL_INFO,
    call: (d) => gogInstallInfo(d, ['123', null, { branch: 'b' }]),
    args: ['123', null, { branch: 'b' }]
  },
  {
    name: 'gogListUpdateable',
    channel: RUST_GOG_LIST_UPDATEABLE,
    call: (d) => gogListUpdateable(d),
    args: []
  },
  {
    name: 'gogExtraInfo',
    channel: RUST_GOG_EXTRA_INFO,
    call: (d) => gogExtraInfo(d, ['123']),
    args: ['123']
  },
  {
    name: 'gogLaunchOptions',
    channel: RUST_GOG_LAUNCH_OPTIONS,
    call: (d) => gogLaunchOptions(d, ['123']),
    args: ['123']
  },
  {
    name: 'gogRefresh',
    channel: RUST_GOG_REFRESH,
    call: (d) => gogRefresh(d, [{ disableLogs: true }]),
    args: [{ disableLogs: true }]
  },
  {
    name: 'gogRefreshInstalled',
    channel: RUST_GOG_REFRESH_INSTALLED,
    call: (d) => gogRefreshInstalled(d),
    args: []
  },
  {
    name: 'gogApplyMacArch',
    channel: RUST_GOG_APPLY_MAC_ARCH,
    call: (d) => gogApplyMacArch(d, ['123', '64']),
    args: ['123', '64']
  },
  {
    name: 'gogChangePinnedStatus',
    channel: RUST_GOG_CHANGE_PINNED_STATUS,
    call: (d) => gogChangePinnedStatus(d, ['123', true]),
    args: ['123', true]
  },
  {
    name: 'gogExecutable',
    channel: RUST_GOG_EXECUTABLE,
    call: (d) => gogExecutable(d, ['123']),
    args: ['123']
  },
  {
    name: 'gogProductApi',
    channel: RUST_GOG_PRODUCT_API,
    call: (d) => gogProductApi(d, ['123', ['downloads']]),
    args: ['123', ['downloads']]
  },
  {
    name: 'gogCheckOfflineInstaller',
    channel: RUST_GOG_CHECK_OFFLINE_INSTALLER,
    call: (d) => gogCheckOfflineInstaller(d, ['123']),
    args: ['123']
  },
  {
    name: 'gogMoveInstall',
    channel: RUST_GOG_MOVE_INSTALL,
    call: (d) => gogMoveInstall(d, ['123', '/new', { protectedRoots: ['/r'] }]),
    args: ['123', '/new', { protectedRoots: ['/r'] }]
  },
  {
    name: 'gogRepair',
    channel: RUST_GOG_REPAIR,
    call: (d) => gogRepair(d, ['123']),
    args: ['123']
  },
  {
    name: 'gogImport',
    channel: RUST_GOG_IMPORT,
    call: (d) => gogImport(d, ['123', '/g/x']),
    args: ['123', '/g/x']
  },
  {
    name: 'gogForceUninstall',
    channel: RUST_GOG_FORCE_UNINSTALL,
    call: (d) => gogForceUninstall(d, ['123']),
    args: ['123']
  },
  {
    name: 'gogRedistQueueElement',
    channel: RUST_GOG_REDIST_QUEUE_ELEMENT,
    call: (d) =>
      gogRedistQueueElement(d, [
        { gameInfo: { app_name: 'gog-redist' }, queuedAppNames: ['1'] }
      ]),
    args: [{ gameInfo: { app_name: 'gog-redist' }, queuedAppNames: ['1'] }]
  }
]

describe('gog libraryShims', () => {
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

  it("the census is the shell's: a sidecar-sent census or a stray removal key is refused (92.3-13)", () => {
    expect(() =>
      rustInvokeArgs[RUST_GOG_UNINSTALL].parse([
        '123',
        {},
        { knownInstalls: null }
      ])
    ).toThrow()
    expect(() =>
      rustInvokeArgs[RUST_GOG_UNINSTALL].parse(['123', {}, { extra: 1 }])
    ).toThrow()
    expect(() =>
      rustInvokeArgs[RUST_GOG_UNINSTALL].parse(['123', {}, {}])
    ).not.toThrow()
    expect(() =>
      rustInvokeArgs[RUST_GOG_UNINSTALL].parse(['123', {}])
    ).toThrow()
    expect(() => rustInvokeArgs[RUST_GOG_UNINSTALL].parse(['123'])).toThrow()
  })

  it('the schemas refuse a mac verdict outside 32 and 64 and a stray refresh key', () => {
    expect(() =>
      rustInvokeArgs[RUST_GOG_APPLY_MAC_ARCH].parse(['1', '128'])
    ).toThrow()
    expect(() =>
      rustInvokeArgs[RUST_GOG_REFRESH].parse([{ disableLogs: true, x: 1 }])
    ).toThrow()
  })

  it('a refresh with no request and a left-out install-info middle argument reach the channel unchanged', async () => {
    const deps = fakeTransport(null)
    await gogRefresh(deps, [])
    await gogInstallInfo(deps, ['123', null, null])
    expect(deps.calls).toEqual([
      [RUST_GOG_REFRESH, []],
      [RUST_GOG_INSTALL_INFO, ['123', null, null]]
    ])
  })

  it('the channel names are the wire names the crate answers', () => {
    expect(RUST_GOG_UNINSTALL).toBe('gog_uninstall')
    expect(RUST_GOG_REFRESH_INSTALLED).toBe('gog_refresh_installed')
    expect(RUST_GOG_LIBRARY_SNAPSHOT).toBe('gog_library_snapshot')
  })
})
