/**
 * The nile oracle harness and scripted runner (92.2-04 Task 1, the tracer).
 *
 * Pinned here: a hand edit of a golden fails compare mode, a missing golden fails, the manifest floor guard
 * and its empty-list self-test fail on planted values, the pinned clock and the platform switching, the path
 * normaliser leaves no profile path, `fragment` modes keep each pipe's text, the scripted transport records
 * the request the real adapter sent and refuses an unscripted call or an unlabelled step. No module mock: the
 * harness writes into a scratch directory the test owns (`root`), and its transcripts are labelled synthetic
 * ones the test writes there (92.2-03's real captures are not needed to test the harness).
 */
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync
} from 'fs'
import { tmpdir } from 'os'
import { join } from 'path'
import { archSpecificBinary } from 'backend/utils'
import * as environment from 'backend/constants/environment'
import {
  assertManifest,
  expectEmptyCasesToFail,
  fragment,
  listTranscriptIds,
  loadTranscript,
  normalisePaths,
  PINNED_NOW_MS,
  recordDelta,
  syncManifest,
  withNileOracleProfile,
  writeOrCompareGolden,
  type FragmentMode,
  type NileGoldenOptions
} from '../harness'
import { createScriptedNileRunner } from '../scriptedRunner'

const nileProps = (bin: string) => ({
  name: 'nile' as const,
  logPrefix: 'Nile' as never,
  bin,
  dir: '/somewhere'
})

describe('golden compare and write', () => {
  let root: string
  let write: NileGoldenOptions
  let compare: NileGoldenOptions
  beforeEach(() => {
    root = mkdtempSync(join(tmpdir(), 'gamelib-nile-harness-'))
    write = { root, mode: 'write' }
    compare = { root, mode: 'compare' }
  })
  afterEach(() => rmSync(root, { recursive: true, force: true }))

  it('a recorded golden compares clean and a hand edit fails compare mode', () => {
    writeOrCompareGolden('runner', 'x--darwin', { argv: ['install'] }, write)
    writeOrCompareGolden('runner', 'x--darwin', { argv: ['install'] }, compare)
    const file = join(root, 'golden', 'runner', 'x--darwin.json')
    writeFileSync(file, readFileSync(file, 'utf8').replace('install', 'update'))
    expect(() =>
      writeOrCompareGolden(
        'runner',
        'x--darwin',
        { argv: ['install'] },
        compare
      )
    ).toThrow()
  })

  it('a missing golden fails compare mode and names the write flag', () => {
    expect(() => writeOrCompareGolden('runner', 'none', {}, compare)).toThrow(
      /GAMELIB_WRITE_NILE_GOLDEN=1/
    )
  })

  it('a case id that is not one plain segment is refused', () => {
    expect(() => writeOrCompareGolden('runner', '../x', {}, write)).toThrow(
      /not a plain name/
    )
  })

  it('the manifest ratchets, the folder holds one golden per case, and planted values fail', () => {
    writeOrCompareGolden('runner', 'a', 1, write)
    writeOrCompareGolden('runner', 'b', 2, write)
    writeOrCompareGolden('runner', 'stale', 3, write)
    syncManifest('runner', ['a', 'b'], 2, {}, write)
    expect(existsSync(join(root, 'golden', 'runner', 'stale.json'))).toBe(false)
    expect(assertManifest('runner', ['a', 'b'], 2, compare)).toMatchObject({
      count: 2,
      floor: 2
    })
    // The floor is never lowered by a rewrite.
    syncManifest('runner', ['a'], 1, {}, write)
    expect(
      JSON.parse(
        readFileSync(join(root, 'golden', 'runner', 'MANIFEST.json'), 'utf8')
      )
    ).toEqual({ count: 1, floor: 2 })
    expect(() => assertManifest('runner', ['a'], 2, compare)).toThrow(
      /below the floor/
    )
    // A planted count and a planted extra golden both fail.
    syncManifest('runner', ['a', 'b'], 2, {}, write)
    writeFileSync(
      join(root, 'golden', 'runner', 'MANIFEST.json'),
      '{ "count": 9, "floor": 2 }\n'
    )
    expect(() => assertManifest('runner', ['a', 'b'], 2, compare)).toThrow()
    syncManifest('runner', ['a', 'b'], 2, {}, write)
    writeFileSync(join(root, 'golden', 'runner', 'extra.json'), '{}\n')
    expect(() => assertManifest('runner', ['a', 'b'], 2, compare)).toThrow()
    expectEmptyCasesToFail('runner', 2)
  })

  it('a delta needs a reason and the file stays sorted', () => {
    expect(() => recordDelta('runner', 'b', '  ', write)).toThrow(/reason/)
    recordDelta('runner', 'b', 'two', write)
    recordDelta('runner', 'a', 'one', write)
    expect(
      readFileSync(join(root, 'golden', 'runner', 'deltas.json'), 'utf8')
    ).toBe('{\n  "a": "one",\n  "b": "two"\n}\n')
  })
})

describe('transcripts', () => {
  it('loads a committed case and refuses an unknown one by name', () => {
    const root = mkdtempSync(join(tmpdir(), 'gamelib-nile-transcripts-'))
    try {
      const dir = join(root, 'transcripts', 'synthetic-case')
      mkdirSync(dir, { recursive: true })
      writeFileSync(
        join(dir, 'chunks.json'),
        JSON.stringify([{ pipe: 'stdout', delayMs: 0, text: 'ok\n' }])
      )
      writeFileSync(
        join(dir, 'meta.json'),
        JSON.stringify({ exit: { code: 0, signal: null } })
      )
      const loaded = loadTranscript('synthetic-case', { root })
      expect(loaded.text).toBe('ok\n')
      expect(loaded.meta.exit).toEqual({ code: 0, signal: null })
      expect(listTranscriptIds({ root })).toEqual(['synthetic-case'])
      expect(() => loadTranscript('no-such-case', { root })).toThrow(
        /no-such-case/
      )
    } finally {
      rmSync(root, { recursive: true, force: true })
    }
  })
})

describe('fragment', () => {
  const chunks = [
    { pipe: 'stderr' as const, text: 'one\ntw' },
    { pipe: 'stdout' as const, text: '{"a":\n1}\n' },
    { pipe: 'stderr' as const, text: 'o\n' }
  ]
  const perPipe = (
    pieces: Array<{ pipe: string; text: string }>,
    pipe: string
  ) =>
    pieces
      .filter((piece) => piece.pipe === pipe)
      .map((piece) => piece.text)
      .join('')

  it.each<FragmentMode>(['recorded', 'line', 'whole', 'split-mid-line'])(
    '%s keeps the text of each pipe',
    (mode) => {
      const pieces = fragment(chunks, mode)
      expect(perPipe(pieces, 'stderr')).toBe('one\ntwo\n')
      expect(perPipe(pieces, 'stdout')).toBe('{"a":\n1}\n')
    }
  )

  it('split-mid-line cuts each line of two or more characters before its terminator', () => {
    expect(
      fragment([{ pipe: 'stdout', text: 'abcd\nx\n' }], 'split-mid-line').map(
        (p) => p.text
      )
    ).toEqual(['ab', 'cd\n', 'x\n'])
  })
})

describe('withNileOracleProfile', () => {
  it('runs on a disposable profile, seeds the config dir and leaves no path in a normalised value', async () => {
    let home = ''
    await withNileOracleProfile(
      (profile) => {
        home = profile.home
        expect(existsSync(profile.home)).toBe(true)
        expect(
          readFileSync(
            join(profile.nileConfigPath, 'current_user.json'),
            'utf8'
          )
        ).toBe('{}')
        const text = [
          profile.home,
          profile.nileConfigPath,
          join(profile.nileConfigPath, '..'),
          profile.toolsPath,
          join(profile.home, 'Games', 'x')
        ].join(' ')
        const normalised = normalisePaths(profile, text)
        expect(normalised).toContain('<CONFIG>/nile')
        expect(normalised).toContain('<TOOLS>')
        expect(normalised).toContain('<HOME>/Games/x')
        expect(normalised).not.toContain(profile.fake.root)
        expect(
          JSON.stringify(
            profile.normaliseValue({ [profile.home]: [profile.home] })
          )
        ).toBe(`{"${profile.home}":["<HOME>"]}`)
      },
      { seed: { 'current_user.json': '{}' } }
    )
    expect(existsSync(home)).toBe(false)
  })

  it('pins the clock and switches the platform for the case, then restores both', async () => {
    const before = process.platform
    for (const platform of ['darwin', 'linux', 'win32'] as const) {
      await withNileOracleProfile(
        (profile) => {
          expect(profile.platform).toBe(platform)
          expect(Date.now()).toBe(PINNED_NOW_MS)
          expect(process.platform).toBe(platform)
          expect(environment.isMac).toBe(platform === 'darwin')
          expect(environment.isLinux).toBe(platform === 'linux')
          expect(environment.isWindows).toBe(platform === 'win32')
          const bin = archSpecificBinary('nile', profile.paths)
          expect(bin.endsWith(platform === 'win32' ? 'nile.exe' : 'nile')).toBe(
            true
          )
          expect(normalisePaths(profile, bin)).toContain('<BIN>/<ARCH>/')
        },
        { platform }
      )
    }
    expect(process.platform).toBe(before)
    expect(Date.now()).not.toBe(PINNED_NOW_MS)
  })

  it('a case gets a fresh profile every time', async () => {
    const roots = new Set<string>()
    for (let i = 0; i < 2; i += 1) {
      await withNileOracleProfile((p) => void roots.add(p.home))
    }
    expect(roots.size).toBe(2)
  })
})

describe('createScriptedNileRunner', () => {
  const bin = '/somewhere/nile'

  it('an unscripted call rejects naming its argv', async () => {
    const runner = createScriptedNileRunner([])
    await expect(
      runner.commandRunner.callRunner(['library', 'sync'], nileProps(bin), {})
    ).rejects.toThrow('unscripted nile runner call: ["library","sync"]')
  })

  it('a step needs a label and exactly one of transcript and reply', () => {
    expect(() =>
      createScriptedNileRunner([
        { label: ' ', reply: { stdout: '', stderr: '' } }
      ])
    ).toThrow(/needs a label/)
    expect(() => createScriptedNileRunner([{ label: 'x' }])).toThrow(
      /exactly one of/
    )
  })

  it('records the request the real adapter sent, delivers the transcript to the observer and answers its exit', async () => {
    const runner = createScriptedNileRunner(
      [
        {
          label: 'synthetic: a failing install',
          argv: ['install', 'A'],
          transcript: {
            caseId: 'synthetic',
            chunks: [
              { pipe: 'stderr', delayMs: 0, text: 'Progress: 1.0 \nERR' },
              { pipe: 'stdout', delayMs: 0, text: 'out\n' }
            ],
            meta: { exit: { code: 3, signal: null } },
            text: ''
          }
        },
        {
          label: 'synthetic: a plain reply',
          reply: { stdout: 'v', stderr: '' }
        }
      ],
      {
        normalise: (value) =>
          JSON.parse(JSON.stringify(value).replace('/cfg', '<CONFIG>'))
      }
    )
    const seen: string[] = []
    const result = await runner.commandRunner.callRunner(
      ['install', 'A'],
      nileProps(bin),
      {
        env: { NILE_CONFIG_PATH: '/cfg' },
        abortId: 'A',
        logMessagePrefix: 'Installing A',
        onOutput: (chunk) => seen.push(chunk)
      }
    )
    expect(seen.join('')).toBe('Progress: 1.0 \nERRout\n')
    expect(result.error).toBe('Process exited with code 3')
    // A failed run carries no stdout, as the shell's runner answers it (WR-08); the streamed pieces still arrived.
    expect(result.stdout).toBe('')
    expect(result.stderr).toBe('Process exited with code 3')
    expect(runner.calls[0]).toMatchObject({
      commandParts: ['install', 'A'],
      env: [['NILE_CONFIG_PATH', '<CONFIG>']],
      abortId: 'A',
      logMessagePrefix: 'Installing A',
      observe: true
    })
    expect(runner.delivered[0]?.map((p) => p.pipe)).toEqual([
      'stderr',
      'stdout'
    ])
    // A call that does not watch delivers nothing and carries no stream.
    await runner.commandRunner.callRunner(['x'], nileProps(bin), {})
    expect(runner.calls[1]?.observe).toBeUndefined()
    expect(runner.delivered[1]).toEqual([])
    runner.expectAllConsumed()
  })

  it('an unconsumed step is reported by expectAllConsumed, and an unscripted channel rejects by name', async () => {
    const runner = createScriptedNileRunner([
      {
        label: 'synthetic: never used',
        argv: ['cleanup'],
        reply: { stdout: '', stderr: '' }
      }
    ])
    expect(() => runner.expectAllConsumed()).toThrow(/cleanup/)
    await expect(
      runner.requestRustInvoke('other_channel' as never, [1] as never)
    ).rejects.toThrow('unscripted rustInvoke channel: other_channel')
    expect(runner.invocations.map(([channel]) => channel)).toEqual([
      'other_channel'
    ])
  })
})
