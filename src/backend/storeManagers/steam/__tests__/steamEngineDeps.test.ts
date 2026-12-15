/**
 * 59-UAT G11: the stored per-game engine override is read straight from the
 * title's GameConfig file, never through GameConfig.get (whose `config` is
 * filled asynchronously, and which creates a missing file).
 */
import { existsSync, mkdtempSync, rmSync, writeFileSync } from 'fs'
import { tmpdir } from 'os'
import { join } from 'path'

const mockDir = mkdtempSync(join(tmpdir(), 'gamelib-gamesconfig-'))
jest.mock('backend/logger', () => ({
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  logError: jest.fn(),
  LogPrefix: { Steam: 'Steam' }
}))

jest.mock('backend/storeManagers/steam/bottle', () => ({
  persistedWineBins: jest.fn(() => [])
}))
jest.mock('backend/storeManagers/steam/bridgeBottle', () => ({
  bridgeBottleNameFor: jest.fn()
}))

import {
  isDrmModeFromVerdict,
  readSteamEngineOverride,
  steamEngineFacts,
  steamPrepareFacts
} from '../engine/steamEngineDeps'

const readStoredEngineOverride = (appId: string) =>
  readSteamEngineOverride({ paths: { gamesConfigPath: mockDir } }, appId)

afterAll(() => rmSync(mockDir, { recursive: true, force: true }))

const writeConfig = (appId: string, body: unknown) =>
  writeFileSync(join(mockDir, `${appId}.json`), JSON.stringify(body))

describe('readStoredEngineOverride (59-UAT G11, D-08)', () => {
  it('returns the stored value from the title config', () => {
    writeConfig('38400', {
      '38400': { steamEngineOverride: 'pinned:wine-staging-11.20' },
      version: 'v0',
      explicit: false
    })
    expect(readStoredEngineOverride('38400')).toBe('pinned:wine-staging-11.20')
  })

  it('engineOverride wins over steamEngineOverride (D-08)', () => {
    writeConfig('38401', {
      '38401': {
        engineOverride: 'crossover',
        steamEngineOverride: 'pinned:wine-staging-11.20'
      },
      version: 'v0'
    })
    expect(readStoredEngineOverride('38401')).toBe('crossover')
  })

  it('a missing file is undefined and is not created', () => {
    expect(readStoredEngineOverride('620')).toBeUndefined()
    expect(existsSync(join(mockDir, '620.json'))).toBe(false)
  })

  it('a corrupt file or a missing key is undefined', () => {
    writeFileSync(join(mockDir, '70.json'), '{not json')
    expect(readStoredEngineOverride('70')).toBeUndefined()
    writeConfig('71', { '71': {}, version: 'v0' })
    expect(readStoredEngineOverride('71')).toBeUndefined()
  })

  it('a non-numeric appId never touches the filesystem', () => {
    expect(readStoredEngineOverride('../evil')).toBeUndefined()
  })
})

describe('isDrmModeFromVerdict (WR-01, WR-07)', () => {
  it('maps persisted mode, CEG and steamstub scan to DRM mode', () => {
    expect(isDrmModeFromVerdict({ mode: 'steamclient-layer' })).toBe(true)
    expect(isDrmModeFromVerdict({ mode: 'tcp', drm: 'ceg' })).toBe(true)
    expect(isDrmModeFromVerdict({ scan: { drmWrapper: 'steamstub' } })).toBe(
      true
    )
    expect(isDrmModeFromVerdict({ drm: 'ceg' })).toBe(true)
    expect(isDrmModeFromVerdict({ scan: {} })).toBe(false)
    expect(isDrmModeFromVerdict(undefined)).toBe(false)
    expect(isDrmModeFromVerdict({ mode: 'tcp', drm: 'none' })).toBe(false)
  })
})

describe('the engine facts read the live launch phase (96.2-18, T-96.2-37)', () => {
  const APP = '206040'
  const PINNED = {
    kind: 'pinned',
    pinId: 'pin-1',
    reason: 'cx-missing',
    wineBin: '/pins/bin/wine',
    wineserverBin: '/pins/bin/wineserver',
    label: 'Pinned Wine',
    version: '9.0',
    dxvk: { dir: '/pins/dxvk', version: '2.4' }
  } as unknown as Parameters<typeof steamPrepareFacts>[2]

  function servicesFor(rust: Promise<unknown>) {
    const asked: unknown[][] = []
    const services = {
      paths: { gamesConfigPath: mockDir },
      config: { getSettings: () => ({}) },
      requestRustInvoke: (channel: string, args: unknown[]) => {
        asked.push([channel, ...args])
        return rust
      },
      steamBottle: { persistedWineBins: () => ['/cx/bin/wine'] }
    }
    return { services, asked }
  }

  it.each(['starting', 'running'] as const)(
    'a Rust session in phase %s is the monitorPhase of both fact sets, so an engine switch refuses while a bottled game is live',
    async (phase) => {
      const a = servicesFor(Promise.resolve({ phase }))
      const facts = await steamEngineFacts(a.services as never, APP)
      expect(facts.monitorPhase).toBe(phase)
      expect(facts.hintWineBins).toEqual(['/cx/bin/wine'])
      expect(a.asked).toEqual([['steambridge_session_phase', { appId: APP }]])

      const b = servicesFor(Promise.resolve({ phase }))
      const prepare = await steamPrepareFacts(b.services as never, APP, PINNED)
      expect(prepare.monitorPhase).toBe(phase)
    }
  )

  it('edge (empty): no session reads null for both fact sets', async () => {
    const a = servicesFor(Promise.resolve({ phase: null }))
    expect(
      (await steamEngineFacts(a.services as never, APP)).monitorPhase
    ).toBeNull()
    expect(
      (await steamPrepareFacts(a.services as never, APP, PINNED)).monitorPhase
    ).toBeNull()
  })

  it('a rejected phase question fails closed to a busy phase for both fact sets, and the facts still resolve (96.2 WR-02)', async () => {
    const a = servicesFor(Promise.reject(new Error('steambridge:not-ready')))
    const facts = await steamEngineFacts(a.services as never, APP)
    expect(facts.monitorPhase).toBe('running')
    expect(facts.hintWineBins).toEqual(['/cx/bin/wine'])

    const b = servicesFor(Promise.reject(new Error('steambridge:not-ready')))
    expect(
      (await steamPrepareFacts(b.services as never, APP, PINNED)).monitorPhase
    ).toBe('running')
  })

  describe('crossoverSettings come from the Rust bridge bottle settings (97.3-12)', () => {
    const CROSSOVER = {
      kind: 'crossover'
    } as unknown as Parameters<typeof steamPrepareFacts>[2]
    const SETTINGS = {
      wineVersion: { bin: '/r/wine', name: 'Runner', type: 'crossover' },
      wineCrossoverBottle: `GameLibSteamBridge-${APP}`
    }
    const byChannel = (answer: () => Promise<unknown>) => {
      const asked: unknown[][] = []
      const services = {
        config: { getSettings: () => ({}) },
        requestRustInvoke: (channel: string, args: unknown[]) => {
          asked.push([channel, ...args])
          return channel === 'steambridge_session_phase'
            ? Promise.resolve({ phase: null })
            : answer()
        }
      }
      return { services, asked }
    }

    it('a switch to CrossOver restores under the settings Rust composed', async () => {
      const a = byChannel(() =>
        Promise.resolve({ live: true, settings: SETTINGS })
      )
      const facts = await steamPrepareFacts(a.services as never, APP, CROSSOVER)
      expect(facts.crossoverSettings).toEqual(SETTINGS)
      expect(a.asked).toContainEqual([
        'steambridge_bridge_bottle_settings',
        { appId: APP }
      ])
    })

    it('a switch to anything else asks nothing of the op', async () => {
      const a = byChannel(() =>
        Promise.resolve({ live: true, settings: SETTINGS })
      )
      const facts = await steamPrepareFacts(a.services as never, APP, PINNED)
      expect(facts.crossoverSettings).toBeUndefined()
      expect(a.asked.map((c) => c[0])).toEqual(['steambridge_session_phase'])
    })

    it('a rejected op leaves the settings out, and the facts still resolve', async () => {
      const a = byChannel(() =>
        Promise.reject(new Error('steambridge:not-ready'))
      )
      const facts = await steamPrepareFacts(a.services as never, APP, CROSSOVER)
      expect(facts.crossoverSettings).toBeUndefined()
      expect(facts.monitorPhase).toBeNull()
    })
  })
})
