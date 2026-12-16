/**
 * 92.2-05 (D-13, D-22): the Amazon (nile) sign-in probe's output classifiers, recorded from the deployed TypeScript as
 * goldens the Rust `gamelib-nile` probe (92.2-16) replays: `classifyNileOutput`, `classifyNileLibrarySync` and
 * `probeNileSession` (which feeds `classifyNileOutput` from a bounded capture of the runner's output chunks).
 *
 * Goldens live in `src-tauri/crates/gamelib-nile/tests/fixtures/golden/classify/`. The inputs are the vectors of
 * `classify.test.ts` and `runnerProbes.test.ts` (each marker, every auth status, every non-auth status, the zero-installed
 * shape measured in 49-LIVE-GATE Run 1, and the abort, unobserved and errored runs), plus, from 92.2-13, five cases fed
 * by the real 92.2-03 transcripts (`list-updates`, `list-updates-none-installed`, `auth-expired` through the probe;
 * `library-sync`, `library-sync-network-down` through the library-sync observer). Each golden says which in
 * `inputSource`: `ts-test-vector` or `real-transcript`. The expectations are never typed: `GAMELIB_WRITE_SIGNIN_GOLDEN=1`
 * records what the TypeScript did, and the default compares. Epic's and GOG's classifiers are not recorded here:
 * `gamelib-legendary` (`parse/classify.rs`) and `gamelib-gog` own them at HEAD.
 */
import {
  classifyNileLibrarySync,
  classifyNileOutput,
  NILE_AUTH_FAILURE_STATUSES,
  NILE_LIBRARY_SYNC_SUCCESS_MARKER,
  NILE_NO_GAMES_INSTALLED_MARKER,
  NILE_REFRESH_FAILURE_MARKER,
  SIGN_IN_PROBE_OUTPUT_CAP
} from '../../classify'
import { probeNileSession, SIGN_IN_PROBE_ABORT_IDS } from '../../runnerProbes'
import { readFileSync } from 'fs'
import { join } from 'path'
import {
  assertManifest,
  expectEmptyCasesToFail,
  NILE_FIXTURES_ROOT,
  syncManifest,
  writeOrCompareGolden
} from './goldenIo'
import type { GoldenOptions } from './goldenIo'

/**
 * One committed transcript's chunks and exit (`transcripts/<id>/{chunks,meta}.json`). 92.3-18: the three lines the TypeScript oracle
 * harness's `loadTranscript` held for this file, which that harness's deletion left here; this file goes in 92.3-19.
 */
function loadTranscript(caseId: string) {
  const dir = join(NILE_FIXTURES_ROOT, 'transcripts', caseId)
  const chunks = JSON.parse(
    readFileSync(join(dir, 'chunks.json'), 'utf8')
  ) as Array<{ text: string }>
  const meta = JSON.parse(readFileSync(join(dir, 'meta.json'), 'utf8')) as {
    exit: { code: number | null }
  }
  return { chunks, meta }
}

const FAMILY = 'classify'
const OPTIONS: GoldenOptions = { root: NILE_FIXTURES_ROOT }
/** The case count the family must keep (the MANIFEST floor equals it; the test carries its own copy). */
const CASE_FLOOR = 59

interface OracleCase {
  id: string
  run: () => unknown
}

interface Input {
  output: string
  observed: boolean
  errored: boolean
  aborted: boolean
}

const base: Input = {
  output: '',
  observed: true,
  errored: false,
  aborted: false
}
const refresh = (status: string) =>
  `${NILE_REFRESH_FAILURE_MARKER} <Response [${status}]>`

// The zero-installed shape, measured against nile 1.2.0 (49-LIVE-GATE Run 1, F-49-R1-4): stdout `[]`, stderr `ERROR [CLI]:<TAB> No games installed`.
const noGamesStdout = '[]\n'
const noGamesStderr = 'ERROR [CLI]:\t No games installed\n'

const OUTPUT_VECTORS: ReadonlyArray<[string, Partial<Input>]> = [
  ...NILE_AUTH_FAILURE_STATUSES.map((status): [string, Partial<Input>] => [
    `status-${status}`,
    { output: refresh(status) }
  ]),
  ...['500', '503', '429', '408'].map((status): [string, Partial<Input>] => [
    `status-${status}`,
    { output: refresh(status) }
  ]),
  ['auth-status-with-errored-exit', { output: refresh('401'), errored: true }],
  ['auth-status-aborted', { output: refresh('401'), aborted: true }],
  ['auth-status-unobserved', { output: refresh('401'), observed: false }],
  [
    'all-lines-auth-statuses',
    { output: `${refresh('401')}\n${refresh('400')}\n${refresh('403')}` }
  ],
  ['mixed-401-and-503', { output: `${refresh('401')}\n${refresh('503')}` }],
  ['mixed-503-then-401', { output: `${refresh('503')}\n${refresh('401')}` }],
  [
    'refresh-failure-connection-text-no-response',
    {
      output: `${NILE_REFRESH_FAILURE_MARKER} HTTPSConnectionPool(host=...): Max retries exceeded`
    }
  ],
  ['refresh-marker-bare', { output: NILE_REFRESH_FAILURE_MARKER }],
  ['response-without-the-marker', { output: '<Response [401]>' }],
  ['clean-json-answer', { output: '[{"id": "abc"}]' }],
  ['empty-output-observed', { output: '' }],
  ['unobserved-joined-spawn', { observed: false }],
  ['errored-no-marker', { output: 'boom', errored: true }],
  ['errored-empty', { output: '', errored: true }],
  ['aborted-clean', { output: '[]', aborted: true }],
  ['aborted-unobserved', { observed: false, aborted: true }],
  [
    'zero-installed-stdout-first',
    { output: `${noGamesStdout}${noGamesStderr}` }
  ],
  [
    'zero-installed-stderr-first',
    { output: `${noGamesStderr}${noGamesStdout}` }
  ],
  ['zero-installed-marker-bare', { output: NILE_NO_GAMES_INSTALLED_MARKER }],
  [
    'zero-installed-errored',
    { output: `${noGamesStdout}${noGamesStderr}`, errored: true }
  ],
  [
    'auth-failure-wins-over-no-games',
    { output: `${refresh('401')}\n${noGamesStderr}${noGamesStdout}` }
  ],
  [
    'transient-failure-with-no-games',
    { output: `${refresh('503')}\n${noGamesStderr}${noGamesStdout}` }
  ]
]

const SYNC_VECTORS: ReadonlyArray<[string, Partial<Input>]> = [
  ['success-marker-alone', { output: NILE_LIBRARY_SYNC_SUCCESS_MARKER }],
  [
    'success-marker-with-log-prefix',
    {
      output: `INFO [LIBRARY]:\t ${NILE_LIBRARY_SYNC_SUCCESS_MARKER}\n`
    }
  ],
  [
    'success-marker-after-a-401-refresh-failure',
    {
      output: `${refresh('401')}\n${NILE_LIBRARY_SYNC_SUCCESS_MARKER}`
    }
  ],
  ['refresh-failure-400', { output: refresh('400') }],
  ['refresh-failure-503', { output: refresh('503') }],
  [
    'success-marker-but-errored',
    { output: NILE_LIBRARY_SYNC_SUCCESS_MARKER, errored: true }
  ],
  [
    'success-marker-but-aborted',
    { output: NILE_LIBRARY_SYNC_SUCCESS_MARKER, aborted: true }
  ],
  ['unobserved-joined-spawn', { observed: false }],
  [
    'success-marker-unobserved',
    { output: NILE_LIBRARY_SYNC_SUCCESS_MARKER, observed: false }
  ],
  ['empty-output-observed-clean', { output: '' }],
  ['clean-json-no-marker', { output: '[]' }]
]

interface ProbeVector {
  name: string
  chunks: readonly string[]
  result?: { error?: string; abort?: boolean }
  /** The runner call rejects instead of resolving. */
  rejects?: boolean
}

const PROBE_VECTORS: readonly ProbeVector[] = [
  { name: 'clean-empty-list', chunks: ['[]'] },
  { name: '401-refresh-failure', chunks: [refresh('401')] },
  { name: '503-refresh-failure', chunks: [refresh('503')] },
  {
    name: 'connection-error-refresh-failure',
    chunks: [NILE_REFRESH_FAILURE_MARKER]
  },
  {
    name: 'abort-with-a-401-line',
    chunks: [refresh('401')],
    result: { abort: true }
  },
  {
    name: 'zero-installed-two-chunks',
    chunks: ['[]\n', 'ERROR [CLI]:\t No games installed\n']
  },
  { name: 'runner-call-rejects', chunks: [], rejects: true },
  { name: 'no-chunks-joined-spawn', chunks: [] },
  {
    name: 'exit-error-with-clean-output',
    chunks: ['[]'],
    result: { error: 'Process exited with code 1' }
  },
  {
    name: 'exit-error-with-a-403-line',
    chunks: [refresh('403')],
    result: { error: 'Process exited with code 1' }
  },
  {
    name: 'chunks-split-across-the-marker',
    chunks: ['Failed to refresh the ', 'token <Response [', '400]>']
  },
  {
    name: 'output-over-the-capture-cap-drops-the-tail',
    chunks: ['x'.repeat(SIGN_IN_PROBE_OUTPUT_CAP), refresh('401')]
  },
  {
    name: 'a-401-line-inside-the-cap-then-filler',
    chunks: [refresh('401'), 'x'.repeat(SIGN_IN_PROBE_OUTPUT_CAP * 2)]
  }
]

/** The real transcripts the probe cases replay (92.2-03). */
const PROBE_TRANSCRIPTS = [
  'list-updates',
  'list-updates-none-installed',
  'auth-expired'
] as const
/** The real transcripts the library-sync observer cases replay (92.2-03). */
const SYNC_TRANSCRIPTS = ['library-sync', 'library-sync-network-down'] as const

/** What `callRunner` answers for a recorded exit: a non-zero code is `Process exited with code N`. */
const exitResult = (code: number | null | undefined) =>
  code ? { error: `Process exited with code ${code}` } : {}

/** Runs `probeNileSession` over one vector's chunks and answers its verdict and the runner calls it made. */
async function runProbe(vector: ProbeVector) {
  const calls: Array<{ argv: unknown; options: unknown }> = []
  const result = await probeNileSession({
    libraryManagers: {
      nile: {
        runRunnerCommand: (
          argv: string[],
          options: {
            onOutput?: (chunk: string) => void
            [key: string]: unknown
          }
        ) => {
          const { onOutput, ...rest } = options
          calls.push({
            argv,
            options: { ...rest, hasOnOutput: typeof onOutput }
          })
          if (vector.rejects) return Promise.reject(new Error('spawn failed'))
          vector.chunks.forEach((chunk) => onOutput?.(chunk))
          return Promise.resolve({
            stdout: '',
            stderr: '',
            error: vector.result?.error,
            abort: vector.result?.abort ?? false
          })
        }
      }
    }
  } as unknown as Parameters<typeof probeNileSession>[0])
  return { calls, result }
}

const cases: OracleCase[] = [
  ...OUTPUT_VECTORS.map(([name, partial]): OracleCase => {
    const id = `output-${name}`
    return {
      id,
      run: () => {
        const input = { ...base, ...partial }
        return {
          family: FAMILY,
          case: id,
          fn: 'classifyNileOutput',
          inputSource: 'ts-test-vector',
          input,
          result: classifyNileOutput(input)
        }
      }
    }
  }),
  ...SYNC_VECTORS.map(([name, partial]): OracleCase => {
    const id = `librarysync-${name}`
    return {
      id,
      run: () => {
        const input = { ...base, ...partial }
        return {
          family: FAMILY,
          case: id,
          fn: 'classifyNileLibrarySync',
          inputSource: 'ts-test-vector',
          input,
          result: classifyNileLibrarySync(input)
        }
      }
    }
  }),
  ...PROBE_VECTORS.map((vector): OracleCase => {
    const id = `probe-${vector.name}`
    return {
      id,
      run: async () => {
        const { calls, result } = await runProbe(vector)
        return {
          family: FAMILY,
          case: id,
          fn: 'probeNileSession',
          inputSource: 'ts-test-vector',
          chunkLengths: vector.chunks.map((chunk) => chunk.length),
          chunks:
            vector.chunks.join('').length > 400
              ? vector.chunks.map((chunk) =>
                  chunk.length > 80
                    ? `<${chunk.length} x "${chunk.slice(0, 1)}">`
                    : chunk
                )
              : vector.chunks,
          runnerResult: vector.rejects ? 'rejects' : (vector.result ?? {}),
          runnerCalls: calls,
          abortId: SIGN_IN_PROBE_ABORT_IDS.nile,
          result
        }
      }
    }
  }),
  // The real 92.2-03 transcripts (92.2-13). The golden names the transcript and records only its chunk lengths: the
  // Rust replay reads the chunks from `transcripts/<id>/chunks.json`, so a long traceback is never abbreviated.
  ...PROBE_TRANSCRIPTS.map((transcriptId): OracleCase => {
    const id = `probe-transcript-${transcriptId}`
    return {
      id,
      run: async () => {
        const transcript = loadTranscript(transcriptId)
        const vector: ProbeVector = {
          name: id,
          chunks: transcript.chunks.map((chunk) => chunk.text),
          result: exitResult(transcript.meta.exit.code)
        }
        const { calls, result } = await runProbe(vector)
        return {
          family: FAMILY,
          case: id,
          fn: 'probeNileSession',
          inputSource: 'real-transcript',
          transcript: transcriptId,
          chunkLengths: vector.chunks.map((chunk) => chunk.length),
          runnerResult: vector.result,
          runnerCalls: calls,
          abortId: SIGN_IN_PROBE_ABORT_IDS.nile,
          result
        }
      }
    }
  }),
  ...SYNC_TRANSCRIPTS.map((transcriptId): OracleCase => {
    const id = `librarysync-transcript-${transcriptId}`
    return {
      id,
      run: () => {
        const transcript = loadTranscript(transcriptId)
        const input = {
          ...base,
          output: transcript.chunks.map((chunk) => chunk.text).join(''),
          errored: (transcript.meta.exit.code ?? 0) !== 0
        }
        return {
          family: FAMILY,
          case: id,
          fn: 'classifyNileLibrarySync',
          inputSource: 'real-transcript',
          transcript: transcriptId,
          input,
          result: classifyNileLibrarySync(input)
        }
      }
    }
  }),
  {
    id: 'constants-markers-and-statuses',
    run: () => ({
      family: FAMILY,
      case: 'constants-markers-and-statuses',
      fn: 'constants',
      refreshFailureMarker: NILE_REFRESH_FAILURE_MARKER,
      authFailureStatuses: NILE_AUTH_FAILURE_STATUSES,
      noGamesInstalledMarker: NILE_NO_GAMES_INSTALLED_MARKER,
      librarySyncSuccessMarker: NILE_LIBRARY_SYNC_SUCCESS_MARKER,
      outputCapChars: SIGN_IN_PROBE_OUTPUT_CAP,
      probeAbortId: SIGN_IN_PROBE_ABORT_IDS.nile
    })
  }
]

describe('nile classify goldens', () => {
  const ids = cases.map((c) => c.id)

  it('has cases at or above the floor, and the MANIFEST agrees', () => {
    assertManifest(FAMILY, ids, CASE_FLOOR, OPTIONS)
    syncManifest(FAMILY, ids, CASE_FLOOR, OPTIONS)
  })

  it('fails the floor guard for an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, CASE_FLOOR, OPTIONS)
  })

  it.each(cases.map((c) => [c.id, c] as const))('%s', async (_id, oracle) => {
    writeOrCompareGolden(FAMILY, oracle.id, await oracle.run(), OPTIONS)
  })
})
