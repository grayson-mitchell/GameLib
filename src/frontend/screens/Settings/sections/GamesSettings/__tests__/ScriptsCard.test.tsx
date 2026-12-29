import type { ReactElement } from 'react'

// No DOM renderer in this project: drive the component function directly with
// hooks stubbed (effects run synchronously).
let mockContext: Record<string, unknown> = {}
let mockStore: Record<string, unknown> = {}
let mockWithoutSteam = false
let mockVerdict: unknown
const mockSet = jest.fn()
jest.mock('react', () => ({
  ...jest.requireActual<typeof import('react')>('react'),
  useContext: () => mockContext,
  useState: () => [mockVerdict, jest.fn()],
  useEffect: (fn: () => void) => {
    fn()
  }
}))
jest.mock('frontend/state/EngineState', () => ({
  engineStateKey: (r: string, a: string) => `${r}:${a}`,
  useEngineState: Object.assign(
    (sel: (s: { byGame: Record<string, unknown> }) => unknown) =>
      sel({ byGame: mockStore }),
    { getState: () => ({ set: mockSet }) }
  )
}))
jest.mock('../../../SettingsContext', () => ({ __esModule: true, default: {} }))
jest.mock('frontend/hooks/useSetting', () => ({
  __esModule: true,
  default: () => [mockWithoutSteam, jest.fn()]
}))
jest.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (_k: string, d: string) => d })
}))
jest.mock('../../../components', () => ({
  AfterLaunchScriptPath: () => null,
  BeforeLaunchScriptPath: () => null
}))

import ScriptsCard from '../ScriptsCard'

const getEngineState = jest.fn()
const verdict = jest.fn()
const render = () => (ScriptsCard as unknown as () => ReactElement | null)()

beforeEach(() => {
  mockContext = { isDefault: false, appName: '1', runner: 'steam' }
  mockStore = {}
  mockWithoutSteam = false
  mockVerdict = undefined
  getEngineState.mockReset().mockResolvedValue(null)
  verdict.mockReset().mockResolvedValue({ applies: true })
  ;(globalThis as unknown as { window: unknown }).window = {
    api: { getEngineState, steamDirectLaunchVerdict: verdict }
  }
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
