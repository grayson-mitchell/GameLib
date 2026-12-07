/**
 * The bridge arm of the "Launch without Steam" verdict and its v4 cache record, moved with the bridge cases of
 * `directLaunchVerdict.test.ts` when 90.2-25 deleted `directLaunch/` (the Mac-native arm is Rust's, 90.2-12, replayed by
 * `gamelib-steamlaunch`'s `golden_direct_launch`). The quote-aware argument split is pinned through the launch plan.
 */
import {
  getBridgeDirectLaunchVerdict,
  toView,
  type BridgeDirectLaunchInput,
  type DirectLaunchBridgeProbes,
  type DirectLaunchDeps
} from '../directLaunchVerdictCore'

function makeProbes(over: Partial<DirectLaunchBridgeProbes> = {}): {
  [K in keyof DirectLaunchBridgeProbes]: jest.Mock
} {
  const base = {
    knownFixCeg: jest.fn(() => false),
    readLaunchEntry: jest.fn(() =>
      Promise.resolve({ executable: 'g.exe', arguments: '-windowed' })
    ),
    resolveBridgeExe: jest.fn(() => Promise.resolve('/b/Game.exe')),
    peDrm: jest.fn(() => Promise.resolve('none')),
    peImports: jest.fn(() => Promise.resolve('none')),
    peSteamApiDlls: jest.fn(() => Promise.resolve(0))
  }
  return { ...base, ...over } as never
}

function makeDeps(probes: DirectLaunchBridgeProbes): DirectLaunchDeps & {
  map: Map<string, unknown>
} {
  const map = new Map<string, unknown>()
  return {
    map,
    store: { get: (k) => map.get(k), set: (k, v) => void map.set(k, v) },
    probes,
    now: () => 1
  }
}

const bridgeInput: BridgeDirectLaunchInput = {
  appId: '10',
  host: 'darwin',
  kind: 'bridge',
  installPath: '/inst',
  buildid: '100'
}

describe('gating', () => {
  test.each(['win32', 'linux'] as const)(
    '%s host does not apply and runs no probe',
    async (host) => {
      const probes = makeProbes()
      expect(
        await getBridgeDirectLaunchVerdict(makeDeps(probes), {
          ...bridgeInput,
          host
        })
      ).toEqual({ applies: false, reason: 'host-unsupported' })
      expect(probes.knownFixCeg).not.toHaveBeenCalled()
    }
  )

  test('no install path does not apply', async () => {
    expect(
      await getBridgeDirectLaunchVerdict(makeDeps(makeProbes()), {
        ...bridgeInput,
        installPath: undefined
      })
    ).toEqual({ applies: false, reason: 'not-installed' })
  })
})

describe('bridge', () => {
  const entry = { executable: 'g.exe', arguments: '-path "My Dir" -x' }
  test('applies with args from the windows entry', async () => {
    const probes = makeProbes({
      readLaunchEntry: jest.fn(() => Promise.resolve(entry))
    })
    expect(
      await getBridgeDirectLaunchVerdict(makeDeps(probes), bridgeInput)
    ).toEqual({
      applies: true,
      kind: 'bridge',
      warning: 'none',
      launch: { args: ['-path', 'My Dir', '-x'] }
    })
    expect(probes.readLaunchEntry).toHaveBeenCalledWith('windows')
  })

  test.each([
    ['', []],
    ['-windowed -w 1280', ['-windowed', '-w', '1280']],
    ['-path "My Dir" -x', ['-path', 'My Dir', '-x']]
  ])('the launch arguments %j split quote-aware', async (raw, expected) => {
    const probes = makeProbes({
      readLaunchEntry: jest.fn(() =>
        Promise.resolve({ executable: 'g.exe', arguments: raw })
      )
    })
    const v = await getBridgeDirectLaunchVerdict(makeDeps(probes), bridgeInput)
    expect(v).toMatchObject({ applies: true, launch: { args: expected } })
  })

  test.each([
    ['steamstub', { peDrm: () => Promise.resolve('steamstub') }],
    ['ceg markers', { peDrm: () => Promise.resolve('ceg') }],
    ['known fix', { knownFixCeg: () => true }],
    [
      'drm before steam-api',
      {
        peDrm: () => Promise.resolve('steamstub'),
        peImports: () => Promise.resolve('steam-api')
      }
    ]
  ])('%s does not apply', async (_n, over) => {
    const v = await getBridgeDirectLaunchVerdict(
      makeDeps(makeProbes(over as Partial<DirectLaunchBridgeProbes>)),
      bridgeInput
    )
    expect(v).toEqual({ applies: false, reason: 'steam-drm' })
  })

  test.each([
    ['import', { peImports: () => Promise.resolve('steam-api') }, 'steam-api'],
    [
      'runtime dll or shim',
      { peSteamApiDlls: () => Promise.resolve(1) },
      'steam-api'
    ],
    [
      'import scan error',
      { peImports: () => Promise.resolve('error') },
      'unknown'
    ],
    ['drm unreadable', { peDrm: () => Promise.resolve(undefined) }, 'unknown'],
    [
      'exe unresolved',
      { resolveBridgeExe: () => Promise.resolve(undefined) },
      'unknown'
    ]
  ])('%s applies with a warning', async (_n, over, warning) => {
    const v = await getBridgeDirectLaunchVerdict(
      makeDeps(makeProbes(over as Partial<DirectLaunchBridgeProbes>)),
      bridgeInput
    )
    expect(v).toMatchObject({
      applies: true,
      kind: 'bridge',
      warning,
      launch: { args: ['-windowed'] }
    })
  })

  test('a throwing probe is unknown, never thrown', async () => {
    const boom = makeProbes({
      peDrm: jest.fn(() => Promise.reject(new Error('boom')))
    })
    expect(
      await getBridgeDirectLaunchVerdict(makeDeps(boom), bridgeInput)
    ).toMatchObject({ applies: true, warning: 'unknown' })
  })
})

describe('cache', () => {
  test('hit skips the probes', async () => {
    const probes = makeProbes()
    const d = makeDeps(probes)
    await getBridgeDirectLaunchVerdict(d, bridgeInput)
    const calls = probes.peImports.mock.calls.length
    const again = await getBridgeDirectLaunchVerdict(d, bridgeInput)
    expect(again.applies).toBe(true)
    expect(probes.peImports.mock.calls.length).toBe(calls)
  })

  test.each([
    ['buildid', { buildid: '101' }],
    ['installPath', { installPath: '/other' }]
  ])('%s change recomputes and re-stores', async (_n, change) => {
    const probes = makeProbes()
    const d = makeDeps(probes)
    await getBridgeDirectLaunchVerdict(d, bridgeInput)
    const before = probes.knownFixCeg.mock.calls.length
    await getBridgeDirectLaunchVerdict(d, { ...bridgeInput, ...change })
    expect(probes.knownFixCeg.mock.calls.length).toBeGreaterThan(before)
    const stored = d.map.get('10') as Record<string, unknown>
    expect(stored.v).toBe(4)
    expect(stored.buildid).toBe(
      (change as { buildid?: string }).buildid ?? '100'
    )
  })

  test('empty buildid computes but does not store', async () => {
    const d = makeDeps(makeProbes())
    const v = await getBridgeDirectLaunchVerdict(d, {
      ...bridgeInput,
      buildid: ''
    })
    expect(v.applies).toBe(true)
    expect(d.map.size).toBe(0)
  })

  test('unknown verdict is not stored', async () => {
    const d = makeDeps(
      makeProbes({
        resolveBridgeExe: jest.fn(() => Promise.resolve(undefined))
      })
    )
    await getBridgeDirectLaunchVerdict(d, bridgeInput)
    expect(d.map.size).toBe(0)
  })

  test('corrupt, older-version and other-kind records are recomputed', async () => {
    const good = { v: 4, kind: 'bridge', installPath: '/inst', buildid: '100' }
    const applies = {
      applies: true,
      kind: 'bridge',
      warning: 'none',
      launch: { args: [] }
    }
    for (const bad of [
      'junk',
      { v: 1 },
      { ...good, v: 3, verdict: applies },
      { ...good, kind: 'mac-native', verdict: applies },
      { ...good, verdict: { applies: true, kind: 'bridge' } },
      { ...good, verdict: { ...applies, warning: 'unknown' } },
      { ...good, verdict: { applies: false, reason: 'bogus' } },
      { ...good, verdict: { applies: false, reason: 'steam-api' } }
    ]) {
      const probes = makeProbes()
      const d = makeDeps(probes)
      d.map.set('10', bad)
      const v = await getBridgeDirectLaunchVerdict(d, bridgeInput)
      expect(v.applies).toBe(true)
      expect(probes.knownFixCeg).toHaveBeenCalled()
    }
  })

  test('steam-api and steam-drm verdicts are cached', async () => {
    for (const [over, applies] of [
      [{ peImports: jest.fn(() => Promise.resolve('steam-api')) }, true],
      [{ knownFixCeg: jest.fn(() => true) }, false]
    ] as const) {
      const probes = makeProbes(over as Partial<DirectLaunchBridgeProbes>)
      const d = makeDeps(probes)
      await getBridgeDirectLaunchVerdict(d, bridgeInput)
      expect(d.map.size).toBe(1)
      const n = probes.knownFixCeg.mock.calls.length
      const again = await getBridgeDirectLaunchVerdict(d, bridgeInput)
      expect(again.applies).toBe(applies)
      expect(probes.knownFixCeg.mock.calls.length).toBe(n)
    }
  })
})

describe('toView', () => {
  test('drops the launch plan', () => {
    expect(
      toView({
        applies: true,
        kind: 'bridge',
        warning: 'steam-api',
        launch: { args: ['-x'] }
      })
    ).toEqual({ applies: true, kind: 'bridge', warning: 'steam-api' })
    expect(toView({ applies: false, reason: 'steam-drm' })).toEqual({
      applies: false,
      reason: 'steam-drm'
    })
  })
})
