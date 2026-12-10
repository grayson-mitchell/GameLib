/**
 * The Epic library transport shims (Phase 91.2, 91.2-11, D-42 wave G): `legendaryrust/libraryShims.ts`. The shape of each shim and
 * the phase that deletes it are pinned by `legendaryShimSchedule.test.ts`; this file pins the channel and the arguments that
 * cross, that the arguments pass the same zod tuples the sidecar checks before the frame is written, and that a rejection is the
 * caller's (no TypeScript fallback).
 */
import { rustInvokeArgs } from 'common/types/ipc/rustInvoke'
import {
  RUST_LEGENDARY_APPLY_MAC_ARCH,
  RUST_LEGENDARY_CHANGE_INSTALL_PATH,
  RUST_LEGENDARY_EXTRA_INFO,
  RUST_LEGENDARY_FORCE_UNINSTALL,
  RUST_LEGENDARY_GAME_INFO,
  RUST_LEGENDARY_GET_INSTALL_INFO,
  RUST_LEGENDARY_IMPORT,
  RUST_LEGENDARY_LAUNCH_OPTIONS,
  RUST_LEGENDARY_LIST_UPDATEABLE,
  RUST_LEGENDARY_MOVE_INSTALL,
  RUST_LEGENDARY_REFRESH,
  RUST_LEGENDARY_REFRESH_INSTALLED,
  RUST_LEGENDARY_REPAIR,
  RUST_LEGENDARY_SYNC_SAVES,
  RUST_LEGENDARY_UNINSTALL
} from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

import {
  legendaryApplyMacArch,
  legendaryChangeInstallPath,
  legendaryExtraInfo,
  legendaryForceUninstall,
  legendaryGameInfo,
  legendaryGetInstallInfo,
  legendaryImport,
  legendaryLaunchOptions,
  legendaryListUpdateable,
  legendaryMoveInstall,
  legendaryRefresh,
  legendaryRefreshInstalled,
  legendaryRepair,
  legendarySyncSaves,
  legendaryUninstall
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

const app = { appName: 'Fortnite' }

/** Every shim: its channel, the arguments it is called with, and the frame args it must send. */
const REQUEST_CASES: Array<{
  name: string
  channel: string
  call: (deps: RustInvokeDeps) => Promise<unknown>
  args: unknown[]
}> = [
  {
    name: 'legendaryUninstall',
    channel: RUST_LEGENDARY_UNINSTALL,
    call: (d) => legendaryUninstall(d, app),
    args: [app]
  },
  {
    name: 'legendaryForceUninstall',
    channel: RUST_LEGENDARY_FORCE_UNINSTALL,
    call: (d) => legendaryForceUninstall(d, app),
    args: [app]
  },
  {
    name: 'legendaryRepair',
    channel: RUST_LEGENDARY_REPAIR,
    call: (d) => legendaryRepair(d, app),
    args: [app]
  },
  {
    name: 'legendaryImport',
    channel: RUST_LEGENDARY_IMPORT,
    call: (d) =>
      legendaryImport(d, {
        ...app,
        folderPath: '/games/f',
        platform: 'Windows'
      }),
    args: [{ ...app, folderPath: '/games/f', platform: 'Windows' }]
  },
  {
    name: 'legendaryMoveInstall',
    channel: RUST_LEGENDARY_MOVE_INSTALL,
    call: (d) =>
      legendaryMoveInstall(d, {
        ...app,
        newInstallPath: '/new',
        knownInstalls: [{ key: 'gog:1', path: '/g/one' }]
      }),
    args: [
      {
        ...app,
        newInstallPath: '/new',
        knownInstalls: [{ key: 'gog:1', path: '/g/one' }]
      }
    ]
  },
  {
    name: 'legendarySyncSaves',
    channel: RUST_LEGENDARY_SYNC_SAVES,
    call: (d) =>
      legendarySyncSaves(d, { ...app, arg: '--force-upload', path: '/s' }),
    args: [{ ...app, arg: '--force-upload', path: '/s' }]
  },
  {
    name: 'legendaryChangeInstallPath',
    channel: RUST_LEGENDARY_CHANGE_INSTALL_PATH,
    call: (d) => legendaryChangeInstallPath(d, { ...app, newPath: '/n/F' }),
    args: [{ ...app, newPath: '/n/F' }]
  },
  {
    name: 'legendaryGetInstallInfo',
    channel: RUST_LEGENDARY_GET_INSTALL_INFO,
    call: (d) => legendaryGetInstallInfo(d, { ...app, installPlatform: 'Mac' }),
    args: [{ ...app, installPlatform: 'Mac' }]
  },
  {
    name: 'legendaryListUpdateable',
    channel: RUST_LEGENDARY_LIST_UPDATEABLE,
    call: (d) => legendaryListUpdateable(d),
    args: []
  },
  {
    name: 'legendaryLaunchOptions',
    channel: RUST_LEGENDARY_LAUNCH_OPTIONS,
    call: (d) => legendaryLaunchOptions(d, app),
    args: [app]
  },
  {
    name: 'legendaryExtraInfo',
    channel: RUST_LEGENDARY_EXTRA_INFO,
    call: (d) => legendaryExtraInfo(d, app),
    args: [app]
  },
  {
    name: 'legendaryGameInfo',
    channel: RUST_LEGENDARY_GAME_INFO,
    call: (d) => legendaryGameInfo(d, { ...app, forceReload: true }),
    args: [{ ...app, forceReload: true }]
  },
  {
    name: 'legendaryRefresh',
    channel: RUST_LEGENDARY_REFRESH,
    call: (d) => legendaryRefresh(d),
    args: []
  },
  {
    name: 'legendaryRefreshInstalled',
    channel: RUST_LEGENDARY_REFRESH_INSTALLED,
    call: (d) => legendaryRefreshInstalled(d),
    args: []
  },
  {
    name: 'legendaryApplyMacArch',
    channel: RUST_LEGENDARY_APPLY_MAC_ARCH,
    call: (d) => legendaryApplyMacArch(d, { ...app, verdict: '32' }),
    args: [{ ...app, verdict: '32' }]
  }
]

describe('libraryShims', () => {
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

  it('the channel names are the wire names the crate answers', () => {
    expect(RUST_LEGENDARY_UNINSTALL).toBe('legendary_uninstall')
    expect(RUST_LEGENDARY_REFRESH_INSTALLED).toBe('legendary_refresh_installed')
    expect(RUST_LEGENDARY_APPLY_MAC_ARCH).toBe('legendary_apply_mac_arch')
  })

  it('the schemas refuse a stray key and a platform the crate would refuse', () => {
    expect(() =>
      rustInvokeArgs[RUST_LEGENDARY_UNINSTALL].parse([{ ...app, extra: 1 }])
    ).toThrow()
    expect(() =>
      rustInvokeArgs[RUST_LEGENDARY_IMPORT].parse([
        { ...app, folderPath: '/g', platform: 'linux' }
      ])
    ).toThrow()
    expect(() =>
      rustInvokeArgs[RUST_LEGENDARY_SYNC_SAVES].parse([
        { ...app, arg: '--rm-rf', path: '/s' }
      ])
    ).toThrow()
  })
})
