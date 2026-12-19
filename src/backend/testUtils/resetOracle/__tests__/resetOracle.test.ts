/**
 * The Reset GameLib oracle (98.2-24): drives the real `resetHeroic` through each case and records, or compares, the golden the
 * Rust body (`reset_native::reset_with`) replays. `GAMELIB_WRITE_RESET_GOLDEN=1` records; the default run compares, so a hand
 * edit of a golden or a change in the TypeScript fails here.
 */
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  writeOrCompareGolden
} from 'backend/testUtils/goldenIo'
import { titleForKnownKey } from 'backend/safety/knownInstalls'
import { resetHeroic } from 'backend/utils'
import {
  RESET_FAMILY,
  RESET_FIXTURES_ROOT,
  resetGoldenMode,
  runResetCase,
  type FakeGame,
  type GuardScript,
  type ResetCase,
  type ResetDriver
} from '../harness'

/** The fewest cases the family may hold: lowering the manifest's floor alone cannot weaken this. */
const CASE_FLOOR = 16

const OPTIONS = { root: RESET_FIXTURES_ROOT, mode: resetGoldenMode() }

const SETTINGS = {
  defaultInstallPath: '{root}/installs',
  sharedWinePrefix: '{root}/prefix'
}

const installed = (app_name: string, title: string): FakeGame => ({
  app_name,
  title,
  install_path: `{root}/games/${app_name}`
})

const LIBRARY: ResetCase['library'] = {
  legendary: [installed('l1', 'Legendary One')],
  gog: [installed('g1', 'GOG One'), { app_name: 'g2', title: 'Not installed' }],
  nile: [],
  sideload: [installed('s1', '')],
  steam: [installed('480', 'Spacewar')]
}

/** One objection on the first or the second target; the other stays `yes`. */
const objection = (
  at: 0 | 1,
  item: Extract<GuardScript, object>['items'][number],
  outcome?: 'refused' | 'removed' | 'failed'
): GuardScript => ({
  items: at === 0 ? [item] : [{}, item],
  ...(outcome ? { outcome } : {})
})

const testCase = (
  id: string,
  description: string,
  check: GuardScript,
  rest: Partial<ResetCase> = {}
): ResetCase => ({
  id,
  description,
  settings: SETTINGS,
  library: LIBRARY,
  check,
  ...rest
})

const CASES: ResetCase[] = [
  testCase('removed', 'both targets are removed, then one restart', 'yes'),
  testCase(
    'removed-absent-targets',
    'targets that do not exist still count as removed',
    { items: [{ absent: true }, { absent: true }] },
    { remove: { items: [{ absent: true }, { absent: true }] } }
  ),
  testCase(
    'removed-no-settings',
    'unset settings add no protected root',
    'yes',
    {
      settings: { defaultInstallPath: '', sharedWinePrefix: '' }
    }
  ),
  testCase(
    'refused-nested-known-install',
    'a game inside the settings folder names that game',
    objection(0, {
      verdict: 'no',
      reason: 'nested-known-install',
      otherKey: 'gog:g1'
    })
  ),
  testCase(
    'refused-inside-untitled-install',
    'a game with no title is named by its id',
    objection(1, {
      verdict: 'no',
      reason: 'inside-known-install',
      otherKey: 'sideload:s1'
    })
  ),
  testCase(
    'refused-unknown-store-key',
    'a key of no store names nothing',
    objection(0, {
      verdict: 'no',
      reason: 'nested-known-install',
      otherKey: 'elsewhere:x'
    })
  ),
  testCase(
    'refused-known-installs-unreadable',
    'a store that cannot be listed sends no census, which the guard refuses',
    objection(0, { verdict: 'unknown', reason: 'known-installs-unreadable' }),
    { library: { ...LIBRARY, gog: 'unreadable' } }
  ),
  testCase(
    'refused-protected-root',
    'a protected root is refused',
    objection(1, { verdict: 'no', reason: 'is-protected-root' })
  ),
  testCase('refused-at-removal', 'the removal re-checks and refuses', 'yes', {
    remove: objection(0, { verdict: 'unknown', reason: 'canonicalize-failed' })
  }),
  testCase(
    'failed-delete',
    'a delete that errors is a failure, not a refusal',
    'yes',
    {
      remove: objection(1, { verdict: 'no', reason: 'delete-failed' }, 'failed')
    }
  ),
  testCase(
    'failed-without-a-reason',
    'a failure whose items are all yes reads as bad-reply',
    'yes',
    { remove: { items: [], outcome: 'failed' } }
  ),
  testCase('check-rejected', 'a check that does not answer refuses', 'reject'),
  testCase(
    'check-malformed',
    'an unreadable check answer refuses',
    'malformed'
  ),
  testCase(
    'removal-rejected',
    'a removal that does not answer is a failure',
    'yes',
    { remove: 'reject' }
  ),
  testCase(
    'removal-malformed',
    'an unreadable removal answer is a failure',
    'yes',
    { remove: 'malformed' }
  ),
  testCase(
    'removal-refused-but-yes',
    'an outcome that disagrees with its verdicts is a failure',
    'yes',
    { remove: { items: [], outcome: 'refused' } }
  )
]

const DRIVER: ResetDriver = {
  resetHeroic,
  titleFor: (libraryManagers, key) =>
    titleForKnownKey(
      { libraryManagers } as Parameters<typeof titleForKnownKey>[0],
      key
    ),
  advance: (ms) => jest.advanceTimersByTime(ms)
}

describe('Reset GameLib oracle (98.2-24)', () => {
  beforeEach(() => jest.useFakeTimers())
  afterEach(() => jest.useRealTimers())

  afterAll(() => {
    syncManifest(
      RESET_FAMILY,
      CASES.map((c) => c.id),
      CASE_FLOOR,
      OPTIONS
    )
  })

  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (id, resetCase) => {
    const golden = await runResetCase(resetCase, DRIVER)
    writeOrCompareGolden(RESET_FAMILY, id, golden, OPTIONS)
  })

  it('the case list and the goldens agree', () => {
    if (OPTIONS.mode === 'write') return
    assertManifest(
      RESET_FAMILY,
      CASES.map((c) => c.id),
      CASE_FLOOR,
      OPTIONS
    )
  })

  it('an empty case list fails the floor', () => {
    expectEmptyCasesToFail(RESET_FAMILY, CASE_FLOOR, OPTIONS)
  })
})
