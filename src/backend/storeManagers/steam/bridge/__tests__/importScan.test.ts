/**
 * Unit tests for the `steam_api` import scanner (Phase 24
 * Plan 05, R3, Task 1; widened Phase 51 Plan 02, Task 1 -- bare accessors,
 * `steam_api64.dll` arch detection, conflicting-heading fail-closed).
 * Phase 95-15 retired the objdump-text parser cases with `importParse.ts`: the import table is read
 * in Rust (`gamelib-scan`), and these tests keep only the rustInvoke wrapper.
 *
 * Mock strategy: the rustInvoke leaf and
 * `backend/logger` are jest.mock'd; `resetMocks: true` in jest.config
 * means implementations must be re-established in each test.
 */

import { logInfo, logWarning } from 'backend/logger'
import { scanSteamApiImports } from '../importScan'

const requestRustInvoke = jest.fn()
const rust = { requestRustInvoke }

jest.mock('backend/logger', () => ({
  logWarning: jest.fn(),
  logInfo: jest.fn(),
  LogPrefix: { Steam: 'Steam', Backend: 'Backend' }
}))

describe('importScan', () => {
  describe('rust path', () => {
    const mockedInvoke = requestRustInvoke
    it('makes one scan_steam_api_imports round-trip, strips diagnostics and forwards them', async () => {
      mockedInvoke.mockResolvedValue({
        status: 'ok',
        arch: 'x64',
        dll: 'steam_api64.dll',
        symbols: ['SteamAPI_Init'],
        diagnostics: [
          { level: 'warn', message: 'rust warn' },
          { level: 'info', message: 'rust info' }
        ]
      })
      const result = await scanSteamApiImports(
        rust,
        '1234',
        '/g/Game.exe',
        'test'
      )
      expect(mockedInvoke).toHaveBeenCalledTimes(1)
      expect(mockedInvoke).toHaveBeenCalledWith('scan_steam_api_imports', [
        { exePath: '/g/Game.exe', appId: '1234' }
      ])
      expect(result).toEqual({
        status: 'ok',
        arch: 'x64',
        dll: 'steam_api64.dll',
        symbols: ['SteamAPI_Init']
      })
      expect(result).not.toHaveProperty('diagnostics')
      expect(logWarning).toHaveBeenCalledWith('rust warn', 'Steam')
      expect(logInfo).toHaveBeenCalledWith('rust info', 'Steam')
    })

    it('leaves delaySymbols absent when the Rust result has none', async () => {
      mockedInvoke.mockResolvedValue({
        status: 'ok',
        arch: 'x86',
        dll: 'steam_api.dll',
        symbols: [],
        diagnostics: []
      })
      const result = await scanSteamApiImports(
        rust,
        '1234',
        '/g/Game.exe',
        'test'
      )
      expect(result).not.toHaveProperty('delaySymbols')
    })

    it('rejects a non-numeric appId before any scanner call', async () => {
      const result = await scanSteamApiImports(
        rust,
        'abc',
        '/g/Game.exe',
        'test'
      )
      expect(result).toEqual({
        status: 'error',
        error: 'Invalid appId: "abc"'
      })
      expect(mockedInvoke).not.toHaveBeenCalled()
    })

    it('fails closed with a typed error when the transport rejects', async () => {
      mockedInvoke.mockRejectedValue(new Error('pipe closed'))
      const result = await scanSteamApiImports(
        rust,
        '1234',
        '/g/Game.exe',
        'test'
      )
      expect(result).toEqual({
        status: 'error',
        error: 'Rust scan failed: Error: pipe closed'
      })
      expect(logWarning).toHaveBeenCalled()
    })
  })
})
