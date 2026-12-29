/**
 * First-ever test coverage for meta/downloadHelperBinaries.ts
 * (Phase 34.9 Plan 06). This module was never previously imported under
 * Jest -- every prior meta/ test that referenced it (e.g.
 * meta/__tests__/buildRunnersOnedir.test.ts) read it as TEXT via
 * readFileSync, specifically because importing it would have executed its
 * trailing `void main()` and started a real network download. Plan 06's
 * own entrypoint guard (`if (!process.env.JEST_WORKER_ID)`) is what makes a
 * real import possible here for the first time.
 *
 * `child_process`'s spawn, `fs/promises`' write surface, and global `fetch`
 * are mocked at the module boundary -- no test in this file touches the
 * network or writes under public/bin. The digest/sentinel/traversal/chmod
 * controls Task 1 added and the __darwin_layout freshness marker Task 2
 * added are driven directly through the module's own exports
 * (downloadOnedirAsset/compareDownloadedTags/storeDownloadedTags/
 * darwinLayoutMarker/computeLayoutMarker), asserting on the mocked
 * spawn/fs calls rather than on source text -- the argv-form and
 * single-chmod claims are behavioural, and a source-text assertion could be
 * satisfied by a comment that never runs.
 */
import { readFileSync } from 'fs'
import { EventEmitter } from 'events'
import { isAbsolute, join, resolve } from 'path'

import { archiveName } from '../buildRunnersOnedir'
import { downloadTags } from '../releaseTags'

// A fixed, precomputed fixture pair (sha256 of the literal string below --
// verified independently via `shasum -a 256`) so the mocked digests module
// factory never needs to reference an out-of-scope variable (Jest's
// babel-plugin-jest-hoist only allows `mock`-prefixed references there).
const FIXTURE_CONTENT = 'FIXTURE-ARCHIVE-BYTES'
const FIXTURE_DIGEST =
  'c47280f410b8d718a49814cca588a0b52ee2aabc44e759a985cfdbda1ebd1fa0'
const FIXTURE_BUFFER = Buffer.from(FIXTURE_CONTENT)
// A different buffer -> a different (but also independently real) sha256,
// used to drive the digest-mismatch case.
const MISMATCHED_BUFFER = Buffer.from('MISMATCHED-BYTES')

// Named `mock*` so babel-plugin-jest-hoist allows it inside the
// jest.mock('../runnersOnedirDigests.json', ...) factory below (same
// constraint as FIXTURE_DIGEST's comment above). Reused directly by the
// darwinLayoutMarker()-blind-to-runId test in the
// 'computeLayoutMarker (darwinLayoutMarker sensitivity, mutation-proof)'
// block so that test computes its expectation from the SAME object the
// mocked module exposes, rather than a hand-retyped copy that could drift.
//
// Phase 34.18 retired the macOS x64 leg -- three arm64-only keys remain.
// legendary/arm64 is now the dedicated SENTINEL fixture (its digest entry
// is left as the real PENDING-CI-PUBLISH sentinel); gogdl/nile arm64 get
// the FIXTURE_DIGEST so a full digest-verified extraction can still be
// driven for the argv-form/chmod/traversal tests below.
const mockOnedirDigests = {
  'legendary_macOS_arm64_onedir.tar.gz': 'PENDING-CI-PUBLISH',
  'gogdl_macOS_arm64_onedir.tar.gz':
    'c47280f410b8d718a49814cca588a0b52ee2aabc44e759a985cfdbda1ebd1fa0',
  'nile_macOS_arm64_onedir.tar.gz':
    'c47280f410b8d718a49814cca588a0b52ee2aabc44e759a985cfdbda1ebd1fa0'
}

jest.mock('child_process', () => ({
  spawn: jest.fn()
}))

jest.mock('fs/promises', () => ({
  chmod: jest.fn().mockResolvedValue(undefined),
  mkdir: jest.fn().mockResolvedValue(undefined),
  readFile: jest.fn().mockResolvedValue('{}'),
  rm: jest.fn().mockResolvedValue(undefined),
  stat: jest.fn().mockResolvedValue({ mode: 0o644 }),
  writeFile: jest.fn().mockResolvedValue(undefined)
}))

// legendary/arm64 is the dedicated SENTINEL fixture (its digest entry is
// left as the real PENDING-CI-PUBLISH sentinel); every other combo gets the
// FIXTURE_DIGEST so a full digest-verified extraction can be driven for the
// argv-form/chmod/traversal tests below.
jest.mock('../runnersOnedirDigests.json', () => ({
  layout: 'onedir-v1',
  runId: 'MOCK-RUN-ID',
  digests: mockOnedirDigests
}))

import { spawn } from 'child_process'
import { chmod, mkdir, readFile, rm, stat, writeFile } from 'fs/promises'

import {
  compareDownloadedTags,
  computeLayoutMarker,
  darwinLayoutMarker,
  downloadGogdl,
  downloadLegendary,
  downloadNile,
  downloadOnedirAsset,
  storeDownloadedTags,
  toTarPathOperand
} from '../downloadHelperBinaries'

// The SAME object reference downloadHelperBinaries.ts imports (ES module
// singleton, intercepted by jest.mock above) -- mutated in place by the
// digest-mismatch null-runId test below to drive that branch without
// restructuring the file's static jest.mock factory.
import runnersOnedirDigestsMockedRaw from '../runnersOnedirDigests.json'
import { at } from './fixtures/indexed'
const runnersOnedirDigestsMocked = runnersOnedirDigestsMockedRaw as {
  runId?: string | null
}

const mockedSpawn = spawn as unknown as jest.Mock
const mockedChmod = chmod as jest.Mock
const mockedMkdir = mkdir as jest.Mock
const mockedReadFile = readFile as jest.Mock
const mockedRm = rm as jest.Mock
const mockedStat = stat as jest.Mock
const mockedWriteFile = writeFile as jest.Mock

const mockedFetch = jest.fn()

;(global as any).fetch = mockedFetch

// Structural source-text assertion for the unchanged-platform/comet
// regressions below -- their point is that specific literals SURVIVED an
// edit, which is exactly what a text read (not a mocked import) proves.
const DOWNLOAD_HELPER_BINARIES_SOURCE = readFileSync(
  join(__dirname, '..', 'downloadHelperBinaries.ts'),
  'utf-8'
)
const RUNNERS_ONEDIR_DIGESTS_SOURCE = JSON.parse(
  readFileSync(join(__dirname, '..', 'runnersOnedirDigests.json'), 'utf-8')
) as { layout: string; runId?: string | null; digests: Record<string, string> }

class FakeChildProcess extends EventEmitter {
  stdout = new EventEmitter()
  stderr = new EventEmitter()
}

/** Queues the NEXT spawn() call to emit the given stdout text and exit code. */
function queueSpawnResult(stdoutText: string, code = 0) {
  mockedSpawn.mockImplementationOnce(() => {
    const child = new FakeChildProcess()
    process.nextTick(() => {
      if (stdoutText) child.stdout.emit('data', Buffer.from(stdoutText))
      child.emit('close', code)
    })
    return child
  })
}

function mockFetchOnce(status: number, body: Buffer) {
  mockedFetch.mockResolvedValueOnce({
    status,
    arrayBuffer: async () =>
      body.buffer.slice(body.byteOffset, body.byteOffset + body.byteLength)
  })
}

// Safe entry listing for a successful nile/arm64 extraction.
const SAFE_NILE_ENTRIES = 'nile/\nnile/nile\nnile/_internal/lib.so\n'

// quick 260923-tip Layer 1 fix: resolveRunnerTargetPlatform() (imported
// transitively by downloadHelperBinaries.ts) defaults to the HOST platform
// (win32 on this box) absent an explicit env override. None of the
// PRE-EXISTING tests below know about this -- they were all written when
// darwin onedir sourcing was unconditional -- so every test in this file is
// pinned to darwin-target behaviour by default here, preserving their
// original assertions unchanged. The new win32-target tests further down
// override this within their own test body.
const RUNNER_TARGET_ENV = 'GAMELIB_RUNNER_TARGET_PLATFORM'
let previousRunnerTargetEnv: string | undefined

beforeEach(() => {
  jest.clearAllMocks()
  mockedStat.mockResolvedValue({ mode: 0o644 })
  mockedReadFile.mockResolvedValue('{}')
  previousRunnerTargetEnv = process.env[RUNNER_TARGET_ENV]
  process.env[RUNNER_TARGET_ENV] = 'darwin'
})

afterEach(() => {
  if (previousRunnerTargetEnv === undefined) {
    delete process.env[RUNNER_TARGET_ENV]
  } else {
    process.env[RUNNER_TARGET_ENV] = previousRunnerTargetEnv
  }
})

describe('downloadOnedirAsset', () => {
  describe('digest gate', () => {
    it('throws naming the filename and both digests on a sha256 mismatch, writes/spawns nothing', async () => {
      mockFetchOnce(200, MISMATCHED_BUFFER)

      let thrown: Error | undefined
      try {
        await downloadOnedirAsset('nile', 'arm64')
      } catch (error) {
        thrown = error as Error
      }

      expect(thrown).toBeDefined()
      expect(thrown?.message).toContain('nile_macOS_arm64_onedir.tar.gz')
      expect(thrown?.message).toContain(FIXTURE_DIGEST) // expected
      const actualMismatchedDigest =
        '080af560ed8126465ef9b0e44aa79de11fb529a5792b209f0936379748455b50'
      expect(thrown?.message).toContain(actualMismatchedDigest) // actual
      expect(mockedWriteFile).not.toHaveBeenCalled()
      expect(mockedSpawn).not.toHaveBeenCalled()
    })

    // D-11: the mismatch throw names the pinned source run (or explains its
    // absence) without weakening the gate -- both new tests re-assert the
    // write/spawn refusal, not just the message text.
    it('D-11: with a pinned runId, the mismatch message also names the run and instructs to re-pin from it', async () => {
      mockFetchOnce(200, MISMATCHED_BUFFER)

      let thrown: Error | undefined
      try {
        await downloadOnedirAsset('nile', 'arm64')
      } catch (error) {
        thrown = error as Error
      }

      expect(thrown).toBeDefined()
      // Prefix stays byte-identical -- other tests and the live gate's
      // D-12(b) corruption proof read this exact substring.
      expect(thrown?.message).toContain(
        'refusing to write anything under public/bin'
      )
      expect(thrown?.message).toContain('MOCK-RUN-ID')
      expect(thrown?.message).toContain('re-pin from run')
      expect(mockedWriteFile).not.toHaveBeenCalled()
      expect(mockedSpawn).not.toHaveBeenCalled()
    })

    it('D-11: with runId null, the mismatch message explains no source run is pinned and names pnpm pin:runner-digests, without printing the literal "null" or "undefined" as a run id', async () => {
      const previousRunId = runnersOnedirDigestsMocked.runId
      runnersOnedirDigestsMocked.runId = null
      try {
        mockFetchOnce(200, MISMATCHED_BUFFER)

        let thrown: Error | undefined
        try {
          await downloadOnedirAsset('nile', 'arm64')
        } catch (error) {
          thrown = error as Error
        }

        expect(thrown).toBeDefined()
        expect(thrown?.message).toContain(
          'refusing to write anything under public/bin'
        )
        expect(thrown?.message).toContain('no source run is pinned')
        expect(thrown?.message).toContain('pnpm pin:runner-digests')
        expect(thrown?.message).not.toMatch(/re-pin from run null\b/)
        expect(thrown?.message).not.toMatch(/re-pin from run undefined\b/)
        expect(mockedWriteFile).not.toHaveBeenCalled()
        expect(mockedSpawn).not.toHaveBeenCalled()
      } finally {
        runnersOnedirDigestsMocked.runId = previousRunId
      }
    })
  })

  describe('sentinel gate', () => {
    it('throws naming the file and the fill-in procedure for a PENDING-CI-PUBLISH digest, without ever fetching', async () => {
      let thrown: Error | undefined
      try {
        await downloadOnedirAsset('legendary', 'arm64')
      } catch (error) {
        thrown = error as Error
      }

      expect(thrown).toBeDefined()
      expect(thrown?.message).toContain('legendary_macOS_arm64_onedir.tar.gz')
      expect(thrown?.message).toContain('PENDING-CI-PUBLISH')
      expect(thrown?.message).toContain('pin:runner-digests')
      expect(thrown?.message).toContain('34.18')
      // Todo 2026-10-05: the dispatch instruction must name the ref the
      // workflow will actually run from -- the one carrying the
      // meta/releaseTags.ts being pinned -- not an unqualified "default
      // branch" that the workflow's old ref guard refused outright.
      expect(thrown?.message).toContain('build-runners-onedir-macos.yml')
      expect(thrown?.message).toContain('meta/releaseTags.ts')
      expect(mockedFetch).not.toHaveBeenCalled()
      expect(mockedSpawn).not.toHaveBeenCalled()
    })
  })

  describe('traversal gate', () => {
    it.each([
      ['an absolute path', 'nile/\n/etc/evil\n'],
      ['a parent-traversal path', 'nile/\n../evil\n'],
      ['an entry outside the runner prefix', 'nile/\nother/file\n'],
      // Windows bsdtar lists with CRLF: a trailing `..` segment must still
      // be caught, not survive as `..\r` (quick-260922-txw).
      ['a trailing-.. entry in a CRLF listing', 'nile/\r\nnile/..\r\n']
    ])('throws before extraction for %s', async (_label, listing) => {
      mockFetchOnce(200, FIXTURE_BUFFER)
      queueSpawnResult(listing, 0)

      await expect(downloadOnedirAsset('nile', 'arm64')).rejects.toThrow()
      // Only the -tzf listing call happened -- extraction (-xzf) never ran.
      expect(mockedSpawn).toHaveBeenCalledTimes(1)
    })
  })

  describe('argv-form spawn (T-34.9-03)', () => {
    it('invokes tar with an argument array and no shell option, for both list and extract', async () => {
      mockFetchOnce(200, FIXTURE_BUFFER)
      queueSpawnResult(SAFE_NILE_ENTRIES, 0) // -tzf
      queueSpawnResult('', 0) // -xzf

      await downloadOnedirAsset('nile', 'arm64')

      expect(mockedSpawn).toHaveBeenCalledTimes(2)
      for (const call of mockedSpawn.mock.calls) {
        const [command, args, options] = call
        expect(command).toBe('tar')
        expect(Array.isArray(args)).toBe(true)
        expect(
          (options as Record<string, unknown> | undefined)?.shell
        ).toBeUndefined()
      }
      const [, listArgs] = mockedSpawn.mock.calls[0]
      expect(listArgs).toEqual(['-tzf', 'nile_macOS_arm64_onedir.tar.gz'])
      const [, extractArgs] = mockedSpawn.mock.calls[1]
      expect(extractArgs[0]).toBe('-xzf')
      expect(extractArgs[2]).toBe('-C')
    })
  })

  // The Windows install-deps failure (todo
  // 2026-09-17-windows-release-leg-dies-in-install-deps-tar-reads-c-as-a-
  // remote-host): GNU tar parses a drive-lettered ARCHIVE operand
  // (`C:\Users\...\x.tar.gz`) as a `host:path` remote spec and tries to
  // connect to host `C`. These pins are the ONLY detector of that defect in
  // the repo: measured 2026-09-21, macOS bsdtar 3.5.3 does NOT remote-parse a
  // colon-bearing path, so no EXECUTED test on this host can go red for it.
  // A pin that is green either side of the defect proves nothing -- each
  // assertion below was observed RED against the pre-fix argv.
  describe('drive-letter-safe tar argv (Windows install-deps)', () => {
    it('passes a bare basename as the -f operand with cwd set to the archive directory, for BOTH the list and the extract call', async () => {
      mockFetchOnce(200, FIXTURE_BUFFER)
      queueSpawnResult(SAFE_NILE_ENTRIES, 0) // -tzf
      queueSpawnResult('', 0) // -xzf

      await downloadOnedirAsset('nile', 'arm64')

      // The path writeFile was actually handed. The rewrite must still name
      // this exact file -- only decomposed into cwd + basename.
      const writtenPath = mockedWriteFile.mock.calls[0][0] as string
      expect(writtenPath).toContain('nile_macOS_arm64_onedir.tar.gz')
      expect(isAbsolute(writtenPath)).toBe(true)

      expect(mockedSpawn).toHaveBeenCalledTimes(2)
      for (const call of mockedSpawn.mock.calls) {
        const [, args, options] = call as [
          string,
          string[],
          Record<string, unknown> | undefined
        ]
        // No separator, no colon -- nothing GNU tar can read as `host:path`.
        expect(args[1]).toMatch(/^[^/\\:]+$/)
        expect(args[1]).toBe('nile_macOS_arm64_onedir.tar.gz')

        const cwd = options?.cwd
        expect(typeof cwd).toBe('string')
        expect(isAbsolute(cwd as string)).toBe(true)
        // Behaviour preservation: cwd + basename must reconstruct the file
        // the download actually wrote.
        expect(join(String(cwd), at(args, 1, 'tar args'))).toBe(writtenPath)
      }

      const [, extractArgs] = mockedSpawn.mock.calls[1] as [string, string[]]
      const dashCIndex = extractArgs.indexOf('-C')
      expect(dashCIndex).toBeGreaterThan(-1)
      const destOperand = at(extractArgs, dashCIndex + 1, 'extract args')
      // `-C` is a chdir target, NOT remote-parsed (that is exactly what
      // --force-local overrides, and it overrides the archive name only), so
      // it stays ABSOLUTE deliberately: cwd now points at tmpdir(), and a
      // repo-relative destDir would silently relocate the extraction out of
      // public/bin. It is ALSO run through toTarPathOperand() -- a separate
      // GNU-tar --unquote escape-sequence hazard (see extractTarGz's
      // docblock), not the drive-letter remote-parsing one above -- so on a
      // POSIX host (where toTarPathOperand is a no-op) this equals the plain
      // resolve() form, and on Windows it equals that same path with
      // backslashes converted to forward slashes.
      expect(isAbsolute(destOperand)).toBe(true)
      expect(destOperand).toBe(
        toTarPathOperand(resolve(join('public', 'bin', 'arm64', 'darwin')))
      )
    })
  })

  describe('toTarPathOperand (pure, GNU-tar --unquote escape-sequence fix)', () => {
    it('converts a win32-shaped absolute path to forward slashes when handed the win32 separator', () => {
      expect(toTarPathOperand('C:\\x\\public\\bin\\arm64\\darwin', '\\')).toBe(
        'C:/x/public/bin/arm64/darwin'
      )
    })

    it('leaves a POSIX-shaped path unchanged when handed the POSIX separator', () => {
      expect(toTarPathOperand('/x/public/bin/arm64/darwin', '/')).toBe(
        '/x/public/bin/arm64/darwin'
      )
    })

    it('is a no-op for a path with no separator characters at all, regardless of separator', () => {
      expect(toTarPathOperand('singlesegment', '\\')).toBe('singlesegment')
    })

    // Mutation-proof (not an executed self-test -- see PLAN's Task/report
    // instructions): with toTarPathOperand temporarily replaced by an
    // identity function (`(p) => p`), the FIRST test in this block goes RED
    // -- `Expected: "C:/x/public/bin/arm64/darwin"`, `Received:
    // "C:\\x\\public\\bin\\arm64\\darwin"` -- proving the assertion actually
    // depends on the conversion rather than being vacuously true. Restoring
    // the real implementation returns it to green. Recorded verbatim in the
    // 260922-txw SUMMARY rather than left as a permanent skipped mutant.
  })

  describe('no recursive chmod', () => {
    it('chmods exactly once, targeting the top-level {runner}/{runner} entry', async () => {
      mockFetchOnce(200, FIXTURE_BUFFER)
      queueSpawnResult(SAFE_NILE_ENTRIES, 0)
      queueSpawnResult('', 0)
      mockedStat.mockResolvedValue({ mode: 0o644 }) // no exec bit -> chmod required

      await downloadOnedirAsset('nile', 'arm64')

      expect(mockedChmod).toHaveBeenCalledTimes(1)
      expect(mockedChmod).toHaveBeenCalledWith(
        join('public', 'bin', 'arm64', 'darwin', 'nile', 'nile'),
        '755'
      )
    })

    it('does not chmod at all when the exec bit is already set', async () => {
      mockFetchOnce(200, FIXTURE_BUFFER)
      queueSpawnResult(SAFE_NILE_ENTRIES, 0)
      queueSpawnResult('', 0)
      mockedStat.mockResolvedValue({ mode: 0o755 })

      await downloadOnedirAsset('nile', 'arm64')

      expect(mockedChmod).not.toHaveBeenCalled()
    })
  })

  describe('cleanup and destination handling', () => {
    it('removes any stale finalDir before extracting and always cleans up the temp archive', async () => {
      mockFetchOnce(200, FIXTURE_BUFFER)
      queueSpawnResult(SAFE_NILE_ENTRIES, 0)
      queueSpawnResult('', 0)

      await downloadOnedirAsset('nile', 'arm64')

      expect(mockedRm).toHaveBeenCalledWith(
        join('public', 'bin', 'arm64', 'darwin', 'nile'),
        { recursive: true, force: true }
      )
      expect(mockedMkdir).toHaveBeenCalledWith(
        join('public', 'bin', 'arm64', 'darwin'),
        { recursive: true }
      )
      // The temp archive itself is always cleaned up (finally block).
      const tempCleanupCalls = mockedRm.mock.calls.filter(
        (call) =>
          (call[1] as Record<string, unknown>)?.force === true &&
          !(call[1] as Record<string, unknown>)?.recursive
      )
      expect(tempCleanupCalls.length).toBeGreaterThanOrEqual(1)
    })
  })
})

describe('filename contract', () => {
  it('meta/runnersOnedirDigests.json has exactly the archiveName() set for all 3 runners x 1 arch (arm64 -- Phase 34.18 retired macOS x64)', () => {
    const runners = ['legendary', 'gogdl', 'nile'] as const
    const arches = ['arm64'] as const
    const expectedKeys = runners
      .flatMap((runner) => arches.map((arch) => archiveName(runner, arch)))
      .sort()
    expect(Object.keys(RUNNERS_ONEDIR_DIGESTS_SOURCE.digests).sort()).toEqual(
      expectedKeys
    )
  })

  it.each([
    ['gogdl', 'arm64'],
    ['nile', 'arm64']
  ] as const)(
    // legendary/arm64 is excluded here -- it is the dedicated sentinel
    // fixture (see mockOnedirDigests above) and is covered by the
    // sentinel-gate test instead of a full download flow.
    'downloadOnedirAsset(%s, %s) requests the archiveName() filename from the GameLib rolling release',
    async (runner, arch) => {
      mockFetchOnce(200, FIXTURE_BUFFER)
      queueSpawnResult(`${runner}/\n${runner}/${runner}\n`, 0)
      queueSpawnResult('', 0)

      await downloadOnedirAsset(runner, arch)

      const filename = archiveName(runner, arch)
      expect(mockedFetch).toHaveBeenCalledWith(
        expect.stringContaining(filename),
        expect.anything()
      )
      expect(mockedFetch).toHaveBeenCalledWith(
        expect.stringContaining(
          'https://github.com/grayson-mitchell/GameLib/releases/download/runners-onedir-macos/'
        ),
        expect.anything()
      )
    }
  )

  it("legendary/arm64's sentinel-gate error also names its archiveName() filename (proves it too was derived via archiveName)", async () => {
    let thrown: Error | undefined
    try {
      await downloadOnedirAsset('legendary', 'arm64')
    } catch (error) {
      thrown = error as Error
    }
    expect(thrown?.message).toContain(archiveName('legendary', 'arm64'))
  })
})

describe('34.18-02: six-to-three digest key reduction is non-vacuous', () => {
  // Reads the REAL meta/runnersOnedirDigests.json from disk via
  // RUNNERS_ONEDIR_DIGESTS_SOURCE (readFileSync + JSON.parse, defined at the
  // top of this file), deliberately bypassing the jest.mock('../
  // runnersOnedirDigests.json', ...) module mock above -- the mock always
  // reflects mockOnedirDigests, never the on-disk file, so it cannot prove
  // anything about the real reduction. This block was run against HEAD's
  // six-key manifest BEFORE the reduction landed and observed FAILING
  // (quoted verbatim in 34.18-02-SUMMARY.md); an assertion that cannot
  // distinguish the six-key manifest from the three-key one proves nothing.
  it('digests has exactly 3 keys, all ending _macOS_arm64_onedir.tar.gz, none containing x86_64', () => {
    const keys = Object.keys(RUNNERS_ONEDIR_DIGESTS_SOURCE.digests)
    expect(keys).toHaveLength(3)
    for (const key of keys) {
      expect(key.endsWith('_macOS_arm64_onedir.tar.gz')).toBe(true)
      expect(key).not.toContain('x86_64')
    }
  })

  it('the key set equals exactly the three expected arm64 literals', () => {
    const keys = Object.keys(RUNNERS_ONEDIR_DIGESTS_SOURCE.digests).sort()
    expect(keys).toEqual(
      [
        'legendary_macOS_arm64_onedir.tar.gz',
        'gogdl_macOS_arm64_onedir.tar.gz',
        'nile_macOS_arm64_onedir.tar.gz'
      ].sort()
    )
  })
})

describe('regression: win32/linux sourcing unchanged for legendary/gogdl/nile', () => {
  it.each([
    'legendary_linux_x64',
    'legendary_linux_arm64',
    'legendary_windows_x64.exe',
    'legendary_windows_arm64.exe',
    'gogdl_linux_x86_64',
    'gogdl_linux_arm64',
    'gogdl_windows_x86_64.exe',
    'gogdl_windows_arm64.exe',
    'nile_linux_x86_64',
    'nile_linux_arm64',
    'nile_windows_x86_64.exe'
  ])('still contains the literal %s', (literal) => {
    expect(DOWNLOAD_HELPER_BINARIES_SOURCE).toContain(literal)
  })

  // 2026-10-05 (phase 34.18 review): matched the bare token, whatever quotes
  // or template syntax surround it. The previous form only rejected a
  // trailing single quote, so `"legendary_macOS_x86_64"` or a template
  // literal passed. The arm64 token is allowed only as the onedir archive
  // name's prefix.
  it('no *_macOS_x86_64/*_macOS_arm64 literal remains for legendary/gogdl/nile', () => {
    for (const runner of ['legendary', 'gogdl', 'nile']) {
      expect(DOWNLOAD_HELPER_BINARIES_SOURCE).not.toMatch(
        new RegExp(`${runner}_macOS_x86_64`)
      )
      expect(DOWNLOAD_HELPER_BINARIES_SOURCE).not.toMatch(
        new RegExp(`${runner}_macOS_arm64(?!_onedir)`)
      )
    }
  })
})

describe('regression: comet/epic-integration untouched', () => {
  it.each([
    'comet-aarch64-apple-darwin',
    'comet-x86_64-unknown-linux-gnu',
    'comet-aarch64-unknown-linux-gnu',
    'comet-x86_64-pc-windows-msvc.exe',
    'comet-aarch64-pc-windows-msvc.exe',
    'GalaxyCommunication-dummy.exe',
    'EpicGamesLauncher.exe'
  ])('still contains the literal %s', (literal) => {
    expect(DOWNLOAD_HELPER_BINARIES_SOURCE).toContain(literal)
  })

  it('no longer contains the darwin x64 comet key (quick-260901-i8i: Intel Mac support dropped)', () => {
    expect(DOWNLOAD_HELPER_BINARIES_SOURCE).not.toContain(
      'comet-x86_64-apple-darwin'
    )
  })
})

describe('freshness: compareDownloadedTags + __darwin_layout', () => {
  it('returns [legendary, gogdl, nile] when __darwin_layout is absent even though every RELEASE_TAGS value matches (state of every existing checkout today)', async () => {
    mockedReadFile.mockResolvedValueOnce(JSON.stringify({ ...downloadTags() }))

    const result = await compareDownloadedTags()

    expect(result).toEqual(['legendary', 'gogdl', 'nile'])
  })

  it('returns [] when every RELEASE_TAGS value matches AND __darwin_layout matches darwinLayoutMarker()', async () => {
    const marker = darwinLayoutMarker()
    mockedReadFile.mockResolvedValueOnce(
      JSON.stringify({ ...downloadTags(), __darwin_layout: marker })
    )

    const result = await compareDownloadedTags()

    expect(result).toEqual([])
  })

  it('leaves the pre-existing per-binary RELEASE_TAGS comparison unchanged when __darwin_layout matches', async () => {
    const marker = darwinLayoutMarker()
    mockedReadFile.mockResolvedValueOnce(
      JSON.stringify({
        ...downloadTags(),
        legendary: 'stale-tag',
        __darwin_layout: marker
      })
    )

    const result = await compareDownloadedTags()

    expect(result).toEqual(['legendary'])
  })

  it('the real committed public/bin/.release_tags still parses without throwing and yields the three onedir runners', async () => {
    const realReleaseTags = readFileSync(
      join(__dirname, '..', '..', 'public', 'bin', '.release_tags'),
      'utf-8'
    )
    mockedReadFile.mockResolvedValueOnce(realReleaseTags)

    const result = await compareDownloadedTags()

    expect(result.sort()).toEqual(['gogdl', 'legendary', 'nile'])
  })

  it('storeDownloadedTags writes RELEASE_TAGS plus __darwin_layout', async () => {
    await storeDownloadedTags()

    expect(mockedWriteFile).toHaveBeenCalledWith(
      'public/bin/.release_tags',
      JSON.stringify({
        ...downloadTags(),
        __darwin_layout: darwinLayoutMarker()
      })
    )
  })
})

describe('runner target platform scoping (quick 260923-tip Layer 1 fix)', () => {
  it('target win32: compareDownloadedTags does NOT add legendary/gogdl/nile purely because __darwin_layout is absent', async () => {
    process.env[RUNNER_TARGET_ENV] = 'win32'
    mockedReadFile.mockResolvedValueOnce(JSON.stringify({ ...downloadTags() }))

    const result = await compareDownloadedTags()

    expect(result).toEqual([])
  })

  it('target darwin: compareDownloadedTags still adds legendary/gogdl/nile when __darwin_layout is absent (no-regression pin)', async () => {
    process.env[RUNNER_TARGET_ENV] = 'darwin'
    mockedReadFile.mockResolvedValueOnce(JSON.stringify({ ...downloadTags() }))

    const result = await compareDownloadedTags()

    expect(result).toEqual(['legendary', 'gogdl', 'nile'])
  })

  it('target win32: storeDownloadedTags writes every RELEASE_TAGS key and does NOT write a __darwin_layout key', async () => {
    process.env[RUNNER_TARGET_ENV] = 'win32'

    await storeDownloadedTags()

    expect(mockedWriteFile).toHaveBeenCalledWith(
      'public/bin/.release_tags',
      JSON.stringify({ ...downloadTags() })
    )
    const written = JSON.parse(mockedWriteFile.mock.calls[0][1] as string)
    expect(written).not.toHaveProperty('__darwin_layout')
  })

  it('target darwin: storeDownloadedTags still writes __darwin_layout (no-regression pin)', async () => {
    process.env[RUNNER_TARGET_ENV] = 'darwin'

    await storeDownloadedTags()

    const written = JSON.parse(mockedWriteFile.mock.calls[0][1] as string)
    expect(written).toHaveProperty('__darwin_layout', darwinLayoutMarker())
  })

  it('target win32: downloadLegendary/downloadGogdl/downloadNile never reach downloadOnedirAsset -- no onedir archive URL is fetched, and tar is never spawned', async () => {
    process.env[RUNNER_TARGET_ENV] = 'win32'
    // Every downloadFile() call (the win32/linux flat-asset path) fails
    // fast on a non-200 status, BEFORE it ever touches the real 'fs'
    // createWriteStream -- this test only needs to observe which URLs were
    // requested and whether tar was spawned, not for the flat-asset
    // downloads to actually succeed.
    mockedFetch.mockResolvedValue({
      status: 404,
      arrayBuffer: () => Promise.resolve(new ArrayBuffer(0))
    })

    await Promise.allSettled([
      downloadLegendary(),
      downloadGogdl(),
      downloadNile()
    ])

    for (const call of mockedFetch.mock.calls) {
      const url = call[0] as string
      expect(url).not.toMatch(/_macOS_arm64_onedir\.tar\.gz/)
    }
    expect(mockedSpawn).not.toHaveBeenCalled()
  })
})

describe('computeLayoutMarker (darwinLayoutMarker sensitivity, mutation-proof)', () => {
  it('changes when a digest value changes', () => {
    const a = computeLayoutMarker('onedir-v1', { foo: '1', bar: '2' })
    const b = computeLayoutMarker('onedir-v1', { foo: '1', bar: '3' })
    expect(a).not.toBe(b)
  })

  it('changes when the layout string changes', () => {
    const a = computeLayoutMarker('onedir-v1', { foo: '1' })
    const b = computeLayoutMarker('onedir-v2', { foo: '1' })
    expect(a).not.toBe(b)
  })

  it('is stable when the digests object keys are reordered', () => {
    const a = computeLayoutMarker('onedir-v1', { foo: '1', bar: '2' })
    const b = computeLayoutMarker('onedir-v1', { bar: '2', foo: '1' })
    expect(a).toBe(b)
  })

  it('darwinLayoutMarker() never causes comet or epic-integration to be added by the layout branch', async () => {
    mockedReadFile.mockResolvedValueOnce(JSON.stringify({ ...downloadTags() }))
    const result = await compareDownloadedTags()
    expect(result).not.toContain('comet')
    expect(result).not.toContain('epic-integration')
  })

  // Phase 34.16 Plan 04 (D-10/D-11): runId is a NEW top-level sibling on
  // meta/runnersOnedirDigests.json, sibling to layout and digests. This
  // block proves darwinLayoutMarker() cannot see it -- load-bearing,
  // because every existing checkout's __darwin_layout marker must stay
  // stable across the runId field being written by pnpm pin:runner-digests.

  it('the real committed meta/runnersOnedirDigests.json has a top-level runId key (precondition guard -- without this, the load-bearing assertion below is vacuous)', () => {
    expect(RUNNERS_ONEDIR_DIGESTS_SOURCE).toHaveProperty('runId')
  })

  it('darwinLayoutMarker() is blind to the runId sibling: it equals computeLayoutMarker() over ONLY layout+digests, even though the mocked digests module also carries a runId key (load-bearing -- if darwinLayoutMarker() were ever rewritten to hash the parent object, this goes red)', () => {
    // The mocked module (see jest.mock('../runnersOnedirDigests.json', ...)
    // above) carries runId: 'MOCK-RUN-ID' as a sibling of layout/digests,
    // built from this SAME mockOnedirDigests object. darwinLayoutMarker()
    // reads that mocked module internally.
    const expected = computeLayoutMarker('onedir-v1', mockOnedirDigests)
    expect(darwinLayoutMarker()).toBe(expected)
  })

  it('vacuity guard: computeLayoutMarker() over a digests object WITH an extra key does NOT equal darwinLayoutMarker() -- proves the assertion above reads the data rather than comparing a constant to itself', () => {
    const withExtraKey = computeLayoutMarker('onedir-v1', {
      ...mockOnedirDigests,
      extra: 'x'
    })
    expect(withExtraKey).not.toBe(darwinLayoutMarker())
  })
})
