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
 *   reader/          every `read` step that asks for `readKnownFixes` or `readKnownFixProfile` is run on the same
 *                    seeded layers
 *   launch_overrides/ every `overrides` step runs `readKnownFixLaunchOverridesSync` on its seeded tree; every
 *                    `resolve` step runs through it too, as a tier-1 fix carrying that `exeOverride`
 *   overlay_install/ the pure env helpers (`formatKnownFixEnvLine`, `logKnownFixEnv`, `withKnownFixEnv`,
 *                    `lastEnvOption`)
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
import { LogPrefix } from 'backend/logger'
import type { GameSettings, Runner } from 'common/types'
import { fix } from 'backend/__tests__/oracle/knownFixReader.cases'
import type {
  ReaderCase,
  Step
} from 'backend/__tests__/oracle/knownFixReader.cases'

import {
  formatKnownFixEnvLine,
  lastEnvOption,
  logKnownFixEnv,
  readKnownFixes,
  readKnownFixLaunchOverridesSync,
  readKnownFixProfile,
  withKnownFixEnv
} from '../knownFixTwins'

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

type ReaderCall = 'readKnownFixes' | 'readKnownFixProfile'

const asks =
  (call: ReaderCall) =>
  (step: Step): boolean =>
    step.op === 'read' && step.calls.includes(call)
const asksForTier1 = asks('readKnownFixes')
const asksForProfile = asks('readKnownFixProfile')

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
  call: ReaderCall = 'readKnownFixes'
): Promise<{ answers: unknown[]; events: ReaderEvent[] }> {
  const readTwin =
    call === 'readKnownFixes' ? readKnownFixes : readKnownFixProfile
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
      expect(readKnownFixProfile(deps, 'app1', 'sideload')).toBeNull()
      expect(
        readKnownFixLaunchOverridesSync(deps, 'app1', 'sideload', undefined)
          .launchArgs
      ).toEqual([])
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
      expect(readKnownFixProfile(deps, '..x', 'gog')).not.toBeNull()
      expect(warn).not.toHaveBeenCalled()
    })

    it('control: a name with a .. segment still warns and answers null', () => {
      const deps = { paths: dirs() }
      expect(readKnownFixes(deps, '../x', 'gog')).toBeNull()
      expect(warn).toHaveBeenCalledWith(
        expect.stringContaining('resolved outside the known-fixes directory')
      )
    })

    it('uses an exeOverride named ..patched.exe inside the install folder', () => {
      put(
        'local',
        'app1-gog.json',
        '{"title":"t","exeOverride":"..patched.exe"}'
      )
      const install = join(root, 'install')
      mkdirSync(install, { recursive: true })
      writeFileSync(join(install, '..patched.exe'), 'x')
      const deps = { paths: dirs() }
      expect(
        readKnownFixLaunchOverridesSync(deps, 'app1', 'gog', install)
          .exeOverride
      ).toEqual(resolve(install, '..patched.exe'))
      expect(warn).not.toHaveBeenCalled()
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

    describe('readKnownFixProfile against golden/reader (88-14)', () => {
      const cases = loadCases<ReaderCase>(CRATE, 'reader')
      const comparable = cases.filter((c) => c.steps.some(asksForProfile))

      it('compares every recorded case that asks for the tier-2 reader', () => {
        // anti-vacuity: the pairwise rows ask for it, so a comparison that skipped them would be hollow
        expect(comparable.length).toBeGreaterThanOrEqual(100)
      })

      it.each(comparable)('$id', async (c) => {
        const expected = wantReader(c)
        const got = await runReaderCase(c, 'readKnownFixProfile')
        c.steps.forEach((s, index) => {
          if (!asksForProfile(s)) return
          expect(got.answers[index]).toEqual(
            expected.result.steps[index]?.answers?.readKnownFixProfile
          )
        })
        expect(got.events).toEqual(
          expected.events.filter((e) => e.call === 'readKnownFixProfile')
        )
      })

      it('self-test: a planted mismatch (one expected profile altered in memory) fails the comparison', async () => {
        const derived = (x: ReaderCase): ReaderGolden => wantReader(x)
        const c = comparable.find((x) =>
          x.steps.some(
            (s, i) =>
              asksForProfile(s) &&
              derived(x).result.steps[i]?.answers?.readKnownFixProfile != null
          )
        )
        if (!c) throw new Error('no golden/reader case answers a profile')
        const expected = derived(c)
        const index = c.steps.findIndex(
          (s, i) =>
            asksForProfile(s) &&
            expected.result.steps[i]?.answers?.readKnownFixProfile != null
        )
        const got = await runReaderCase(c, 'readKnownFixProfile')
        const planted = JSON.parse(
          JSON.stringify(
            expected.result.steps[index]?.answers?.readKnownFixProfile
          )
        ) as Record<string, unknown>
        expect(got.answers[index]).toEqual(planted)
        planted['plantedKey'] = true
        expect(got.answers[index]).not.toEqual(planted)
      })
    })

    describe('readKnownFixLaunchOverridesSync against golden/launch_overrides (88-14)', () => {
      const SLICE = 'launch_overrides'
      const LAUNCH_FLOOR = 19

      type LaunchStep = (
        | { op: 'resolve'; installPath: string; exeOverride: string }
        | {
            op: 'overrides'
            appName: string
            runner: Runner
            installPath: string | null
          }
      ) & { seed?: SeedEntry[]; remove?: string[] }
      interface LaunchCase {
        id: string
        tree?: SeedEntry[]
        steps: LaunchStep[]
      }
      interface LaunchEvent {
        step: number
        level: 'info' | 'warning'
        text: string
      }
      interface LaunchGolden {
        result: {
          steps: Array<{
            op: string
            resolved?: string | null
            overrides?: { launchArgs: string[]; exeOverride: string | null }
          }>
        }
        events: LaunchEvent[]
      }

      // The tree every case starts from: the oracle's own layout (`knownFixLaunch.oracle.test.ts`).
      const BASE = '<HOME>/games'
      const TREE: SeedEntry[] = [
        { path: `${BASE}/install/bin/game.exe`, text: 'x' },
        { path: `${BASE}/outside/real.exe`, text: 'x' },
        { path: `${BASE}/outside.exe`, text: 'x' }
      ]
      /** The app a `resolve` step is run through: a tier-1 fix in the remote layer carrying its `exeOverride`. */
      const RESOLVE_APP = 'resolve-app'

      /** macOS prints `/private` in front of a real path the temp dir resolves through; no other host does. */
      const dropRealpathPrefix = <T>(value: T): T =>
        JSON.parse(JSON.stringify(value).split('/private<').join('<')) as T

      const golden = (id: string): LaunchGolden => {
        const dir = join(goldenDir(CRATE, SLICE), 'expected', id)
        return {
          result: JSON.parse(readFileSync(join(dir, 'result.json'), 'utf8')),
          events: JSON.parse(readFileSync(join(dir, 'events.json'), 'utf8'))
        }
      }

      /** What the twin answered per step and logged (a `resolve` step logs through the reader, so only its answer counts). */
      async function runLaunchCase(
        c: LaunchCase
      ): Promise<{ answers: unknown[]; events: LaunchEvent[] }> {
        return withEngineOracleProfile(
          async (profile) => {
            const deps = {
              paths: {
                ...profile.paths,
                bundledFixesPath: join(profile.home, 'public', 'fixes')
              }
            }
            const events: LaunchEvent[] = []
            let step = 0
            const record =
              (level: LaunchEvent['level']) =>
              (message: unknown): void => {
                events.push({ step, level, text: String(message) })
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
                    for (const path of s.remove ?? []) {
                      rmSync(expandPlaceholders(path, profile), {
                        recursive: true,
                        force: true
                      })
                    }
                    if (s.seed) seedProfile(profile, s.seed)
                    if (s.op === 'resolve') {
                      seedProfile(profile, [
                        fix('remote', RESOLVE_APP, 'gog', 1, {
                          title: 't',
                          exeOverride: s.exeOverride
                        })
                      ])
                    }
                    const got = readKnownFixLaunchOverridesSync(
                      deps,
                      s.op === 'resolve' ? RESOLVE_APP : s.appName,
                      s.op === 'resolve' ? 'gog' : s.runner,
                      s.installPath === null
                        ? undefined
                        : expandPlaceholders(s.installPath, profile)
                    )
                    answers.push(
                      s.op === 'resolve'
                        ? (got.exeOverride ?? null)
                        : {
                            launchArgs: got.launchArgs,
                            exeOverride: got.exeOverride ?? null
                          }
                    )
                  })
                })
            )
            return {
              answers: dropRealpathPrefix(normalisePaths(answers, profile)),
              events: dropRealpathPrefix(normalisePaths(events, profile))
            }
          },
          { seed: [...TREE, ...(c.tree ?? [])] }
        )
      }

      const cases = loadCases<LaunchCase>(CRATE, SLICE)

      it('visits every recorded case, and both kinds of step are among them', () => {
        expect(cases.length).toBeGreaterThanOrEqual(LAUNCH_FLOOR)
        const ops = new Set(cases.flatMap((c) => c.steps.map((s) => s.op)))
        expect([...ops].sort()).toEqual(['overrides', 'resolve'])
      })

      it.each(cases)('$id', async (c) => {
        const expected = golden(c.id)
        const got = await runLaunchCase(c)
        c.steps.forEach((s, index) => {
          const want = expected.result.steps[index]
          expect(got.answers[index]).toEqual(
            s.op === 'resolve' ? want?.resolved : want?.overrides
          )
        })
        // Only an `overrides` step's own log lines are the golden's: a `resolve` step is run through the reader.
        const overridesSteps = new Set(
          c.steps.flatMap((s, i) => (s.op === 'overrides' ? [i] : []))
        )
        expect(got.events.filter((e) => overridesSteps.has(e.step))).toEqual(
          expected.events.filter((e) => overridesSteps.has(e.step))
        )
      })

      it('self-test: a planted mismatch (one expected exe override altered in memory) fails the comparison', async () => {
        const id =
          'knownFixLaunch--readknownfixlaunchoverrides-returns-launchargs-and-a-resolved-exeoverride'
        const c = cases.find((x) => x.id === id)
        if (!c) throw new Error(`${id} is missing from golden/launch_overrides`)
        const want = golden(id).result.steps[0]?.overrides
        const got = await runLaunchCase(c)
        const planted = JSON.parse(JSON.stringify(want)) as {
          exeOverride: string
        }
        expect(got.answers[0]).toEqual(planted)
        planted.exeOverride = `${planted.exeOverride}-planted`
        expect(got.answers[0]).not.toEqual(planted)
      })
    })

    describe('lastEnvOption against golden/overlay_install (88-14)', () => {
      const ID = 'knownFixOverlays--env-helpers-lastenvoption-last-match-wins'
      interface EnvStep {
        op: string
        options: Array<{ key: string; value: string }> | null
        key: string
        result: string | null
      }
      const steps = (): EnvStep[] =>
        (
          JSON.parse(
            readFileSync(
              join(
                goldenDir(CRATE, 'overlay_install'),
                'expected',
                ID,
                'result.json'
              ),
              'utf8'
            )
          ) as { steps: EnvStep[] }
        ).steps

      it('answers what the golden recorded, an absent options list included', () => {
        const recorded = steps()
        expect(recorded.length).toBeGreaterThanOrEqual(2)
        for (const s of recorded) {
          expect(s.op).toBe('lastEnvOption')
          expect(lastEnvOption(s.options ?? undefined, s.key) ?? null).toEqual(
            s.result
          )
        }
      })

      it('self-test: a planted mismatch (one expected value altered in memory) fails the comparison', () => {
        const first = steps()[0]
        if (!first) throw new Error('the golden has no first step')
        const got = lastEnvOption(first.options ?? undefined, first.key)
        expect(got).toEqual(first.result)
        expect(got).not.toEqual(`${first.result}-planted`)
      })
    })

    describe('the pure env helpers against golden/overlay_install', () => {
      const OVERLAY_FORMAT =
        'knownFixOverlays--env-helpers-formatknownfixenvline-logknownfixenv'
      const OVERLAY_WITH_ENV =
        'knownFixOverlays--env-helpers-withknownfixenv-appends-without-mutating'

      interface OverlayStep {
        op: string
        label?: string
        entries?: Array<{ key: string; value: string; source: string }>
        settings?: unknown
        env?: Record<string, string>
        result?: unknown
        isTheSameObject?: boolean
        originalOptionCountAfter?: number | null
        originalOptionCountBefore?: number | null
      }
      interface OverlayGolden {
        result: { steps: OverlayStep[] }
        events: Array<{
          step: number
          level: string
          prefix: string
          text: string
        }>
      }
      const golden = (id: string): OverlayGolden => {
        const dir = join(goldenDir(CRATE, 'overlay_install'), 'expected', id)
        return {
          result: JSON.parse(readFileSync(join(dir, 'result.json'), 'utf8')),
          events: JSON.parse(readFileSync(join(dir, 'events.json'), 'utf8'))
        }
      }

      it('the two cases are in the committed cases.json', () => {
        const ids = loadCases(CRATE, 'overlay_install').map((c) => c.id)
        expect(ids).toContain(OVERLAY_FORMAT)
        expect(ids).toContain(OVERLAY_WITH_ENV)
      })

      it('formatKnownFixEnvLine and logKnownFixEnv answer and log what the golden recorded', () => {
        const expected = golden(OVERLAY_FORMAT)
        const info = jest.spyOn(logger, 'logInfo').mockImplementation(() => {
          return undefined
        })
        try {
          const logged: Array<{ step: number; text: string; prefix: string }> =
            []
          let index = 0
          info.mockImplementation((message: unknown, prefix?: unknown) => {
            logged.push({
              step: index,
              text: String(message),
              prefix: String(prefix)
            })
          })
          expected.result.steps.forEach((s, i) => {
            index = i
            const entries = s.entries ?? []
            if (s.op === 'formatLine') {
              expect(formatKnownFixEnvLine(entries)).toEqual(s.result)
            } else if (s.op === 'logLine') {
              expect(
                logKnownFixEnv(s.label ?? '', entries, LogPrefix.Backend)
              ).toEqual(s.result)
            } else {
              throw new Error(`unexpected op ${s.op} in ${OVERLAY_FORMAT}`)
            }
          })
          expect(logged).toEqual(
            expected.events.map((e) => ({
              step: e.step,
              text: e.text,
              prefix: e.prefix
            }))
          )
          // anti-vacuity: the golden holds a truncated value and a logged line
          expect(String(expected.result.steps[1]?.result)).toContain('... (')
          expect(logged.length).toBeGreaterThanOrEqual(1)
        } finally {
          info.mockRestore()
        }
      })

      it('withKnownFixEnv answers what the golden recorded and never mutates its input', () => {
        const expected = golden(OVERLAY_WITH_ENV)
        expect(expected.result.steps.length).toBeGreaterThanOrEqual(2)
        for (const s of expected.result.steps) {
          const settings = s.settings as GameSettings
          const before = settings.enviromentOptions?.length ?? null
          const out = withKnownFixEnv(settings, s.env ?? {})
          expect(out).toEqual(s.result)
          expect(out === settings).toBe(s.isTheSameObject)
          expect(settings.enviromentOptions?.length ?? null).toBe(
            s.originalOptionCountAfter
          )
          expect(before).toBe(s.originalOptionCountBefore)
        }
      })

      it('self-test: a planted mismatch (one expected value altered in memory) fails the comparison', () => {
        const expected = golden(OVERLAY_WITH_ENV)
        const s = expected.result.steps[1]
        if (!s) throw new Error('the golden has no second step')
        const out = withKnownFixEnv(s.settings as GameSettings, s.env ?? {})
        const planted = JSON.parse(JSON.stringify(s.result)) as {
          enviromentOptions: Array<{ key: string; value: string }>
        }
        expect(out).toEqual(planted)
        const last =
          planted.enviromentOptions[planted.enviromentOptions.length - 1]
        if (!last) throw new Error('the golden answered no options')
        last.value = `${last.value}-planted`
        expect(out).not.toEqual(planted)
      })
    })
  }
)
