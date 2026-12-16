/**
 * 97.3-03: the TypeScript twin of `tests/settings_parity_report.rs` in gamelib-steambridge. Skipped unless
 * `GAMELIB_PARITY_CONFIG` names a `config.json`; then it copies that file into a disposable profile under the jest fake HOME,
 * runs `getSettings()` and prints one line per top-level key, sorted: `<key> <first 12 hex of the sha256 of the canonical JSON
 * value, the disposable profile's path replaced by ~>`. It prints no value and writes nothing outside that profile.
 *
 * Run: `GAMELIB_PARITY_CONFIG=/path/to/config.json npx jest src/backend/__tests__/settingsParityReport.test.ts`
 * then `diff` its lines against the Rust report. A named real-profile arm of the two-profile rule: the legacy-key defect
 * only arms on a populated profile (UAT item 9, 97.3-20).
 */
import { createHash } from 'crypto'
import { copyFileSync, mkdtempSync, rmSync } from 'fs'
import { tmpdir } from 'os'
import { join } from 'path'

import { createTestAppPaths } from 'backend/testUtils/testAppPaths'
import { createTestStoreRoot } from 'backend/testUtils/testStoreRoot'

import * as compatibilityLayers from '../utils/compatibility_layers'
import * as logger from '../logger'

// Spied, not module-mocked (backendDiCeilings jestMock ratchet): a fixed default wine binary
// and silent log functions for every case.
beforeEach(() => {
  jest
    .spyOn(compatibilityLayers, 'getDefaultWineBinary')
    .mockReturnValue({ name: 'x', bin: '', type: 'wine' } as ReturnType<
      typeof compatibilityLayers.getDefaultWineBinary
    >)
  for (const name of [
    'logError',
    'logInfo',
    'logWarning',
    'logDebug'
  ] as const) {
    jest.spyOn(logger, name).mockImplementation(() => undefined)
  }
})
afterEach(() => {
  jest.restoreAllMocks()
})

import { createGlobalConfig } from '../config'

const source = process.env.GAMELIB_PARITY_CONFIG

/** `value` as compact JSON with every object's keys sorted (undefined members dropped, as JSON does). */
function canonical(value: unknown): string {
  if (Array.isArray(value)) {
    return `[${value.map((item) => canonical(item ?? null)).join(',')}]`
  }
  if (value !== null && typeof value === 'object') {
    const record = value as Record<string, unknown>
    const members = Object.keys(record)
      .filter((key) => record[key] !== undefined)
      .sort()
      .map((key) => `${JSON.stringify(key)}:${canonical(record[key])}`)
    return `{${members.join(',')}}`
  }
  return JSON.stringify(value)
}

const describeReport = source ? describe : describe.skip

describeReport('settings parity report (ts)', () => {
  it('prints the merged settings as sorted key and value-hash lines', () => {
    const dir = mkdtempSync(join(tmpdir(), 'gamelib-parity-'))
    try {
      copyFileSync(source as string, join(dir, 'config.json'))
      const config = createGlobalConfig({
        requestRustInvoke: jest.fn(),
        root: createTestStoreRoot(dir),
        paths: createTestAppPaths(dir, {
          configPath: join(dir, 'config.json'),
          gamesConfigPath: join(dir, 'GamesConfig'),
          userHome: dir
        })
      })
      const settings = config.getSettings() as unknown as Record<
        string,
        unknown
      >
      const lines = Object.keys(settings)
        .filter((key) => settings[key] !== undefined)
        .map((key) => {
          const text = canonical(settings[key]).split(dir).join('~')
          const hash = createHash('sha256').update(text).digest('hex')
          return `${key} ${hash.slice(0, 12)}`
        })
        .sort()
      // eslint-disable-next-line no-console
      console.log(['--- settings parity report (ts) ---', ...lines].join('\n'))
      expect(lines.length).toBeGreaterThan(0)
    } finally {
      rmSync(dir, { recursive: true, force: true })
    }
  })
})
