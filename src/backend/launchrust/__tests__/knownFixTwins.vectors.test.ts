/**
 * The known-fix twins pinned to the Rust goldens (Phase 88, 88-13 and 88-14, 87 D-24, D-20).
 *
 * `launchrust/knownFixTwins.ts` holds synchronous copies of the known-fix reader and env formatters, for the
 * callers 88 cannot make async (the launcher's `installFixes` and `getKnownFixesEnvVariables`, storeManagerCommon's
 * `withKnownFixEnv`, and the Steam bridge's profile and launch-override reads, env lookup and overlay archive
 * reader and writer). Each is a row in the shim schedule, and this file is the vectors test the row names: it
 * replays the twins on the same cases the Rust crate replays, and compares what they answer and log with what the
 * goldens recorded.
 *
 * Slices (all under `gamelib-knownfix/tests/fixtures/golden/`):
 *   reader/          every `read` step that asks for `readKnownFixes` is run on the same seeded layers
 *                    (`readKnownFixProfile` was deleted with its Steam bridge caller, 97.3-15)
 *   launch_overrides/, overlay_install/ were replayed on `readKnownFixLaunchOverridesSync` and `withKnownFixEnv` until 92.3-20 deleted
 *                    those twins with their last callers; the Rust crate still replays both (`golden_launch_overrides.rs`)
 *   overlay_archive/ moved to `meta/__tests__/steamBridgeArchives.test.ts` with its helpers (97.3-15)
 *
 * A twin that differs from a golden is a todo, never an edit to the twin or the golden (D-20). There are two
 * decided differences, both in `reader/deltas.json`, and the recorded reader goldens stay as the TS wrote them:
 * `sideload-has-no-fix-file` (quick 261129-cn3), where `sideloadHasNoFixFile` derives what the readers answer now
 * for a runner with no store word (null, and no log line); and `two-dot-name-is-inside-the-layer` (quick
 * 261204-5kv), where `twoDotNameIsInside` drops the containment warnings of a name that only begins with two dots.
 * The second changes traversal-backslash on POSIX hosts only (there `..\x-gog.json` is one name) and nothing on
 * Windows. `wantReader` applies both.
 *
 * Isolation (D-12, D-13, D-22): every reader case runs on a fresh fake HOME with `withPinnedBaseEnv`; nothing
 * reads the real profile. The logger is spied on, with the real writer never reached.
 */
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'fs'
import { tmpdir } from 'os'
import { join, resolve } from 'path'
import { describeSkipOnWindows } from 'backend/__tests__/skip'
import {
  expandPlaceholders,
  goldenDir,
  loadCases,
  normalisePaths,
  seedProfile,
  withEngineOracleProfile,
  type SeedEntry
} from 'backend/testUtils/engineWineOracle/harness'
import { withPinnedBaseEnv } from 'backend/testUtils/launchOracle/baseEnv'
import {
  injectPlatform,
  withInjected
} from 'backend/testUtils/launchOracle/probes'
import * as logger from 'backend/logger'
import type { GameSettings, Runner } from 'common/types'
import { fix } from 'backend/__tests__/oracle/knownFixReader.cases'
import type {
  ReaderCase,
  Step
} from 'backend/__tests__/oracle/knownFixReader.cases'

import { readKnownFixes } from '../knownFixTwins'

const CRATE = 'gamelib-knownfix'

/** The reader slice's recorded case count; the twin run must visit at least this many (the MANIFEST floor). */
const READER_MANIFEST = JSON.parse(
  readFileSync(join(goldenDir(CRATE, 'reader'), 'MANIFEST.json'), 'utf8')
) as { count: number; floor: number }

/** The `<PARSER-MESSAGE>` token the golden records where V8 and serde_json differ (reader/deltas.json). */
const PARSER_MESSAGE = '<PARSER-MESSAGE>'
function neutraliseParserMessage(line: string): string {
  const marker = 'ignoring.\n'
  if (!line.startsWith('Known fixes could not be applied')) return line
  const at = line.indexOf(marker)
  return at === -1 ? line : line.slice(0, at + marker.length) + PARSER_MESSAGE
}

interface ReaderEvent {
  step: number
  call: string
  level: 'info' | 'warning'
  text: string
}

interface ReaderGolden {
  result: { steps: Array<{ op: string; answers?: Record<string, unknown> }> }
  events: ReaderEvent[]
}

function readGolden(slice: string, id: string): ReaderGolden {
  const dir = join(goldenDir(CRATE, slice), 'expected', id)
  return {
    result: JSON.parse(readFileSync(join(dir, 'result.json'), 'utf8')),
    events: JSON.parse(readFileSync(join(dir, 'events.json'), 'utf8'))
  }
}

/**
 * The delta `sideload-has-no-fix-file` (quick 261129-cn3, `reader/deltas.json`), derived on the want side and
 * mirroring `golden_reader.rs`: every `read` step whose runner is `sideload` answers null for every reader and
 * logs nothing. Calls no twin function, so it cannot agree with the twin by construction.
 */
function sideloadHasNoFixFile(
  c: ReaderCase,
  golden: ReaderGolden
): ReaderGolden {
  const sideload = new Set(
    c.steps.flatMap((s, i) =>
      s.op === 'read' && s.runner === 'sideload' ? [i] : []
    )
  )
  return {
    result: {
      steps: golden.result.steps.map((step, i) =>
        sideload.has(i) && step.answers
          ? {
              ...step,
              answers: Object.fromEntries(
                Object.keys(step.answers).map((key) => [key, null])
              )
            }
          : step
      )
    },
    events: golden.events.filter((e) => !sideload.has(e.step))
  }
}

/** The golden still records the tier-2 reader's answers (the Rust crate replays them); only the tier-1 twin is left here (97.3-15). */
type ReaderCall = 'readKnownFixes' | 'readKnownFixProfile'

const asks =
  (call: ReaderCall) =>
  (step: Step): boolean =>
    step.op === 'read' && step.calls.includes(call)
const asksForTier1 = asks('readKnownFixes')

/** True on a host where a backslash is an ordinary filename character. */
const POSIX_HOST = process.platform !== 'win32'

/** The text every containment refusal ends with. */
const OUTSIDE_THE_LAYER =
  'resolved outside the known-fixes directory, ignoring.'

/**
 * The delta `two-dot-name-is-inside-the-layer` (quick 261204-5kv, `reader/deltas.json`), derived on the want side
 * and mirroring `two_dot_name_is_inside` in `golden_reader.rs`: a `read` step whose `appName` begins with two dots
 * and holds no `/` (and, unless `posix`, no backslash, which is a separator on Windows) names a file inside the
 * layer, so its containment warnings are dropped. The answers are left alone: the one such recorded case seeds
 * nothing. Calls no twin function, so it cannot agree with the twin by construction.
 */
function twoDotNameIsInside(
  c: ReaderCase,
  golden: ReaderGolden,
  posix: boolean
): ReaderGolden {
  const inside = new Set(
    c.steps.flatMap((s, i) =>
      s.op === 'read' &&
      s.appName.startsWith('..') &&
      !s.appName.includes('/') &&
      (posix || !s.appName.includes('\\'))
        ? [i]
        : []
    )
  )
  return {
    result: golden.result,
    events: golden.events.filter(
      (e) => !(inside.has(e.step) && e.text.endsWith(OUTSIDE_THE_LAYER))
    )
  }
}

/** What the readers answer and log now on this host: the recorded golden with both reader deltas applied. */
function wantReader(c: ReaderCase): ReaderGolden {
  return twoDotNameIsInside(
    c,
    sideloadHasNoFixFile(c, readGolden('reader', c.id)),
    POSIX_HOST
  )
}

/** What one reader's comparison looks at: the asked steps' answers and that call's events. */
const view = (c: ReaderCase, g: ReaderGolden, call: ReaderCall) => ({
  answers: c.steps.flatMap((s, i) =>
    asks(call)(s) ? [g.result.steps[i]?.answers?.[call]] : []
  ),
  events: g.events.filter((e) => e.call === call)
})

/**
 * What the twin answered per step (`undefined` for a step that does not ask for `call`) and logged. The default is
 * the tier-1 reader, so the 88-13 comparisons read as they did.
 */
async function runReaderCase(
  c: ReaderCase,
  call: 'readKnownFixes' = 'readKnownFixes'
): Promise<{ answers: unknown[]; events: ReaderEvent[] }> {
  const readTwin = readKnownFixes
  return withEngineOracleProfile(async (profile) => {
    const deps = {
      paths: {
        ...profile.paths,
        bundledFixesPath: join(profile.home, 'public', 'fixes')
      }
    }
    const events: ReaderEvent[] = []
    let step = 0
    const record =
      (level: ReaderEvent['level']) =>
      (message: unknown): void => {
        events.push({
          step,
          call,
          level,
          text: neutraliseParserMessage(String(message))
        })
      }
    const warn = jest.spyOn(logger, 'logWarning')
    warn.mockImplementation(record('warning'))
    const info = jest.spyOn(logger, 'logInfo')
    info.mockImplementation(record('info'))
    const answers: unknown[] = []
    await withInjected(
      [
        injectPlatform('mac'),
        () => warn.mockRestore(),
        () => info.mockRestore()
      ],
      () =>
        withPinnedBaseEnv(profile.fake, () => {
          c.steps.forEach((s, index) => {
            step = index
            // The same removals and seeds the recorder applied, whatever the step's op.
            for (const path of s.remove ?? []) {
              rmSync(expandPlaceholders(path, profile), {
                recursive: true,
                force: true
              })
            }
            if (s.seed) seedProfile(profile, s.seed)
            answers.push(
              s.op === 'read' && asks(call)(s)
                ? readTwin(
                    deps,
                    expandPlaceholders(s.appName, profile),
                    s.runner
                  )
                : undefined
            )
          })
        })
    )
    return {
      answers: normalisePaths(answers, profile),
      events: normalisePaths(events, profile)
    }
  })
}

describe('the sideload delta (quick 261129-cn3), which reads only recorded JSON and temp files', () => {
  const reader = loadCases<ReaderCase>(CRATE, 'reader')

  const changedBy = (call: ReaderCall): string[] =>
    reader
      .filter((c) => c.steps.some(asks(call)))
      .filter((c) => {
        const recorded = readGolden('reader', c.id)
        return (
          JSON.stringify(view(c, recorded, call)) !==
          JSON.stringify(view(c, sideloadHasNoFixFile(c, recorded), call))
        )
      })
      .map((c) => c.id)
      .sort()

  it('is documented in reader/deltas.json', () => {
    const deltas = JSON.parse(
      readFileSync(join(goldenDir(CRATE, 'reader'), 'deltas.json'), 'utf8')
    ) as Record<string, string>
    expect(deltas['sideload-has-no-fix-file']).toBeTruthy()
  })

  it('changes the tier-1 comparison of exactly the 9 recorded cases that read a sideload title', () => {
    expect(changedBy('readKnownFixes')).toEqual([
      'pairwise-015',
      'pairwise-016',
      'pairwise-017',
      'pairwise-018',
      'pairwise-027',
      'pairwise-028',
      'pairwise-035',
      'pairwise-036',
      'sideload-reads-the-undefined-store-file'
    ])
  })

  it('changes the profile comparison of exactly 4 of them', () => {
    expect(changedBy('readKnownFixProfile')).toEqual([
      'pairwise-016',
      'pairwise-017',
      'pairwise-028',
      'pairwise-035'
    ])
  })

  it('leaves the already all-null status case unchanged', () => {
    const id = 'knownFixesGamelibStatus--readgamelibfixstatus-sideload-null'
    const c = reader.find((x) => x.id === id)
    if (!c) throw new Error(`${id} is missing from golden/reader`)
    const recorded = readGolden('reader', id)
    expect(sideloadHasNoFixFile(c, recorded)).toEqual(recorded)
  })

  describe('a runner with no store word has no fix file', () => {
    let root: string
    let warn: jest.SpyInstance
    const dirs = () => ({
      localFixesPath: join(root, 'local'),
      bundledFixesPath: join(root, 'bundled'),
      fixesPath: join(root, 'remote')
    })
    const put = (layer: string, name: string, text: string): void => {
      mkdirSync(join(root, layer), { recursive: true })
      writeFileSync(join(root, layer, name), text)
    }

    beforeEach(() => {
      root = mkdtempSync(join(tmpdir(), 'knownfix-sideload-'))
      warn = jest.spyOn(logger, 'logWarning').mockImplementation(() => {
        return undefined
      })
    })
    afterEach(() => {
      warn.mockRestore()
      rmSync(root, { recursive: true, force: true })
    })

    it('answers null from every reader, opens nothing and logs nothing', () => {
      const tier1 = '{"title":"t","winetricks":["x"],"launchArgs":["-a"]}'
      const profile = '{"title":"p","steamSharedRedists":["229007"]}'
      // the local tier-1 copy is malformed, so opening it would log a warning
      put('local', 'app1-undefined.json', '{ not json')
      put('local', 'app1-undefined.profile.json', profile)
      put('bundled', 'app1-undefined.json', tier1)
      put('bundled', 'app1-undefined.profile.json', profile)
      put('remote', 'app1-undefined.json', tier1)
      const deps = { paths: dirs() }
      expect(readKnownFixes(deps, 'app1', 'sideload')).toBeNull()
      expect(readKnownFixes(deps, '../escape', 'sideload')).toBeNull()
      expect(warn).not.toHaveBeenCalled()
    })

    it('control: a runner with a store word still reads its file in the same tree', () => {
      put('bundled', 'app1-undefined.json', '{"title":"stray"}')
      put('bundled', 'app1-gog.json', '{"title":"gog"}')
      const deps = { paths: dirs() }
      expect(readKnownFixes(deps, 'app1', 'gog')).toEqual({ title: 'gog' })
      expect(readKnownFixes(deps, 'app1', 'sideload')).toBeNull()
    })
  })
})

describe('the two-dot delta (quick 261204-5kv), which reads only recorded JSON and temp files', () => {
  const reader = loadCases<ReaderCase>(CRATE, 'reader')

  const changedByTwoDot = (call: ReaderCall, posix: boolean): string[] =>
    reader
      .filter((c) => c.steps.some(asks(call)))
      .filter((c) => {
        const recorded = readGolden('reader', c.id)
        return (
          JSON.stringify(view(c, recorded, call)) !==
          JSON.stringify(view(c, twoDotNameIsInside(c, recorded, posix), call))
        )
      })
      .map((c) => c.id)
      .sort()

  it('is documented in reader/deltas.json', () => {
    const deltas = JSON.parse(
      readFileSync(join(goldenDir(CRATE, 'reader'), 'deltas.json'), 'utf8')
    ) as Record<string, string>
    expect(deltas['two-dot-name-is-inside-the-layer']).toBeTruthy()
  })

  it('on a POSIX host changes the tier-1 and profile comparisons of traversal-backslash only', () => {
    expect(changedByTwoDot('readKnownFixes', true)).toEqual([
      'traversal-backslash'
    ])
    expect(changedByTwoDot('readKnownFixProfile', true)).toEqual([
      'traversal-backslash'
    ])
    const c = reader.find((x) => x.id === 'traversal-backslash')
    if (!c) throw new Error('traversal-backslash is missing from golden/reader')
    const recorded = readGolden('reader', c.id)
    expect(recorded.events.length).toBe(12)
    const derived = twoDotNameIsInside(c, recorded, true)
    expect(derived.events).toEqual([])
    expect(derived.result).toEqual(recorded.result)
  })

  it('on Windows changes nothing', () => {
    expect(changedByTwoDot('readKnownFixes', false)).toEqual([])
    expect(changedByTwoDot('readKnownFixProfile', false)).toEqual([])
  })

  describe('in a temp tree', () => {
    let root: string
    let warn: jest.SpyInstance
    const dirs = () => ({
      localFixesPath: join(root, 'local'),
      bundledFixesPath: join(root, 'bundled'),
      fixesPath: join(root, 'remote')
    })
    const put = (layer: string, name: string, text: string): void => {
      mkdirSync(join(root, layer), { recursive: true })
      writeFileSync(join(root, layer, name), text)
    }

    beforeEach(() => {
      root = mkdtempSync(join(tmpdir(), 'knownfix-twodot-'))
      warn = jest.spyOn(logger, 'logWarning').mockImplementation(() => {
        return undefined
      })
    })
    afterEach(() => {
      warn.mockRestore()
      rmSync(root, { recursive: true, force: true })
    })

    it('reads a file whose name only begins with two dots and warns nothing', () => {
      put('local', '..x-gog.json', '{"title":"dots"}')
      put(
        'bundled',
        '..x-gog.profile.json',
        '{"title":"p","steamSharedRedists":["229007"]}'
      )
      const deps = { paths: dirs() }
      expect(readKnownFixes(deps, '..x', 'gog')).toEqual({ title: 'dots' })
      expect(warn).not.toHaveBeenCalled()
    })

    it('control: a name with a .. segment still warns and answers null', () => {
      const deps = { paths: dirs() }
      expect(readKnownFixes(deps, '../x', 'gog')).toBeNull()
      expect(warn).toHaveBeenCalledWith(
        expect.stringContaining('resolved outside the known-fixes directory')
      )
    })
  })
})

describeSkipOnWindows(
  'known-fix twins pinned to the Rust goldens (88-13)',
  () => {
    describe('readKnownFixes against golden/reader', () => {
      const cases = loadCases<ReaderCase>(CRATE, 'reader')
      const comparable = cases.filter((c) => c.steps.some(asksForTier1))

      it('visits every recorded case, and compares every one that asks for the tier-1 reader', () => {
        expect(cases.length).toBeGreaterThanOrEqual(READER_MANIFEST.count)
        expect(READER_MANIFEST.count).toBeGreaterThanOrEqual(125)
        // anti-vacuity: the pairwise rows alone ask for it, so a comparison that skipped them would be hollow
        expect(comparable.length).toBeGreaterThanOrEqual(100)
      })

      it.each(comparable)('$id', async (c) => {
        const expected = wantReader(c)
        const got = await runReaderCase(c)
        c.steps.forEach((s, index) => {
          if (!asksForTier1(s)) return
          expect(got.answers[index]).toEqual(
            expected.result.steps[index]?.answers?.readKnownFixes
          )
        })
        expect(got.events).toEqual(
          expected.events.filter((e) => e.call === 'readKnownFixes')
        )
      })

      it('self-test: a planted mismatch (one expected value altered in memory) fails the comparison', async () => {
        const c = comparable.find((x) => x.id === 'pairwise-002')
        if (!c) throw new Error('pairwise-002 is missing from golden/reader')
        const expected = wantReader(c)
        const got = await runReaderCase(c)
        const planted = JSON.parse(
          JSON.stringify(expected.result.steps[0]?.answers?.readKnownFixes)
        ) as { title: string }
        expect(got.answers[0]).toEqual(planted)
        planted.title = `${planted.title} (planted)`
        expect(got.answers[0]).not.toEqual(planted)
      })
    })
  }
)
