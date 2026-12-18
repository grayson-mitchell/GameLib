/**
 * Phase 61 (T-61-13): only closed-grammar engineOverride ids reach storage. Since 98.1-05 the Rust writer is
 * that guard for both write channels (`settings_native`'s and `settings_write`'s refusal tests), so the handlers
 * forward whatever the schema admits.
 */
const handlers: Record<string, (...a: unknown[]) => unknown> = {}
const listeners: Record<string, (...a: unknown[]) => unknown> = {}
jest.mock('../../storeManagers', () => ({ libraryManagerMap: {} }))
jest.mock('../../storeManagers/steam/state', () => ({ library: new Map() }))
const mockRustInvoke = jest.fn()
jest.mock('../../utils/os/path', () => ({ hasExecutable: jest.fn() }))

import { defined } from 'backend/testUtils/indexed'
import { ENGINE_PINS } from 'backend/enginewine/twin'
import { registerSettingsFlows } from '../settingsFlowRegistration'

let stderr: jest.SpyInstance
const settingsDeps = {
  ipc: {
    handle: (c: string, f: never) => (handlers[c] = f),
    on: (c: string, f: never) => (listeners[c] = f)
  },
  requestRustInvoke: (...a: unknown[]) => mockRustInvoke(...a),
  sendFrontendMessage: jest.fn()
} as unknown as Parameters<typeof registerSettingsFlows>[0]
beforeAll(() => registerSettingsFlows(settingsDeps))
beforeEach(() => {
  jest.clearAllMocks()
  mockRustInvoke.mockResolvedValue(true)
  stderr = jest.spyOn(process.stderr, 'write').mockImplementation(() => true)
})
afterEach(() => stderr.mockRestore())

const set = async (appName: string, value: unknown) => {
  defined(listeners['setSetting'], 'setSetting listener')(
    {},
    { appName, key: 'engineOverride', value }
  )
  await new Promise((resolve) => setImmediate(resolve))
}

describe('setSetting engineOverride', () => {
  it.each([
    ['Fortnite', 'legacy:Wine GPTK'],
    ['Fortnite', '/usr/local/bin/wine'],
    ['Fortnite', `pinned:${ENGINE_PINS.current.id}`],
    ['default', 'legacy:x'],
    ['default', 'crossover']
  ])('forwards %s %s to the writer as sent', async (appName, value) => {
    await set(appName, value)

    expect(mockRustInvoke.mock.calls).toEqual([
      ['settings_set', [{ appName, key: 'engineOverride', value }]]
    ])
  })
})

describe('writeConfig engineOverride', () => {
  it.each(['legacy:x', 'crossover'])(
    'forwards %s to the writer with the rest of the config, as sent',
    async (engineOverride) => {
      const config = { engineOverride, wineCrossoverBottle: 'B' }
      await defined(handlers['writeConfig'], 'writeConfig handler')(
        {},
        { appName: 'Fortnite', config }
      )

      expect(mockRustInvoke.mock.calls).toEqual([
        ['settings_write_config', [{ appName: 'Fortnite', config }]]
      ])
    }
  )
})
