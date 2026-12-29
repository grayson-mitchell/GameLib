/**
 * No DOM renderer in this project: the component function is called directly and
 * effects run synchronously. No jest.mock (the ceiling in meta/jestMockCeiling.cjs):
 * React's hooks, the zustand hook and react-i18next are spied on their real modules.
 */
import 'frontend/testUtils/tauriWindow'
import React from 'react'
import type { ReactElement } from 'react'
// react-i18next re-exports through non-configurable getters, so the module that owns the hook is spied.
const useTranslationModule = jest.requireActual<{
  useTranslation: () => unknown
}>(
  '../../../../../../../node_modules/react-i18next/dist/commonjs/useTranslation.js'
)
import * as engineStore from 'frontend/state/EngineState'
import ScriptsCard from '../ScriptsCard'

let mockContext: Record<string, unknown> = {}
let mockStore: Record<string, unknown> = {}
let mockWithoutSteam = false
let mockVerdict: unknown

const getEngineState = jest.fn()
const verdict = jest.fn()
const render = () => (ScriptsCard as unknown as () => ReactElement | null)()

const api = window.api
beforeEach(() => {
  mockContext = { isDefault: false, appName: '1', runner: 'steam' }
  mockStore = {}
  mockWithoutSteam = false
  mockVerdict = undefined
  getEngineState.mockReset().mockResolvedValue(null)
  verdict.mockReset().mockResolvedValue({ applies: true })
  window.api = {
    getEngineState,
    steamDirectLaunchVerdict: verdict
  } as unknown as typeof window.api

  // The real useSetting reads this context too.
  jest.spyOn(React, 'useContext').mockImplementation((() => ({
    ...mockContext,
    getSetting: (key: string, fallback: unknown) =>
      key === 'launchWithoutSteam' ? mockWithoutSteam : fallback,
    setSetting: jest.fn()
  })) as never)
  jest
    .spyOn(React, 'useState')
    .mockImplementation((() => [mockVerdict, jest.fn()]) as never)
  jest.spyOn(React, 'useEffect').mockImplementation(((fn: () => unknown) => {
    fn()
  }) as never)
  jest
    .spyOn(useTranslationModule, 'useTranslation')
    .mockImplementation((() => ({ t: (_k: string, d: string) => d })) as never)
  jest
    .spyOn(engineStore, 'useEngineState')
    .mockImplementation(((
      sel: (s: { byGame: Record<string, unknown> }) => unknown
    ) => sel({ byGame: mockStore })) as never)
})
afterAll(() => {
  jest.restoreAllMocks()
  window.api = api
})

describe('ScriptsCard', () => {
  it('is hidden for a game that Steam launches', () => {
    mockVerdict = { applies: true, kind: 'mac-native', warning: 'none' }
    expect(render()).toBeNull()
  })

  it('shows once Launch without Steam is on and applies', () => {
    mockWithoutSteam = true
    expect(render()).toBeNull()
    mockVerdict = { applies: true, kind: 'mac-native', warning: 'none' }
    expect(render()).not.toBeNull()
  })

  it('stays hidden when the setting is on but Steam still launches the game', () => {
    mockWithoutSteam = true
    for (const reason of ['steam-drm', 'host-unsupported']) {
      mockVerdict = { applies: false, reason }
      expect(render()).toBeNull()
    }
  })

  it('shows for a bridge install, a Steam DRM one included', () => {
    mockStore = { 'steam:1': { overlayEligible: true } }
    mockVerdict = { applies: false, reason: 'steam-drm' }
    expect(render()).not.toBeNull()
  })

  it('always shows for another store and in the defaults, and asks nothing', () => {
    mockContext = { isDefault: false, appName: '1', runner: 'gog' }
    expect(render()).not.toBeNull()
    mockContext = { isDefault: true, appName: 'default' }
    expect(render()).not.toBeNull()
    expect(verdict).not.toHaveBeenCalled()
    expect(getEngineState).not.toHaveBeenCalled()
  })
})
