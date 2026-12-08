/**
 * 49-05 Task 1 (R2, D-17, T-49-14, T-49-15): the Epic and Amazon runner probes.
 *
 * No test here spawns a binary: `runRunnerCommand` is mocked and the fixture
 * chunks are fed through `options.onOutput`, so the fake-HOME two-profile rule's
 * isolated half is satisfied by construction.
 */
import { readdirSync, readFileSync, statSync } from 'fs'
import { join, relative, sep } from 'path'
import { stripSourceComments } from 'backend/testUtils/stripSourceComments'
import { logDebug, logError, logInfo, logWarning } from 'backend/logger'
import { RUST_LEGENDARY_PROBE } from 'common/types/sidecarTransport'
import {
  probeLegendarySession,
  probeNileSession,
  SIGN_IN_PROBE_ABORT_IDS
} from '../runnerProbes'

jest.mock('backend/logger', () => ({
  logDebug: jest.fn(),
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  logError: jest.fn(),
  LogPrefix: { Backend: 'Backend', Legendary: 'Legendary', Nile: 'Nile' }
}))

const mockRustInvoke = jest.fn()
const mockNileRun = jest.fn()
const legendaryDeps = {
  requestRustInvoke: (...args: unknown[]) => mockRustInvoke(...args)
} as unknown as Parameters<typeof probeLegendarySession>[0]
const nileDeps = {
  libraryManagers: {
    nile: { runRunnerCommand: (...args: unknown[]) => mockNileRun(...args) }
  }
} as unknown as Parameters<typeof probeNileSession>[0]

type RunOptions = {
  abortId?: string
  skipErrorHandler?: boolean
  onOutput?: (chunk: string) => void
}

/** Arms a mock runner that emits `chunks` through onOutput, then resolves. */
function armRunner(
  mock: jest.Mock,
  chunks: string[],
  result: { error?: string; abort?: boolean } = {}
) {
  mock.mockImplementation((_argv: unknown, options: RunOptions) => {
    chunks.forEach((chunk) => options.onOutput?.(chunk))
    return Promise.resolve({
      stdout: '',
      stderr: '',
      error: result.error,
      abort: result.abort ?? false
    })
  })
}

const LOGGERS = [logDebug, logInfo, logWarning, logError]
const SECRET = 'SECRET-CAPTURE-MARKER-4c1f'

function loggedAnything(needle: string): boolean {
  return LOGGERS.some((logger) =>
    (logger as unknown as jest.Mock).mock.calls.some((args) =>
      JSON.stringify(args).includes(needle)
    )
  )
}

describe('SIGN_IN_PROBE_ABORT_IDS', () => {
  it('uses unique per-probe ids for Epic and Amazon and the existing gogdl id for GOG', () => {
    expect(SIGN_IN_PROBE_ABORT_IDS).toEqual({
      legendary: 'signin-probe-legendary',
      nile: 'signin-probe-nile',
      gog: 'gogdl-get-credentials'
    })
  })
})

describe('probeLegendarySession (91.1-12: the run and the classification are Rust)', () => {
  it('asks Rust once over legendary_probe with no arguments (the runner, its abort id and its capture are Rust)', async () => {
    mockRustInvoke.mockResolvedValue('healthy')

    await probeLegendarySession(legendaryDeps)

    expect(mockRustInvoke).toHaveBeenCalledTimes(1)
    expect(mockRustInvoke).toHaveBeenCalledWith(RUST_LEGENDARY_PROBE, [])
  })

  it.each(['healthy', 'expired', 'unknown'] as const)(
    'returns the %s verdict Rust classified',
    async (verdict) => {
      mockRustInvoke.mockResolvedValue(verdict)
      await expect(probeLegendarySession(legendaryDeps)).resolves.toBe(verdict)
    }
  )

  it('returns unknown for an answer that is not one of the three outcomes', async () => {
    for (const answer of [
      'stale',
      null,
      undefined,
      4,
      { outcome: 'expired' }
    ]) {
      mockRustInvoke.mockResolvedValue(answer)
      await expect(probeLegendarySession(legendaryDeps)).resolves.toBe(
        'unknown'
      )
    }
  })

  it('returns unknown when the Rust call rejects (not ready, a lost reply, the bound-abort)', async () => {
    mockRustInvoke.mockRejectedValue(new Error('legendary_probe:not-ready'))
    await expect(probeLegendarySession(legendaryDeps)).resolves.toBe('unknown')
  })

  it('never passes the answer or the error to a logger', async () => {
    mockRustInvoke.mockRejectedValue(new Error(`token=${SECRET}`))
    await probeLegendarySession(legendaryDeps)
    expect(loggedAnything(SECRET)).toBe(false)
  })
})

describe('probeNileSession', () => {
  it('runs nile list-updates --json once, with its own abort id and no modal', async () => {
    armRunner(mockNileRun, ['[]'])

    await probeNileSession(nileDeps)

    expect(mockNileRun).toHaveBeenCalledTimes(1)
    const [argv, options] = mockNileRun.mock.calls[0]
    expect(argv).toEqual(['list-updates', '--json'])
    expect(options).toEqual(
      expect.objectContaining({
        abortId: 'signin-probe-nile',
        skipErrorHandler: true,
        onOutput: expect.any(Function)
      })
    )
  })

  it('returns expired for a 401 refresh failure', async () => {
    armRunner(mockNileRun, ['Failed to refresh the token <Response [401]>'])
    await expect(probeNileSession(nileDeps)).resolves.toBe('expired')
  })

  it('returns healthy for clean output and unknown for a 503, a connection error and an abort', async () => {
    armRunner(mockNileRun, ['[]'])
    await expect(probeNileSession(nileDeps)).resolves.toBe('healthy')

    armRunner(mockNileRun, ['Failed to refresh the token <Response [503]>'])
    await expect(probeNileSession(nileDeps)).resolves.toBe('unknown')

    armRunner(mockNileRun, ['Failed to refresh the token'])
    await expect(probeNileSession(nileDeps)).resolves.toBe('unknown')

    armRunner(mockNileRun, ['Failed to refresh the token <Response [401]>'], {
      abort: true
    })
    await expect(probeNileSession(nileDeps)).resolves.toBe('unknown')
  })

  it('F-49-R1-4: returns unknown for the zero-installed shape ([] + No games installed, exit 0)', async () => {
    // The two chunks nile 1.2.0 emits with nothing installed, in the order a
    // real spawn delivered them (49-LIVE-GATE Run 1 item 6); no auth call ran.
    armRunner(mockNileRun, ['[]\n', 'ERROR [CLI]:\t No games installed\n'])
    await expect(probeNileSession(nileDeps)).resolves.toBe('unknown')
  })

  it('returns unknown when the runner call rejects', async () => {
    mockNileRun.mockRejectedValue(new Error('spawn failed'))
    await expect(probeNileSession(nileDeps)).resolves.toBe('unknown')
  })

  it('never passes captured text to a logger', async () => {
    armRunner(mockNileRun, [`token=${SECRET}`])
    await probeNileSession(nileDeps)
    expect(loggedAnything(SECRET)).toBe(false)
  })
})

describe('runnerProbes.ts source gates', () => {
  const source = stripSourceComments(
    readFileSync(join(__dirname, '..', 'runnerProbes.ts'), 'utf8')
  )

  it('reaches the managers through deps and imports no manager map (R8)', () => {
    expect(source).not.toMatch(/libraryManagerMap/)
    expect(source).not.toMatch(/import\('(backend|\.\.)\/storeManagers'\)/)
    expect(source).not.toMatch(
      /^import (?!type)[^\n]*['"](backend|\.\.)\/storeManagers['"]/m
    )
  })

  it('passes skipErrorHandler on every runner spawn it makes (the Amazon probe; the Epic one is Rust) and never logs', () => {
    expect(
      source.match(/skipErrorHandler: true/g)?.length
    ).toBeGreaterThanOrEqual(1)
    expect(source).not.toMatch(/\blog(Info|Warning|Error|Debug)\b/)
    expect(source).not.toMatch(/console\./)
  })
})

describe('T-49-07: skipErrorHandler is confined to the probe sites', () => {
  // __tests__ -> signInProbe -> backend
  const backendRoot = join(__dirname, '..', '..')

  function sourceFiles(dir: string): string[] {
    return readdirSync(dir).flatMap((entry) => {
      const full = join(dir, entry)
      if (statSync(full).isDirectory()) {
        return entry === '__tests__' || entry === 'node_modules'
          ? []
          : sourceFiles(full)
      }
      return entry.endsWith('.ts') || entry.endsWith('.tsx') ? [full] : []
    })
  }

  /** Backend-relative paths of every non-test file that sets the option. */
  function filesPassingSkipErrorHandler(): string[] {
    return sourceFiles(backendRoot)
      .filter((file) =>
        stripSourceComments(readFileSync(file, 'utf8')).includes(
          'skipErrorHandler: true'
        )
      )
      .map((file) => relative(backendRoot, file).split(sep).join('/'))
  }

  it('only src/backend/signInProbe/** and GOGUser.getCredentialsWithVerdict pass skipErrorHandler: true', () => {
    const offenders = filesPassingSkipErrorHandler().filter(
      (file) =>
        !file.startsWith('signInProbe/') && file !== 'storeManagers/gog/user.ts'
    )

    expect(offenders).toEqual([])
  })

  it('the gate sees the allowed sites (so an empty offender list is not vacuous)', () => {
    const seen = filesPassingSkipErrorHandler()

    expect(seen).toEqual(
      expect.arrayContaining([
        'signInProbe/runnerProbes.ts',
        'storeManagers/gog/user.ts'
      ])
    )
  })
})
