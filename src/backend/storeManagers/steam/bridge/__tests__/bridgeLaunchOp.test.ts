/**
 * The bridge launch op's payload builder (96.2-15, D-06, Q1): one pure function turns the parts the TypeScript head
 * prepared into the `steambridge_launch` payload. These cases prove it against the wire: every payload is parsed by the
 * channel's strict tuple, and the plain bridge arm goes on through the launch shim to the transport unchanged.
 */
import type { GameSettings } from 'common/types'
import { rustInvokeArgs } from 'common/types/ipc/rustInvoke'
import { RUST_STEAMBRIDGE_LAUNCH } from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import { steambridgeLaunch } from '../../session/bridgeShims'
import {
  buildBridgeLaunchOpInput,
  type BridgeLaunchOpParts
} from '../bridgeLaunchOp'

const SETTINGS = {
  wineVersion: { bin: '/cx/bin/wine', name: 'CrossOver', type: 'crossover' },
  enviromentOptions: [{ key: 'WINEDEBUG', value: '-all' }],
  wineCrossoverBottle: 'GameLibSteamBridge-206060'
} as unknown as GameSettings

/** The plain bridge arm of Portal 2's appId, as the head holds it before it calls the op. */
function bridgeParts(
  over: Partial<BridgeLaunchOpParts> = {}
): BridgeLaunchOpParts {
  return {
    appId: '206060',
    offline: false,
    title: 'Fixture Game',
    exePath: '/bottle/drive_c/Game/Fixture.exe',
    installRoot: '/bottle/drive_c/Game',
    helper: {
      shimPaths: [
        '/bottle/drive_c/Game/steam_api.dll',
        '/bottle/drive_c/Game/bin/steam_api.dll'
      ],
      fixLines: ['fix.wgl.hideExtensions=WGL_ARB_create_context*'],
      interfaceVersions: {
        SteamUser: 'SteamUser023',
        SteamFriends: 'SteamFriends017',
        SteamApps: 'STEAMAPPS_INTERFACE_VERSION008'
      }
    },
    settings: SETTINGS,
    redistSettings: SETTINGS,
    commandParts: ['/bottle/drive_c/Game/Fixture.exe', '-windowed'],
    startFolder: '/bottle/drive_c/Game',
    facts: {
      protectedNames: ['GameLibSteam'],
      drmRunnerBinDir: null,
      registeredWineserverBin: null,
      hintWineBins: ['/cx/bin/wineserver']
    },
    ...over
  }
}

/** Freezes the parts all the way down, so a builder that writes to them throws instead of passing quietly. */
function deepFreeze<T>(value: T): T {
  if (typeof value === 'object' && value !== null) {
    Object.values(value).forEach(deepFreeze)
    Object.freeze(value)
  }
  return value
}

/** The strict tuple's verdict on a payload, with what it returned so a stripped member shows. */
function parsedByTuple(payload: unknown) {
  return rustInvokeArgs[RUST_STEAMBRIDGE_LAUNCH].safeParse([payload])
}

describe('buildBridgeLaunchOpInput: the plain bridge arm (96.2-15 tracer)', () => {
  it('answers the LaunchInput shape with every arm flag false, and the strict tuple accepts it unchanged', () => {
    const payload = buildBridgeLaunchOpInput(bridgeParts())
    expect(payload).toEqual({
      appId: '206060',
      offline: false,
      title: 'Fixture Game',
      exePath: '/bottle/drive_c/Game/Fixture.exe',
      installRoot: '/bottle/drive_c/Game',
      helper: {
        shimPaths: [
          '/bottle/drive_c/Game/steam_api.dll',
          '/bottle/drive_c/Game/bin/steam_api.dll'
        ],
        fixLines: ['fix.wgl.hideExtensions=WGL_ARB_create_context*'],
        interfaceVersions: [
          { family: 'SteamUser', version: 'SteamUser023' },
          { family: 'SteamFriends', version: 'SteamFriends017' },
          { family: 'SteamApps', version: 'STEAMAPPS_INTERFACE_VERSION008' }
        ]
      },
      settings: SETTINGS,
      redistSettings: SETTINGS,
      commandParts: ['/bottle/drive_c/Game/Fixture.exe', '-windowed'],
      startFolder: '/bottle/drive_c/Game',
      facts: {
        protectedNames: ['GameLibSteam'],
        drmRunnerBinDir: null,
        registeredWineserverBin: null,
        hintWineBins: ['/cx/bin/wineserver']
      },
      arms: { withoutSteam: false, drm: false, overlay: false },
      wineLog: null,
      overlayShimLines: []
    })
    const parsed = parsedByTuple(payload)
    expect(parsed.success).toBe(true)
    // Strict means nothing is stripped either: what the tuple returns is what the builder built.
    expect(parsed.data).toEqual([payload])
  })

  it('goes through steambridgeLaunch to the transport as the one RUST_STEAMBRIDGE_LAUNCH call, unchanged', async () => {
    const calls: Array<{ channel: string; args: unknown[] }> = []
    const rust = {
      requestRustInvoke: (channel: string, args: unknown[]) => {
        calls.push({ channel, args })
        return Promise.resolve({ started: true, generation: 1 })
      }
    } as unknown as RustInvokeDeps
    const payload = buildBridgeLaunchOpInput(bridgeParts())

    const reply = await steambridgeLaunch(rust, payload)

    expect(reply).toEqual({ started: true, generation: 1 })
    expect(calls).toEqual([
      { channel: RUST_STEAMBRIDGE_LAUNCH, args: [payload] }
    ])
  })

  it('lists interface versions in the insertion order of the head collection', () => {
    const payload = buildBridgeLaunchOpInput(
      bridgeParts({
        helper: {
          shimPaths: [],
          fixLines: [],
          interfaceVersions: { Zeta: 'Z1', Alpha: 'A1', Mid: 'M1' }
        }
      })
    )
    expect(payload.helper?.interfaceVersions.map((v) => v.family)).toEqual([
      'Zeta',
      'Alpha',
      'Mid'
    ])
  })

  it('is pure: the same parts give a deep-equal payload twice, and the parts are not mutated', () => {
    const parts = deepFreeze(bridgeParts())
    const before = JSON.stringify(parts)

    const first = buildBridgeLaunchOpInput(parts)
    const second = buildBridgeLaunchOpInput(parts)

    expect(first).toEqual(second)
    expect(JSON.stringify(parts)).toBe(before)
  })

  it('does not alias the parts lists: a later change to the payload leaves the parts alone', () => {
    const parts = bridgeParts()
    const payload = buildBridgeLaunchOpInput(parts)

    payload.commandParts.push('-extra')
    payload.facts.protectedNames.push('Other')
    payload.helper?.shimPaths.push('/x')

    expect(parts.commandParts).toEqual([
      '/bottle/drive_c/Game/Fixture.exe',
      '-windowed'
    ])
    expect(parts.facts.protectedNames).toEqual(['GameLibSteam'])
    expect(parts.helper?.shimPaths).toHaveLength(2)
  })
})
