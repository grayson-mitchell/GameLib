/**
 * The legendary oracle harness and scripted runner (91-06 Task 1, the tracer).
 *
 * Pinned here: a hand edit of a golden fails compare mode, a missing golden fails, the manifest floor
 * guard and its empty-list self-test, an unscripted runner call rejects naming its argv, `fragment` modes
 * preserve each pipe's text, CRLF turns each `\n` into `\r\n`, `normalisePaths` leaves no profile path, the
 * recorded runner-call shape, and an abort mid-delivery stops later chunks and answers `{ abort: true }`.
 * No module mock: the harness writes into a scratch directory the test owns (`root`).
 */
import {
  existsSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync
} from 'fs'
import { tmpdir } from 'os'
import { join, relative, isAbsolute } from 'path'
import { archSpecificBinary } from 'backend/utils'
import LogWriter from 'backend/logger/targetWriter'
import { LogPrefix } from 'backend/logger/constants'
import {
  assertManifest,
  deriveLegendaryPaths,
  expectEmptyCasesToFail,
  fragment,
  listTranscriptIds,
  loadTranscript,
  normalisePaths,
  recordDelta,
  syncManifest,
  syncSeeds,
  withLegendaryOracleProfile,
  writeOrCheckSeed,
  writeOrCompareGolden,
  type FragmentMode,
  type LegendaryGoldenOptions
} from '../harness'
import {
  createScriptedProcessRunner,
  createScriptedRunner,
  createScriptedRustInvoke,
  createScriptedSpawnAsync
} from '../scriptedRunner'

const legendary = {
  name: 'legendary' as const,
  logPrefix: LogPrefix.Legendary,
  bin: '/somewhere/legendary',
  dir: '/somewhere'
}

describe('golden compare and write', () => {
  let root: string
  let write: LegendaryGoldenOptions
  let compare: LegendaryGoldenOptions
  beforeEach(() => {
    root = mkdtempSync(join(tmpdir(), 'gamelib-legendary-harness-'))
    write = { root, mode: 'write' }
    compare = { root, mode: 'compare' }
  })
  afterEach(() => rmSync(root, { recursive: true, force: true }))

  it('a recorded golden compares clean and a hand edit fails compare mode', () => {
    writeOrCompareGolden('argv', 'argv--one', { argv: ['install'] }, write)
    writeOrCompareGolden('argv', 'argv--one', { argv: ['install'] }, compare)
    const file = join(root, 'golden', 'argv', 'argv--one.json')
    writeFileSync(file, readFileSync(file, 'utf8').replace('install', 'update'))
    expect(() =>
      writeOrCompareGolden('argv', 'argv--one', { argv: ['install'] }, compare)
    ).toThrow()
  })

  it('a missing golden fails compare mode and names the write flag', () => {
    expect(() =>
      writeOrCompareGolden('argv', 'argv--none', {}, compare)
    ).toThrow(/GAMELIB_WRITE_LEGENDARY_GOLDEN=1/)
  })

  it('a case id that is not one plain segment is refused', () => {
    expect(() => writeOrCompareGolden('argv', '../x', {}, write)).toThrow(
      /not a plain name/
    )
  })

  it('the manifest ratchets, the folder holds one golden per case, and an empty list fails', () => {
    writeOrCompareGolden('argv', 'a', 1, write)
    writeOrCompareGolden('argv', 'b', 2, write)
    writeOrCompareGolden('argv', 'stale', 3, write)
    syncManifest('argv', ['a', 'b'], 2, {}, write)
    expect(existsSync(join(root, 'golden', 'argv', 'stale.json'))).toBe(false)
    expect(assertManifest('argv', ['a', 'b'], 2, compare)).toMatchObject({
      count: 2,
      floor: 2
    })
    // The floor is never lowered by a rewrite.
    syncManifest('argv', ['a'], 1, {}, write)
    expect(
      JSON.parse(
        readFileSync(join(root, 'golden', 'argv', 'MANIFEST.json'), 'utf8')
      )
    ).toEqual({ count: 1, floor: 2 })
    expect(() => assertManifest('argv', ['a'], 2, compare)).toThrow(
      /below the floor/
    )
    expectEmptyCasesToFail('argv', 2)
  })

  it('a delta needs a reason and the file stays sorted', () => {
    expect(() => recordDelta('argv', 'b', '  ', write)).toThrow(/reason/)
    recordDelta('argv', 'b', 'two', write)
    recordDelta('argv', 'a', 'one', write)
    expect(
      readFileSync(join(root, 'golden', 'argv', 'deltas.json'), 'utf8')
    ).toBe('{\n  "a": "one",\n  "b": "two"\n}\n')
  })
})

describe('seeds', () => {
  let root: string
  let write: LegendaryGoldenOptions
  let compare: LegendaryGoldenOptions
  beforeEach(() => {
    root = mkdtempSync(join(tmpdir(), 'gamelib-legendary-seed-'))
    write = { root, mode: 'write' }
    compare = { root, mode: 'compare' }
  })
  afterEach(() => rmSync(root, { recursive: true, force: true }))

  const files = { 'installed.json': '{}\n', 'metadata/A.json': '{"a":1}\n' }

  it('writes the tree, compares it clean and names a hand edit or a stray file without its content', () => {
    const dir = writeOrCheckSeed('library', 'one', files, write)
    expect(dir).toBe(join(root, 'golden', 'library', 'seed', 'one'))
    expect(writeOrCheckSeed('library', 'one', files, compare)).toBe(dir)
    writeFileSync(join(dir, 'installed.json'), '{"edited":true}\n')
    expect(() => writeOrCheckSeed('library', 'one', files, compare)).toThrow(
      /one: installed\.json differs/
    )
    writeFileSync(join(dir, 'installed.json'), files['installed.json'])
    writeFileSync(join(dir, 'extra.json'), '{}')
    expect(() => writeOrCheckSeed('library', 'one', files, compare)).toThrow(
      /one: the committed files differ/
    )
  })

  it('refuses a seed with no file, an unsafe seed id and an unsafe path', () => {
    expect(() => writeOrCheckSeed('library', 'none', {}, write)).toThrow(
      /no file/
    )
    expect(() => writeOrCheckSeed('library', '../x', files, write)).toThrow(
      /not a plain name/
    )
    for (const bad of ['../x', '/abs', 'a//b', 'a\\b', './x']) {
      expect(() =>
        writeOrCheckSeed('library', 'bad', { [bad]: '{}' }, write)
      ).toThrow(/not a plain relative path/)
    }
  })

  it('syncSeeds removes a stale seed in write mode and fails on one in compare mode', () => {
    writeOrCheckSeed('library', 'keep', files, write)
    writeOrCheckSeed('library', 'stale', files, write)
    expect(() => syncSeeds('library', ['keep'], compare)).toThrow()
    syncSeeds('library', ['keep'], write)
    expect(existsSync(join(root, 'golden', 'library', 'seed', 'stale'))).toBe(
      false
    )
    syncSeeds('library', ['keep'], compare)
  })
})

describe('transcripts', () => {
  it('loads a committed case and refuses an unknown one by name', () => {
    const status = loadTranscript('status-json')
    expect(status.meta.exit).toEqual({ code: 0, signal: null })
    expect(status.text).toContain('"account"')
    expect(() => loadTranscript('no-such-case')).toThrow(/no-such-case/)
    expect(listTranscriptIds()).toContain('status-json')
  })
})

describe('fragment', () => {
  const chunks = [
    { pipe: 'stderr' as const, text: '[Core] INFO: one\n[Core] INFO: tw' },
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
      expect(perPipe(pieces, 'stderr')).toBe(
        '[Core] INFO: one\n[Core] INFO: two\n'
      )
      expect(perPipe(pieces, 'stdout')).toBe('{"a":\n1}\n')
    }
  )

  it('line rejoins a line a recorded chunk cut, and whole is one piece per pipe', () => {
    expect(
      fragment(chunks, 'line')
        .filter((p) => p.pipe === 'stderr')
        .map((p) => p.text)
    ).toEqual(['[Core] INFO: one\n', '[Core] INFO: two\n'])
    expect(fragment(chunks, 'whole').map((p) => p.pipe)).toEqual([
      'stderr',
      'stdout'
    ])
  })

  it('split-mid-line cuts each line of two or more characters before its terminator', () => {
    const pieces = fragment(
      [{ pipe: 'stdout', text: 'abcd\nx\n' }],
      'split-mid-line'
    )
    expect(pieces.map((p) => p.text)).toEqual(['ab', 'cd\n', 'x\n'])
  })

  it('crlf turns each newline into a carriage return and a newline, and never doubles one', () => {
    const text = (mode: FragmentMode) =>
      fragment([{ pipe: 'stdout', text: 'a\nb\r\nc' }], mode, { crlf: true })
        .map((p) => p.text)
        .join('')
    for (const mode of [
      'recorded',
      'line',
      'whole',
      'split-mid-line'
    ] as const) {
      expect(text(mode)).toBe('a\r\nb\r\nc')
    }
    expect(
      fragment([{ pipe: 'stdout', text: 'a\nb\n' }], 'line', {
        crlf: true
      }).map((p) => p.text)
    ).toEqual(['a\r\n', 'b\r\n'])
  })
})

describe('withLegendaryOracleProfile', () => {
  it('runs on a disposable profile, seeds the config dir and leaves no path in a normalised value', async () => {
    let home = ''
    await withLegendaryOracleProfile(
      (profile) => {
        home = profile.home
        expect(existsSync(profile.home)).toBe(true)
        expect(
          readFileSync(join(profile.legendaryConfigPath, 'user.json'), 'utf8')
        ).toBe('{}')
        const text = [
          profile.home,
          profile.legendaryConfigPath,
          profile.toolsPath,
          join(profile.home, 'Games', 'x')
        ].join(' ')
        const normalised = normalisePaths(profile, text)
        expect(normalised).toBe('<HOME> <CONFIG> <TOOLS> <HOME>/Games/x')
        expect(normalised).not.toContain(profile.fake.root)
        expect(
          JSON.stringify(
            profile.normaliseValue({ [profile.home]: [profile.home] })
          )
        ).toBe(`{"${profile.home}":["<HOME>"]}`)
      },
      { seed: { 'user.json': '{}' } }
    )
    expect(existsSync(home)).toBe(false)
  })

  it('resolves the runner binary inside the profile, never the repo public/bin download', async () => {
    const repoBin = join(
      __dirname,
      '..',
      '..',
      '..',
      '..',
      '..',
      'public',
      'bin'
    )
    const repoPublic = join(__dirname, '..', '..', '..', '..', '..', 'public')
    let kept = ''
    await withLegendaryOracleProfile((profile) => {
      const bin = archSpecificBinary('legendary', profile.paths)
      const rel = relative(profile.home, bin)
      expect(rel.startsWith('..') || isAbsolute(rel)).toBe(false)
      expect(relative(repoBin, bin).startsWith('..')).toBe(true)
      expect(normalisePaths(profile, bin).startsWith('<BIN>/')).toBe(true)
      // Every other entry of the real public/ stays reachable with the same content.
      const manifest = join(profile.paths.publicDir, 'manifest.json')
      expect(readFileSync(manifest, 'utf8')).toBe(
        readFileSync(join(repoPublic, 'manifest.json'), 'utf8')
      )
      expect(existsSync(join(profile.paths.publicDir, 'locales'))).toBe(true)
      kept = join(repoPublic, 'locales')
    })
    // Disposal removed the links, never their targets.
    expect(existsSync(kept)).toBe(true)
  })

  it('a case gets a fresh profile every time', async () => {
    const roots = new Set<string>()
    for (let i = 0; i < 2; i += 1) {
      await withLegendaryOracleProfile((p) => void roots.add(p.home))
    }
    expect(roots.size).toBe(2)
  })
})

describe('createScriptedRunner', () => {
  it('an unscripted call rejects naming its argv', async () => {
    const runner = createScriptedRunner([])
    await expect(
      runner.callRunner(['list', '--third-party'], legendary, {})
    ).rejects.toThrow(
      'unscripted legendary runner call: ["list","--third-party"]'
    )
  })

  it('records the call in the normalised shape and answers from the transcript', async () => {
    const seen: string[] = []
    const runner = createScriptedRunner(
      [{ argv: ['status', '--json'], transcript: 'status-json' }],
      { normalise: (text) => text.replace('/cfg', '<CONFIG>') }
    )
    const result = await runner.callRunner(['status', '--json'], legendary, {
      env: { LEGENDARY_CONFIG_PATH: '/cfg', B: 'b', A: 'a' },
      abortId: 'sign-in-probe',
      logMessagePrefix: 'Sign-in probe',
      logWriters: [
        new LogWriter({ kind: 'runner', runner: 'legendary' }, true)
      ],
      skipErrorHandler: true,
      onOutput: (chunk) => seen.push(chunk)
    })
    expect(result.error).toBeUndefined()
    expect(result.stdout).toContain('"account"')
    expect(seen.join('')).toBe(loadTranscript('status-json').text)
    expect(runner.calls).toEqual([
      {
        commandParts: ['status', '--json'],
        runner: {
          name: 'legendary',
          logPrefix: LogPrefix.Legendary,
          bin: '<RUNNER_BIN>',
          dir: '<RUNNER_DIR>'
        },
        env: { A: 'a', B: 'b', LEGENDARY_CONFIG_PATH: '<CONFIG>' },
        abortId: 'sign-in-probe',
        logMessagePrefix: 'Sign-in probe',
        logWriters: [{ kind: 'runner', runner: 'legendary' }],
        observes: true,
        skipErrorHandler: true
      }
    ])
    runner.expectAllConsumed()
  })

  it('a call with no observer records observes false and a step is consumed once', async () => {
    const runner = createScriptedRunner([
      { transcript: 'status-json' },
      { transcript: 'status-json', repeat: true }
    ])
    await runner.callRunner(['status'], legendary, {})
    expect(runner.calls[0]?.observes).toBe(false)
    expect(runner.calls[0]?.abortId).toBeNull()
    await runner.callRunner(['status'], legendary, {})
    await runner.callRunner(['status'], legendary, {})
  })

  it('a non-zero exit is the error and the stderr, as the Rust runner reports it', async () => {
    const runner = createScriptedRunner([{ transcript: 'list-empty-config' }])
    const result = await runner.callRunner(['list'], legendary, {})
    expect(result.error).toBe('Process exited with code 1')
    expect(result.stderr).toBe('Process exited with code 1')
  })

  it('an unconsumed step is reported by expectAllConsumed', () => {
    const runner = createScriptedRunner([
      { argv: ['cleanup'], transcript: 'cleanup' }
    ])
    expect(() => runner.expectAllConsumed()).toThrow(/cleanup/)
  })

  it('delivers at the chosen fragmentation, and every mode answers the same stdout', async () => {
    const answers: string[] = []
    for (const mode of [
      'recorded',
      'line',
      'whole',
      'split-mid-line'
    ] as const) {
      for (const crlf of [false, true]) {
        const runner = createScriptedRunner([
          { transcript: 'status-json', fragment: mode, crlf }
        ])
        const received: string[] = []
        const result = await runner.callRunner(['status'], legendary, {
          onOutput: (chunk) => received.push(chunk)
        })
        const expected = loadTranscript('status-json').text
        const crlfOf = (text: string) =>
          crlf ? text.replace(/\r?\n/g, '\r\n') : text
        if (mode === 'whole') {
          // One piece per pipe: the text of each pipe is whole, the interleaving between pipes is not kept.
          expect(received.length).toBeLessThanOrEqual(2)
          expect([...received].sort()).toEqual(
            [
              ...new Set(
                loadTranscript('status-json').chunks.map((c) => c.pipe)
              )
            ]
              .map((pipe) =>
                crlfOf(
                  loadTranscript('status-json')
                    .chunks.filter((c) => c.pipe === pipe)
                    .map((c) => c.text)
                    .join('')
                )
              )
              .sort()
          )
        } else {
          expect(received.join('')).toBe(crlfOf(expected))
        }
        answers.push(result.stdout.replace(/\r\n/g, '\n'))
      }
    }
    expect(new Set(answers).size).toBe(1)
  })

  it('aborts.call while chunks are delivered stops the delivery and answers abort for that id', async () => {
    const transcript = loadTranscript('install-capture-title')
    expect(transcript.chunks.length).toBeGreaterThan(3)
    const runner = createScriptedRunner([
      { transcript: 'install-capture-title' }
    ])
    const received: string[] = []
    const result = await runner.callRunner(['install', 'x'], legendary, {
      abortId: 'EOSOverlay',
      onOutput: (chunk) => {
        received.push(chunk)
        if (received.length === 2) runner.aborts.call('EOSOverlay')
      }
    })
    expect(received).toHaveLength(2)
    expect(result.abort).toBe(true)
    expect(result.error).toBeUndefined()
    expect(runner.aborts.calledIds).toEqual(['EOSOverlay'])
  })

  it('aborts.call for another id leaves a run alone', async () => {
    const runner = createScriptedRunner([{ transcript: 'status-json' }])
    const result = await runner.callRunner(['status'], legendary, {
      abortId: 'a',
      onOutput: () => runner.aborts.call('b')
    })
    expect(result.abort).toBeUndefined()
  })
})

describe('createScriptedSpawnAsync and createScriptedRustInvoke', () => {
  it('spawnAsync answers a step and rejects any other call naming it', async () => {
    const spawn = createScriptedSpawnAsync([
      { command: 'tool', argv: ['-v'], result: { stdout: 'v1' } }
    ])
    await expect(spawn('tool', ['-v'])).resolves.toEqual({
      code: 0,
      stdout: 'v1',
      stderr: ''
    })
    await expect(spawn('tool', ['-x'])).rejects.toThrow(
      'unscripted spawnAsync call: tool ["-x"]'
    )
    expect(spawn.calls.map((call) => call.args)).toEqual([['-v'], ['-x']])
  })

  it('spawnAsync keeps a null code (a child ended by a signal) null', async () => {
    const spawn = createScriptedSpawnAsync([
      { command: 'tool', result: { code: null } }
    ])
    await expect(spawn('tool', [])).resolves.toMatchObject({ code: null })
  })

  it('runner.run answers a step, rejects a throwing step and any other call naming it', async () => {
    const runner = createScriptedProcessRunner([
      { command: 'probe', argv: ['--version'], result: { stdout: 'v2' } },
      { command: 'broken', throws: 'spawn broken ENOENT' }
    ])
    await expect(
      runner.run('probe', ['--version'], { timeoutMs: 5 })
    ).resolves.toMatchObject({ code: 0, stdout: 'v2', timedOut: false })
    await expect(runner.run('broken', [])).rejects.toThrow(
      'spawn broken ENOENT'
    )
    await expect(runner.run('other', ['-x'])).rejects.toThrow(
      'unscripted process runner call: other ["-x"]'
    )
    expect(runner.calls).toEqual([
      { command: 'probe', args: ['--version'], timeoutMs: 5 },
      { command: 'broken', args: [] },
      { command: 'other', args: ['-x'] }
    ])
  })

  it('spawnAsync delivers a transcript to its observer', async () => {
    const spawn = createScriptedSpawnAsync([{ transcript: 'status-json' }])
    const seen: string[] = []
    const result = await spawn('legendary', ['status'], undefined, (d) =>
      seen.push(d)
    )
    expect(seen.join('')).toBe(loadTranscript('status-json').text)
    expect(result.code).toBe(0)
  })

  it('rustInvoke answers named channels and rejects any other by name', async () => {
    const rust = createScriptedRustInvoke({
      launch_epic_service_offline: () => true
    })
    await expect(
      rust.requestRustInvoke('launch_epic_service_offline', [])
    ).resolves.toBe(true)
    await expect(
      rust.requestRustInvoke('other_channel' as never, [1] as never)
    ).rejects.toThrow('unscripted rustInvoke channel: other_channel')
    expect(rust.invocations.map(([channel]) => channel)).toEqual([
      'launch_epic_service_offline',
      'other_channel'
    ])
  })
})

describe('deriveLegendaryPaths', () => {
  const roots = { appFolder: '/app/GameLib', toolsPath: '/app/GameLib/tools' }

  it('derives every location from the roots with today values', () => {
    const base = join('/app/GameLib', 'legendaryConfig', 'legendary')
    expect(deriveLegendaryPaths(roots)).toEqual({
      legendaryConfigPath: base,
      legendaryUserInfo: join(base, 'user.json'),
      legendaryInstalled: join(base, 'installed.json'),
      thirdPartyInstalled: join(base, 'third-party-installed.json'),
      legendaryMetadata: join(base, 'metadata'),
      epicRedistPath: join('/app/GameLib/tools', 'redist', 'legendary')
    })
  })

  it('is frozen', () => {
    expect(Object.isFrozen(deriveLegendaryPaths(roots))).toBe(true)
  })

  it('uses XDG_CONFIG_HOME/legendary under snap', () => {
    const prevSnap = process.env.SNAP
    const prevXdg = process.env.XDG_CONFIG_HOME
    process.env.SNAP = '/snap/gamelib/1'
    process.env.XDG_CONFIG_HOME = '/snap/xdg'
    try {
      jest.isolateModules(() => {
        /* eslint-disable @typescript-eslint/no-require-imports */
        const { deriveLegendaryPaths: snapDerive } =
          require('../harness') as typeof import('../harness')
        /* eslint-enable @typescript-eslint/no-require-imports */
        const derived = snapDerive(roots)
        expect(derived.legendaryConfigPath).toBe(join('/snap/xdg', 'legendary'))
        expect(derived.legendaryInstalled).toBe(
          join('/snap/xdg', 'legendary', 'installed.json')
        )
        expect(derived.epicRedistPath).toBe(
          join('/app/GameLib/tools', 'redist', 'legendary')
        )
      })
    } finally {
      if (prevSnap === undefined) delete process.env.SNAP
      else process.env.SNAP = prevSnap
      if (prevXdg === undefined) delete process.env.XDG_CONFIG_HOME
      else process.env.XDG_CONFIG_HOME = prevXdg
    }
  })
})
