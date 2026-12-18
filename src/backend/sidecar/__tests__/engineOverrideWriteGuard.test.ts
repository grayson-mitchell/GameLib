/**
 * Phase 61 (T-61-13): only closed-grammar engineOverride ids reach storage. Since 98.1-05 the Rust writer is
 * that guard for both write channels (`settings_native`'s and `settings_write`'s refusal tests), so the handler
 * forwards whatever the schema admits. 98.1-07 made `setSetting` a native channel, so only `writeConfig` is here.
 */
const handlers: Record<string, (...a: unknown[]) => unknown> = {}
jest.mock('../../storeManagers', () => ({ libraryManagerMap: {} }))
jest.mock('../../storeManagers/steam/state', () => ({ library: new Map() }))
const mockRustInvoke = jest.fn()
jest.mock('../../utils/os/path', () => ({ hasExecutable: jest.fn() }))

import { defined } from 'backend/testUtils/indexed'
import { registerSettingsFlows } from '../settingsFlowRegistration'

let stderr: jest.SpyInstance
const settingsDeps = {
  ipc: {
    handle: (c: string, f: never) => (handlers[c] = f),
    on: jest.fn()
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
