/**
 * Phase 34.9 gap cycle 4, quick task 260814-u2u. Executable proof that
 * meta/runTs.cjs closes C4-01/C4-02/C4-04 (and, incidentally, keeps
 * invariant 1 -- the compile-failure short-circuit -- intact). Every test
 * here spawns the REAL wrapper (or a generated copy of it, T5) as a real
 * process, really signals it or its child, and observes the outcome by
 * PID liveness, tmpdir presence on disk, and the wrapper's own exit code
 * read from its own process events. A test that merely grepped
 * meta/runTs.cjs for 'SIGTERM' would be theatre; nothing here does that.
 *
 * meta/__tests__/runTs.test.ts is a separate, unmodified suite (the C3-01
 * package.json wiring pin) -- this file does not touch it.
 */
import { execFileSync, spawn } from 'node:child_process'
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync,
  symlinkSync,
  writeFileSync
} from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import {
  createFakeHomeProfile,
  type FakeHomeProfile
} from '../testUtils/fakeHomeProfile'
import { at } from './fixtures/indexed'

// Production path -- the RED proof below temporarily repoints ONLY this one
// constant to meta/runTs.prefix.cjs (the pre-fix file), never anything else.
const WRAPPER = join(__dirname, '..', 'runTs.cjs')
const REPO_ROOT = join(__dirname, '..', '..')
const FIXTURE = join(__dirname, 'fixtures', 'runTsSignalFixture.ts')

// Fresh per test. Every wrapper spawned here gets `privateTmp` as its temp
// dir, so no other suite's wrapper can show up in the leak check.
let profile: FakeHomeProfile
let privateTmp: string

function listRunTsDirs(): string[] {
  return readdirSync(privateTmp).filter((name) =>
    name.startsWith('gamelib-runts-')
  )
}

// The wrapper finds node_modules and esbuild from its own location, so a probe
// copy keeps the repo's layout: <root>/meta/runTs.cjs + <root>/node_modules.
function writeProbe(source: string): string {
  const probeRoot = join(profile.root, 'probe')
  const probePath = join(probeRoot, 'meta', 'runTs.cjs')
  mkdirSync(join(probeRoot, 'meta'), { recursive: true })
  symlinkSync(
    join(REPO_ROOT, 'node_modules'),
    join(probeRoot, 'node_modules'),
    'junction'
  )
  writeFileSync(probePath, source)
  // Must parse before we spawn it.
  execFileSync(process.execPath, ['--check', probePath], { stdio: 'pipe' })
  return probePath
}

function isAlive(pid: number): boolean {
  try {
    process.kill(pid, 0)
    return true
  } catch (err) {
    if ((err as NodeJS.ErrnoException).code === 'ESRCH') return false
    // Any other error (e.g. EPERM) -- cannot confirm death, treat as alive.
    return true
  }
}

async function waitForDeath(pid: number, ms: number): Promise<boolean> {
  const deadline = Date.now() + ms
  while (Date.now() < deadline) {
    if (!isAlive(pid)) return true
    await new Promise((resolve) => setTimeout(resolve, 50))
  }
  return !isAlive(pid)
}

interface Outcome {
  code: number | null
  signal: NodeJS.Signals | null
}

interface Launched {
  wrapperChild: ReturnType<typeof spawn>
  ready: Promise<{ pid: number; dir: string }>
  exited: Promise<Outcome>
  closed: Promise<Outcome>
  printed: (text: string) => Promise<void>
  stdout: () => string
  stderr: () => string
}

// Spawns the wrapper (or, for T5, a generated probe copy of it) exactly as
// package.json does: `node <wrapper> --bundle --platform=node
// --target=node21 <entry>`. Never `shell: true`, never a pipe -- the exit
// code returned by `closed` comes straight from the wrapper's own 'close'
// event.
function launch(entryPath: string, wrapperPath: string = WRAPPER): Launched {
  const wrapperChild = spawn(
    process.execPath,
    [wrapperPath, '--bundle', '--platform=node', '--target=node21', entryPath],
    {
      cwd: REPO_ROOT,
      stdio: ['ignore', 'pipe', 'pipe'],
      env: profile.childEnv({
        ...process.env,
        TMPDIR: privateTmp,
        TEMP: privateTmp,
        TMP: privateTmp
      })
    }
  )

  let stdoutBuf = ''
  let stderrBuf = ''
  wrapperChild.stdout?.on('data', (chunk: Buffer) => {
    stdoutBuf += chunk.toString()
  })
  wrapperChild.stderr?.on('data', (chunk: Buffer) => {
    stderrBuf += chunk.toString()
  })

  const ready = new Promise<{ pid: number; dir: string }>((resolve) => {
    const onData = () => {
      const match = stdoutBuf.match(
        /runts-fixture: ready pid=(\d+) dir=([^\n]+)\n/
      )
      if (match) {
        wrapperChild.stdout?.off('data', onData)
        resolve({
          pid: Number(match[1]),
          dir: at(match, 2, 'fixture dir').trim()
        })
      }
    }
    wrapperChild.stdout?.on('data', onData)
  })

  const exited = new Promise<Outcome>((resolve) => {
    wrapperChild.on('exit', (code, signal) => resolve({ code, signal }))
  })

  const closed = new Promise<Outcome>((resolve) => {
    wrapperChild.on('close', (code, signal) => resolve({ code, signal }))
  })

  // A function, not an eager promise: that would reject unhandled in every
  // test whose wrapper never prints the line.
  const printed = (text: string) =>
    new Promise<void>((resolve, reject) => {
      const check = () => {
        if (stdoutBuf.includes(text)) resolve()
      }
      wrapperChild.stdout?.on('data', check)
      check()
      void closed.then(() =>
        reject(
          new Error(`wrapper closed before printing '${text}': ${stderrBuf}`)
        )
      )
    })

  return {
    wrapperChild,
    ready,
    exited,
    closed,
    printed,
    stdout: () => stdoutBuf,
    stderr: () => stderrBuf
  }
}

beforeEach(() => {
  profile = createFakeHomeProfile({ prefix: 'runts-signals-' })
  privateTmp = join(profile.root, 'tmp')
  mkdirSync(privateTmp)
})

afterEach(() => {
  try {
    expect(listRunTsDirs()).toEqual([])
  } finally {
    profile.dispose()
  }
})

// On Windows, Node's process.kill ends the target outright for SIGTERM, SIGINT, SIGHUP and
// SIGKILL, so the wrapper's handlers never run and forwarding cannot be observed there. CI runs
// these on Linux.
const posixSignals = process.platform === 'win32' ? test.skip : test

describe('meta/runTs.cjs signal forwarding (C4-01/C4-02/C4-04)', () => {
  posixSignals(
    'T1: SIGTERM to the wrapper PID alone kills the child, removes the tmpdir, wrapper exits 143',
    async () => {
      const { wrapperChild, ready, closed } = launch(FIXTURE)
      const { pid, dir } = await ready

      wrapperChild.kill('SIGTERM')
      const { code, signal } = await closed

      expect(code).toBe(143)
      expect(signal).toBeNull()
      expect(await waitForDeath(pid, 3000)).toBe(true)
      expect(existsSync(dir)).toBe(false)
    },
    30000
  )

  posixSignals(
    'T2: SIGINT to the wrapper PID alone does the same, wrapper exits 130',
    async () => {
      const { wrapperChild, ready, closed } = launch(FIXTURE)
      const { pid, dir } = await ready

      wrapperChild.kill('SIGINT')
      const { code, signal } = await closed

      expect(code).toBe(130)
      expect(signal).toBeNull()
      expect(await waitForDeath(pid, 3000)).toBe(true)
      expect(existsSync(dir)).toBe(false)
    },
    30000
  )

  test('T3 (invariant 1): node is never spawned on a failed compile, proven with an in-test positive control', async () => {
    const srcDir = mkdtempSync(join(tmpdir(), 'runts-signals-src-'))
    const goodEntry = join(srcDir, 'good.ts')
    const brokenEntry = join(srcDir, 'broken.ts')
    const MARKER_LITERAL = 'runts-shortcircuit-marker'

    writeFileSync(goodEntry, `console.log('${MARKER_LITERAL}')\n`)
    // Deliberate syntax error, same marker line kept above it so a healthy
    // compile WOULD have printed the marker if node had somehow run anyway.
    writeFileSync(
      brokenEntry,
      `console.log('${MARKER_LITERAL}')\nconst x = ;\n`
    )

    try {
      // Positive control: proves the marker predicate CAN match, so test's
      // absence-assertion below is not vacuous.
      const good = launch(goodEntry)
      const goodResult = await good.closed
      expect(goodResult.code).toBe(0)
      expect(good.stdout()).toContain(MARKER_LITERAL)

      // The actual short-circuit assertion: esbuild fails on the broken
      // entry, so node must never run, so the marker must never print.
      const broken = launch(brokenEntry)
      const brokenResult = await broken.closed
      expect(brokenResult.code).not.toBe(0)
      expect(broken.stdout()).not.toContain(MARKER_LITERAL)
    } finally {
      rmSync(srcDir, { recursive: true, force: true })
    }
  }, 30000)

  posixSignals(
    'T4 (C4-04): external SIGKILL to the child alone (wrapper untouched) makes the wrapper exit 137, not a flat 1',
    async () => {
      const { ready, closed } = launch(FIXTURE)
      const { pid, dir } = await ready

      process.kill(pid, 'SIGKILL')
      const { code } = await closed

      expect(code).toBe(137)
      expect(existsSync(dir)).toBe(false)
    },
    30000
  )

  test('T5 (C4-02): a symlinkSync failure inside the wrapper no longer leaks the tmpdir', async () => {
    const source = readFileSync(WRAPPER, 'utf8')
    const MARKER = 'fs.symlinkSync('

    // If this marker is ever renamed, this assertion must go red, not
    // silently pass -- "what happens when the check fails to load".
    expect(source.split(MARKER).length - 1).toBe(1)

    const probeSource = source.replace(
      MARKER,
      "(() => { throw new Error('forced symlink failure (C4-02 probe)') })("
    )
    const { closed, stderr } = launch(FIXTURE, writeProbe(probeSource))
    const { code } = await closed

    expect(code).not.toBe(0)
    expect(stderr()).toContain('forced symlink failure')
  }, 30000)

  posixSignals(
    'T6 (C5-02): SIGHUP to the wrapper PID alone kills the child, removes the tmpdir, wrapper exits 129',
    async () => {
      const { wrapperChild, ready, closed } = launch(FIXTURE)
      const { pid, dir } = await ready

      wrapperChild.kill('SIGHUP')
      const { code, signal } = await closed

      expect(code).toBe(129)
      expect(signal).toBeNull()
      expect(await waitForDeath(pid, 3000)).toBe(true)
      expect(existsSync(dir)).toBe(false)
    },
    30000
  )

  posixSignals(
    'T7 (C5-02 non-vacuity control): with SIGHUP removed from FORWARDED_SIGNALS, the wrapper is signal-terminated instead of forwarding, and the tmpdir survives',
    async () => {
      const source = readFileSync(WRAPPER, 'utf8')
      const MARKER = "['SIGTERM', 'SIGINT', 'SIGHUP']"

      // If this marker is ever renamed or reordered, this assertion must go
      // red, not silently pass -- same idiom as T5's "what happens when the
      // check fails to load".
      expect(source.split(MARKER).length - 1).toBe(1)

      const probeSource = source.replace(MARKER, "['SIGTERM', 'SIGINT']")
      const { wrapperChild, ready, exited } = launch(
        FIXTURE,
        writeProbe(probeSource)
      )
      const { pid: childPid, dir } = await ready
      const wrapperPid = wrapperChild.pid as number

      try {
        // Signal the WRAPPER pid, mirroring T6 -- the probe no longer has a
        // SIGHUP handler, so Node's default disposition terminates the
        // wrapper directly instead of forwarding to the child: this is the
        // pre-fix orphan+leak shape C5-02 exists to close, made permanent as
        // a control rather than a one-off manual observation.
        wrapperChild.kill('SIGHUP')
        // 'exit', not 'close': the orphaned fixture holds the stdio pipes open
        // until its own deadline.
        const { code, signal } = await exited

        expect(code).toBeNull()
        expect(signal).toBe('SIGHUP')
        expect(isAlive(childPid)).toBe(true)
        // Non-vacuity: the tmpdir SURVIVES because nothing forwarded the
        // signal to the child before the wrapper itself died.
        expect(existsSync(dir)).toBe(true)
        // ...and the afterEach's leak check can see such a survivor.
        expect(listRunTsDirs()).toHaveLength(1)
      } finally {
        // T7 leaks BY DESIGN -- that leak is the observation under test. Clean
        // up here so the suite's own leak-detecting afterEach stays green
        // unmodified, per the plan's explicit instruction not to relax it
        // rather than bend the gate.
        if (existsSync(dir)) {
          rmSync(dir, { recursive: true, force: true })
        }
        // The child (fixture) is orphaned -- kill it directly by its own pid.
        if (isAlive(childPid)) {
          try {
            process.kill(childPid, 'SIGKILL')
          } catch {
            // already gone
          }
        }
        if (isAlive(wrapperPid)) {
          try {
            process.kill(wrapperPid, 'SIGKILL')
          } catch {
            // already gone
          }
        }
      }
    },
    30000
  )

  posixSignals(
    'T8 (C5-01 regression pin): SIGTERM delivered inside a widened post-mkdtempSync window is still handled cleanly, no tmpdir survivor',
    async () => {
      const source = readFileSync(WRAPPER, 'utf8')
      const MARKER =
        "tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'gamelib-runts-'))"

      // If this marker is ever renamed or the assignment shape changes, this
      // assertion must go red, not silently pass -- same idiom as T5/T7.
      expect(source.split(MARKER).length - 1).toBe(1)

      // Splice a blocking wait immediately after mkdtempSync -- the reviewer's
      // own reproduction technique for C5-01, widening a window that is normally
      // a few statements wide. The probe prints a line once inside it and leaves
      // only when the release file exists, which is created after the SIGTERM is
      // sent, so the signal is inside the window however loaded the machine is.
      // The wait stays synchronous: the window is a blocked event loop. In the
      // FIXED wrapper it lands AFTER `process.on('exit', cleanup)` and the
      // FORWARDED_SIGNALS loop are registered (mkdtempSync now runs last).
      //
      // RED half (recorded manually in 260814-u2u, not a permanent control): in
      // the PRE-fix ordering (mkdtempSync first, handlers after), a SIGTERM
      // inside the window got Node's default disposition
      // (`{code: null, signal: 'SIGTERM'}`) and the tmpdir survived.
      const INSIDE = 'runts-probe: inside window'
      const releasePath = join(profile.root, 'release')
      const probeSource = source.replace(
        MARKER,
        MARKER +
          `
  {
    fs.writeSync(1, ${JSON.stringify(INSIDE + '\n')})
    const _giveUp = Date.now() + 20000
    while (!fs.existsSync(${JSON.stringify(releasePath)})) {
      if (Date.now() >= _giveUp) throw new Error('T8 probe: never released')
    }
  }`
      )

      const { wrapperChild, closed, printed } = launch(
        FIXTURE,
        writeProbe(probeSource)
      )

      await printed(INSIDE)
      wrapperChild.kill('SIGTERM')
      writeFileSync(releasePath, '')

      const { code, signal } = await closed

      expect(code).toBe(143)
      expect(signal).toBeNull()
      expect(listRunTsDirs()).toEqual([])
    },
    30000
  )
})
