/**
 * The clear-cache oracle (98.2-23): drives the real `clearCache` listener through each case and records, or compares, the
 * golden the Rust port (`gamelib_app::clear_cache`) replays. `GAMELIB_WRITE_CLEAR_CACHE_GOLDEN=1` records; the default
 * run compares, so a hand edit of a golden or a change in the TypeScript fails here.
 *
 * The dialog's texts are recorded as the `[key, default]` pair the listener asked i18next for, not as a translation.
 */
import i18next from 'i18next'
import * as logger from 'backend/logger'
import { registerShellFilesFlows } from 'backend/sidecar/shellFilesFlowRegistration'
import {
  assertClearCacheManifest,
  runClearCacheCase,
  syncClearCacheManifest,
  writeOrCompareClearCacheGolden,
  type ClearCacheCase,
  type ClearCacheRun,
  type Wiring
} from '../harness'

/** The fewest cases the family may hold; the Rust replay carries the same number. */
const CASE_FLOOR = 16

const wiring: Wiring = {
  register: registerShellFilesFlows as unknown as Wiring['register'],
  captureWarnings: (sink) => {
    jest
      .spyOn(logger, 'logWarning')
      .mockImplementation((message) => sink(message))
    jest
      .spyOn(i18next, 't')
      .mockImplementation(((key: string, fallback: string) => [
        key,
        fallback
      ]) as unknown as typeof i18next.t)
  }
}

const CASES: ClearCacheCase[] = [
  { id: 'dialog--online', args: [true], online: true },
  { id: 'dialog--offline', args: [true], online: false },
  { id: 'quiet--false', args: [false], online: true },
  { id: 'quiet--no-args', args: [], online: true },
  { id: 'quiet--undefined', args: [undefined], online: true },
  { id: 'dialog--explicit-false', args: [true, false], online: true },
  { id: 'version--online', args: [false, true], online: true },
  { id: 'version--offline', args: [false, true], online: false },
  // With a dialog and offline only: the renderer never sends both, and online the two orders are not a behaviour.
  { id: 'version-dialog--offline', args: [true, true], online: false },
  { id: 'rejects--wiki', args: [true], online: true, rejects: ['wiki'] },
  { id: 'rejects--gog', args: [true], online: true, rejects: ['gog'] },
  { id: 'rejects--epic', args: [true], online: true, rejects: ['epic'] },
  { id: 'rejects--cleanup', args: [true], online: true, rejects: ['cleanup'] },
  {
    id: 'rejects--everything',
    args: [false],
    online: true,
    rejects: ['wiki', 'gog', 'epic', 'cleanup']
  },
  {
    id: 'rejects--everything-version-offline',
    args: [false, true],
    online: false,
    rejects: ['wiki', 'gog', 'epic', 'cleanup']
  },
  {
    id: 'rejects--gog-version-online',
    args: [false, true],
    online: true,
    rejects: ['gog']
  }
]

const IDS = CASES.map((testCase) => testCase.id)

describe('clear-cache goldens recorded from the TypeScript (98.2-23)', () => {
  const runs = new Map<string, ClearCacheRun>()

  it.each(CASES.map((testCase) => [testCase.id, testCase] as const))(
    '%s',
    async (id, testCase) => {
      const run = await runClearCacheCase(testCase, wiring)
      runs.set(id, run)
      writeOrCompareClearCacheGolden(id, run.golden)
    }
  )

  it('keeps a manifest at or above the floor', () => {
    syncClearCacheManifest(IDS, CASE_FLOOR)
    assertClearCacheManifest(IDS, CASE_FLOOR)
  })

  it('refuses an empty case list', () => {
    expect(() => assertClearCacheManifest([], CASE_FLOOR)).toThrow(
      /below the floor|at or above/
    )
  })

  it('pushed once in every case, after every clear had settled', () => {
    expect(runs.size).toBe(CASES.length)
    for (const [id, { golden, settledAtPush, clearsAsked }] of runs) {
      const pushes = golden.effects.filter((effect) => 'push' in effect)
      expect([id, pushes]).toEqual([id, [{ push: 'refreshLibrary', args: [] }]])
      expect([id, clearsAsked, settledAtPush]).toEqual([id, 3, 3])
      expect([id, golden.effects.filter((e) => 'unexpected' in e)]).toEqual([
        id,
        []
      ])
    }
  })
})
