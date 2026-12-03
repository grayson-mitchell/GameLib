/**
 * The Steam install error oracle (Phase 90.1, D-14, Headline 7, Pitfall 6): the golden/errors
 * family, recorded from the TypeScript before the Rust `errors.rs` port (90.1-11, 90.1-13).
 *
 * The user-facing copy of a failed install is what this family pins. Each case is one or more pure
 * calls, one step per call, input in, answer out:
 *  - op `classifyDepotError` (`depotErrors.ts`): the error in, `{ key, default, params, rendered,
 *    action, classifiedKey, message }` out. `key`, `default` and `params` are the arguments of the
 *    one `i18next.t` call the branch made (the lookup key, its inline default and the interpolation
 *    options), `rendered` is what `t` returned with no catalog loaded, `classifiedKey` is the
 *    classifier's own semantic key and `message` the copy it hands the UI (`rendered`, or
 *    `rendered (<error text>)` for the depot branches).
 *  - ops `isNonRetryableDepotError`, `isDecodeStageError`, `isStallError`: the error in, a boolean
 *    out (the stall marker is the `isStall` / `msSinceProgress` property pair).
 *  - ops `rustFailureToError`, `rustFailuresToDepotFailures`, `rustOutcomeToDepotOutcome`
 *    (`depotRust/errorMap.ts`), `selectPrimaryDepotFailure`, `formatDownloadFailureSummary`
 *    (`depot/outcome.ts`) and `describeDepotFailure` (`depot/planModel.ts`) over real-shaped
 *    failures. An `Error` in an answer is written `{ error: { name, message, props } }`, `props`
 *    being its own enumerable properties (`eresult`, `code`, `status`, `isStall`, ...).
 *
 * An error input is `{ form: 'error', message, props }` (an `Error` with `props` assigned),
 * `{ form: 'string', text }`, `{ form: 'object', value }` (a plain non-`Error` object), or
 * `{ form: 'value', value }` / `{ form: 'undefined' }` for the other thrown values. `i18next.t` is
 * spied (call-through), never mocked. `GAMELIB_WRITE_STEAMINSTALL_GOLDEN=1` records, the default
 * compares.
 */
import i18next from 'i18next'
import { isStallError } from 'backend/downloadmanager/installStallWatchdog'
import {
  classifyDepotError,
  isNonRetryableDepotError
} from 'backend/storeManagers/steam/depotErrors'
import {
  DECODE_STAGE_ERROR_CODES,
  isDecodeStageError
} from 'backend/storeManagers/steam/depotDecodeErrors'
import {
  rustFailureToError,
  rustFailuresToDepotFailures,
  rustOutcomeToDepotOutcome
} from 'backend/storeManagers/steam/depotRust/errorMap'
import {
  formatDownloadFailureSummary,
  selectPrimaryDepotFailure
} from 'backend/storeManagers/steam/depot/outcome'
import {
  describeDepotFailure,
  type DepotDownloadFailure
} from 'backend/storeManagers/steam/depot/planModel'
import {
  RUST_DEPOT_ERROR_KINDS,
  type RustErrorKind,
  type RustFailure,
  type RustOutcome
} from 'backend/storeManagers/steam/depotRust/types'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  retiredCases,
  steamInstallGoldenMode,
  syncManifest,
  withSteamInstallOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type GoldenStep,
  type SteamInstallOracleProfile
} from 'backend/testUtils/steamInstallOracle/harness'

const MODE = steamInstallGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor.
 */
export const ERRORS_FLOOR = 53

const FAMILY = 'errors'

const TAG: GateTag = 'refresh-during-install'

// ---------------------------------------------------------------------------------------------
// Error inputs
// ---------------------------------------------------------------------------------------------

type ErrorInput =
  | { form: 'error'; message: string; props?: Record<string, unknown> }
  | { form: 'string'; text: string }
  | { form: 'object'; value: Record<string, unknown> }
  | { form: 'value'; value: unknown }
  | { form: 'undefined' }

const err = (message: string, props?: Record<string, unknown>): ErrorInput =>
  props ? { form: 'error', message, props } : { form: 'error', message }
const str = (text: string): ErrorInput => ({ form: 'string', text })

function build(input: ErrorInput): unknown {
  switch (input.form) {
    case 'error':
      return Object.assign(new Error(input.message), input.props ?? {})
    case 'string':
      return input.text
    case 'object':
      return { ...input.value }
    case 'value':
      return input.value
    case 'undefined':
      return undefined
  }
}

/** An answer value, JSON-safe: an `Error` becomes `{ error: { name, message, props } }`. */
function toJsonValue(value: unknown): unknown {
  if (value instanceof Error) {
    const props: Record<string, unknown> = {}
    for (const key of Object.keys(value)) {
      props[key] = (value as unknown as Record<string, unknown>)[key]
    }
    return { error: { name: value.name, message: value.message, props } }
  }
  if (Array.isArray(value)) return value.map(toJsonValue)
  if (value && typeof value === 'object') {
    return Object.fromEntries(
      Object.entries(value).map(([k, v]) => [k, toJsonValue(v)])
    )
  }
  return value
}

// ---------------------------------------------------------------------------------------------
// i18next.t, spied
// ---------------------------------------------------------------------------------------------

interface CopyCall {
  key: unknown
  default: unknown
  params: unknown
  rendered: unknown
}

type TFn = (...args: unknown[]) => unknown

let tSpy: jest.SpyInstance<unknown, unknown[]>

/** The `i18next.t` calls since the last take, in order. */
function takeCopies(): CopyCall[] {
  const calls = tSpy.mock.calls.map((args, i) => ({
    key: args[0] ?? null,
    default: args[1] ?? null,
    params: args[2] ?? null,
    rendered: (tSpy.mock.results[i]?.value as unknown) ?? null
  }))
  tSpy.mockClear()
  return calls
}

// ---------------------------------------------------------------------------------------------
// Rust records
// ---------------------------------------------------------------------------------------------

function failure(
  kind: RustErrorKind,
  over: Partial<RustFailure> = {}
): RustFailure {
  return {
    file: 'bin/game.bin',
    kind,
    message: `rust says ${kind}`,
    code: null,
    eresult: null,
    httpStatus: null,
    scope: null,
    msSinceProgress: null,
    ...over
  }
}

function rustOutcome(
  status: RustOutcome['status'],
  failures: RustFailure[] = [],
  over: Partial<RustOutcome> = {}
): RustOutcome {
  return {
    jobId: 'job-100',
    status,
    failures,
    allFilesVerified: false,
    allModesApplied: false,
    attemptedDepots: [],
    skippedDepots: [],
    acf: null,
    missing: null,
    files: null,
    stats: {
      bytesFetched: 0,
      chunksFetched: 0,
      containers: { vz: 0, vsza: 0, pk: 0 },
      machoExecApplied: 0,
      shebangExecApplied: 0,
      pathCollisions: 0,
      elapsedMs: 0
    },
    ...over
  }
}

/** A `DepotDownloadFailure` as a golden input: `cause` is an error input. */
interface FailureInput {
  file: string
  error: string
  cause?: ErrorInput
  scope?: 'run'
}

const toFailure = (f: FailureInput): DepotDownloadFailure => ({
  file: f.file,
  error: f.error,
  ...(f.cause ? { cause: build(f.cause) } : {}),
  ...(f.scope ? { scope: f.scope } : {})
})

const STALL_TEXT =
  'download stalled: no forward progress for 480000ms across the whole run — giving up with 3 file(s) unattempted'

// ---------------------------------------------------------------------------------------------
// Steps
// ---------------------------------------------------------------------------------------------

type Call =
  | { op: 'classifyDepotError'; input: ErrorInput }
  | { op: 'isNonRetryableDepotError'; input: ErrorInput }
  | { op: 'isDecodeStageError'; input: ErrorInput }
  | { op: 'isStallError'; input: ErrorInput }
  | { op: 'describeDepotFailure'; input: ErrorInput }
  | { op: 'rustFailureToError'; input: RustFailure }
  | { op: 'classifyRustFailure'; input: RustFailure }
  | { op: 'rustFailuresToDepotFailures'; input: RustFailure[] }
  | {
      op: 'rustOutcomeToDepotOutcome'
      input: { outcome: RustOutcome; skippedDepots: string[] | null }
    }
  | { op: 'selectPrimaryDepotFailure'; input: FailureInput[] }
  | {
      op: 'formatDownloadFailureSummary'
      input: {
        appId: string
        failures: FailureInput[]
        classificationKey: string
      }
    }

const classify = (input: ErrorInput): Call => ({
  op: 'classifyDepotError',
  input
})

/** `classifyDepotError(value)` with the one `i18next.t` call its branch made. */
function classified(value: unknown) {
  const r = classifyDepotError(value)
  const copies = takeCopies()
  expect(copies).toHaveLength(1)
  const [copy] = copies as [CopyCall]
  return {
    key: copy.key,
    default: copy.default,
    params: copy.params,
    rendered: copy.rendered,
    action: r.action,
    classifiedKey: r.key,
    message: r.message
  }
}

function answer(call: Call): unknown {
  switch (call.op) {
    case 'classifyDepotError':
      return classified(build(call.input))
    case 'classifyRustFailure':
      return classified(rustFailureToError(call.input))
    case 'isNonRetryableDepotError':
      return isNonRetryableDepotError(build(call.input))
    case 'isDecodeStageError':
      return isDecodeStageError(build(call.input))
    case 'isStallError':
      return isStallError(build(call.input))
    case 'describeDepotFailure':
      return describeDepotFailure(build(call.input))
    case 'rustFailureToError':
      return toJsonValue(rustFailureToError(call.input))
    case 'rustFailuresToDepotFailures':
      return toJsonValue(rustFailuresToDepotFailures(call.input))
    case 'rustOutcomeToDepotOutcome': {
      const outcome = rustOutcomeToDepotOutcome(
        call.input.outcome,
        call.input.skippedDepots ?? undefined
      )
      return { outcome: toJsonValue(outcome), copies: takeCopies() }
    }
    case 'selectPrimaryDepotFailure':
      try {
        return toJsonValue(selectPrimaryDepotFailure(call.input.map(toFailure)))
      } catch (error) {
        return { throws: (error as Error).message }
      }
    case 'formatDownloadFailureSummary':
      return formatDownloadFailureSummary(
        call.input.appId,
        call.input.failures.map(toFailure),
        call.input.classificationKey
      )
  }
}

// ---------------------------------------------------------------------------------------------
// Cases
// ---------------------------------------------------------------------------------------------

interface ErrorsCase {
  id: string
  calls: Call[]
}

const KEY_ERROR =
  "couldn't get decryption key for depot 101 (owner app 100): Blocked"

const CLASSIFY_CASES: ErrorsCase[] = [
  // --- the terminal EResult branch (D-UAT-08, G-23-01)
  {
    id: 'errors--classify-depot-blocked',
    calls: [classify(err(KEY_ERROR, { eresult: 40 }))]
  },
  {
    // Checked before the connection alternation, by the property, not the text.
    id: 'errors--classify-depot-blocked-wins-over-network-text',
    calls: [
      classify(err('ECONNRESET while fetching depot key', { eresult: 40 }))
    ]
  },
  {
    id: 'errors--classify-depot-unavailable-eresults',
    calls: [8, 9, 15, 17, 42, 43].map((eresult) =>
      classify(
        err(`couldn't get decryption key for depot 101: eresult ${eresult}`, {
          eresult
        })
      )
    )
  },
  {
    // A plain object is still read by its property, and its text is `[object Object]`.
    id: 'errors--classify-depot-unavailable-plain-object',
    calls: [
      classify({ form: 'object', value: { eresult: 9 } }),
      classify({ form: 'object', value: { eresult: 40 } })
    ]
  },
  {
    // An EResult outside the terminal set, or a non-number one, falls through to the text.
    id: 'errors--classify-eresult-outside-the-set-falls-through',
    calls: [
      classify(err('ECONNRESET', { eresult: 5 })),
      classify(err('depot key refused', { eresult: '40' })),
      classify(err('depot key refused', { eresult: 2 }))
    ]
  },

  // --- the keyed text and property branches, in the classifier's order
  {
    id: 'errors--classify-not-signed-in',
    calls: [
      classify(
        err(
          'plan build aborted: no authenticated Steam CM connection (sign in to Steam)'
        )
      ),
      classify(str('No Authenticated Steam CM Connection'))
    ]
  },
  {
    id: 'errors--classify-not-signed-in-wins-over-disk-full',
    calls: [
      classify(err('ENOSPC: no authenticated Steam CM connection to write'))
    ]
  },
  {
    id: 'errors--classify-disk-full',
    calls: [
      classify(err("ENOSPC: no space left on device, write '/x/y.bin'")),
      classify(str('enospc'))
    ]
  },
  {
    id: 'errors--classify-disk-full-wins-over-traversal',
    calls: [classify(err('ENOSPC during path traversal check'))]
  },
  {
    id: 'errors--classify-unsafe-path',
    calls: [
      classify(err('path traversal rejected: ../../etc/passwd')),
      classify(str('Traversal'))
    ]
  },
  {
    id: 'errors--classify-unsafe-path-wins-over-sha1',
    calls: [classify(err('traversal after SHA1 mismatch'))]
  },
  {
    id: 'errors--classify-verify-failed',
    calls: [
      classify(err('SHA1 mismatch for bin/game.bin')),
      classify(str('sha1 MISMATCH'))
    ]
  },
  {
    // Every decode-stage code, by the property; each text also carries a network signature.
    id: 'errors--classify-decode-failed',
    calls: DECODE_STAGE_ERROR_CODES.map((code) =>
      classify(err('fetchChunk failed after 8 attempts: ECONNRESET', { code }))
    )
  },
  {
    // The run-scoped give-up: the count is msSinceProgress in whole minutes, at least 1.
    id: 'errors--classify-stalled',
    calls: [
      classify(err(STALL_TEXT, { isStall: true, msSinceProgress: 480000 }))
    ]
  },
  {
    id: 'errors--classify-stalled-minute-rounding',
    calls: [0, 30000, 89999, 90000, 150000, 3600000].map((msSinceProgress) =>
      classify(err(STALL_TEXT, { isStall: true, msSinceProgress }))
    )
  },
  {
    // The marker without its duration: the count is NaN (recorded as null).
    id: 'errors--classify-stalled-without-duration',
    calls: [classify(err(STALL_TEXT, { isStall: true }))]
  },
  {
    id: 'errors--classify-stalled-wins-over-network-text',
    calls: [
      classify(
        err('CDN 503 from cache1; ' + STALL_TEXT, {
          isStall: true,
          msSinceProgress: 120000
        })
      )
    ]
  },
  {
    id: 'errors--classify-connection-dropped',
    calls: [
      'CDN 503',
      'read ECONNRESET',
      'connect ETIMEDOUT 1.2.3.4:443',
      'getaddrinfo ENOTFOUND cache1.steamcontent.example',
      'getaddrinfo EAI_AGAIN cache1.steamcontent.example',
      'TypeError: fetch failed',
      'no content servers available for app 100',
      'econnreset'
    ].map((text) => classify(err(text)))
  },
  {
    id: 'errors--classify-connection-dropped-string',
    calls: [classify(str('CDN 404: chunk 0a1b not found'))]
  },
  {
    // `CDN` needs a digit after one space: these are generic.
    id: 'errors--classify-cdn-without-status-is-generic',
    calls: [classify(err('CDN unreachable')), classify(err('CDN  503'))]
  },
  {
    // The exhaustion wrapper alone names no cause (37-02 D-08).
    id: 'errors--classify-generic',
    calls: [
      classify(err('fetchChunk failed after 8 attempts: boom')),
      classify(err('manifest decode failed: bad magic')),
      classify(err(''))
    ]
  },
  {
    id: 'errors--classify-generic-non-error-values',
    calls: [
      classify({ form: 'value', value: null }),
      classify({ form: 'undefined' }),
      classify({ form: 'value', value: 42 }),
      classify(str('')),
      classify({ form: 'object', value: { message: 'ENOSPC' } })
    ]
  }
]

const PREDICATE_CASES: ErrorsCase[] = [
  {
    id: 'errors--non-retryable-vectors',
    calls: [
      ...[8, 9, 15, 17, 40, 42, 43, 2, 5, 0].map(
        (eresult): Call => ({
          op: 'isNonRetryableDepotError',
          input: err('x', { eresult })
        })
      ),
      { op: 'isNonRetryableDepotError', input: err('x', { eresult: '40' }) },
      { op: 'isNonRetryableDepotError', input: err('x') },
      {
        op: 'isNonRetryableDepotError',
        input: { form: 'object', value: { eresult: 15 } }
      },
      { op: 'isNonRetryableDepotError', input: str('eresult 40') },
      { op: 'isNonRetryableDepotError', input: { form: 'value', value: null } }
    ]
  },
  {
    id: 'errors--decode-stage-vectors',
    calls: [
      ...DECODE_STAGE_ERROR_CODES.map(
        (code): Call => ({
          op: 'isDecodeStageError',
          input: err('x', { code })
        })
      ),
      { op: 'isDecodeStageError', input: err('x', { code: 'ECONNRESET' }) },
      { op: 'isDecodeStageError', input: err('x', { code: 'SHA1_MISMATCH' }) },
      { op: 'isDecodeStageError', input: err('unknown_container') },
      {
        op: 'isDecodeStageError',
        input: { form: 'object', value: { code: 'size_mismatch' } }
      },
      { op: 'isDecodeStageError', input: { form: 'undefined' } }
    ]
  },
  {
    id: 'errors--stall-marker-vectors',
    calls: [
      {
        op: 'isStallError',
        input: err(STALL_TEXT, { isStall: true, msSinceProgress: 480000 })
      },
      { op: 'isStallError', input: err(STALL_TEXT, { isStall: true }) },
      { op: 'isStallError', input: err(STALL_TEXT, { isStall: 'true' }) },
      {
        op: 'isStallError',
        input: err(STALL_TEXT, { msSinceProgress: 480000 })
      },
      { op: 'isStallError', input: err(STALL_TEXT) },
      {
        op: 'isStallError',
        input: { form: 'object', value: { isStall: true } }
      },
      { op: 'isStallError', input: str(STALL_TEXT) }
    ]
  }
]

/** One case per Rust error kind, with its message already carrying the TS signature and not. */
const KIND_FIELDS: Partial<Record<RustErrorKind, Partial<RustFailure>>> = {
  cdn_http: { httpStatus: 503 },
  decode_failed: { code: 'unknown_container' },
  size_mismatch: { code: 'size_mismatch' },
  manifest_unavailable: { eresult: 9 },
  stall: { scope: 'run', msSinceProgress: 480000 }
}

/** The message the legacy TS error carried for each kind that has a signature. */
const KIND_SIGNATURE: Partial<Record<RustErrorKind, string>> = {
  cdn_http: 'CDN 503',
  disk_full: 'ENOSPC: no space left on device',
  network: 'read ECONNRESET',
  no_content_servers: 'no content servers available',
  not_signed_in: 'no authenticated Steam CM connection',
  path_traversal: 'path traversal rejected',
  sha1_mismatch: 'SHA1 mismatch for bin/game.bin',
  stall: STALL_TEXT
}

/**
 * One case per Rust error kind: the error it maps to (with a bare Rust message, and with one already
 * carrying the TS signature where the kind has one), and the copy that error classifies to.
 */
const RUST_KIND_CASES: ErrorsCase[] = RUST_DEPOT_ERROR_KINDS.map((kind) => {
  const f = failure(kind, KIND_FIELDS[kind] ?? {})
  const calls: Call[] = [{ op: 'rustFailureToError', input: f }]
  const signed = KIND_SIGNATURE[kind]
  if (signed !== undefined) {
    calls.push({ op: 'rustFailureToError', input: { ...f, message: signed } })
  }
  calls.push({ op: 'classifyRustFailure', input: f })
  return { id: `errors--rust-failure-to-error--${kind}`, calls }
})

const RUST_MAP_CASES: ErrorsCase[] = [
  {
    // The fallbacks: a decode code outside the set, no HTTP status, no EResult, no duration.
    id: 'errors--rust-failure-to-error-fallbacks',
    calls: [
      {
        op: 'rustFailureToError',
        input: failure('decode_failed', { code: 'ECONNRESET' })
      },
      { op: 'rustFailureToError', input: failure('decode_failed') },
      { op: 'rustFailureToError', input: failure('size_mismatch') },
      { op: 'rustFailureToError', input: failure('cdn_http') },
      {
        op: 'rustFailureToError',
        input: failure('cdn_http', { message: 'CDN 404 chunk gone' })
      },
      { op: 'rustFailureToError', input: failure('manifest_unavailable') },
      { op: 'rustFailureToError', input: failure('stall') }
    ]
  },
  {
    id: 'errors--rust-failures-to-depot-failures',
    calls: [
      {
        op: 'rustFailuresToDepotFailures',
        input: [
          failure('cdn_http', { httpStatus: 502, file: 'a.bin' }),
          failure('stall', {
            file: null,
            scope: 'run',
            msSinceProgress: 300000
          }),
          failure('manifest_unavailable', { file: null, eresult: 40 })
        ]
      },
      { op: 'rustFailuresToDepotFailures', input: [] }
    ]
  },
  {
    id: 'errors--rust-outcome-completed',
    calls: [
      {
        op: 'rustOutcomeToDepotOutcome',
        input: { outcome: rustOutcome('completed'), skippedDepots: ['102'] }
      },
      {
        op: 'rustOutcomeToDepotOutcome',
        input: {
          outcome: rustOutcome('completed', [], {
            delta: {
              mode: 'chunk',
              changedFiles: ['bin/game.bin'],
              removedFiles: [],
              reusedBytes: 10,
              cdnBytes: 20,
              peakBytes: 30,
              committed: true
            }
          }),
          skippedDepots: null
        }
      }
    ]
  },
  {
    // A cancelled job reports cancelled, even with failures beside it.
    id: 'errors--rust-outcome-cancelled',
    calls: [
      {
        op: 'rustOutcomeToDepotOutcome',
        input: {
          outcome: rustOutcome('cancelled', [failure('network')]),
          skippedDepots: null
        }
      }
    ]
  },
  {
    // The run-scoped stall wins over the file failure before it.
    id: 'errors--rust-outcome-error-stall-wins',
    calls: [
      {
        op: 'rustOutcomeToDepotOutcome',
        input: {
          outcome: rustOutcome('error', [
            failure('cdn_http', { httpStatus: 503 }),
            failure('stall', {
              file: null,
              scope: 'run',
              msSinceProgress: 480000,
              message: STALL_TEXT
            })
          ]),
          skippedDepots: []
        }
      }
    ]
  },
  {
    id: 'errors--rust-outcome-error-first-file-wins',
    calls: [
      {
        op: 'rustOutcomeToDepotOutcome',
        input: {
          outcome: rustOutcome('error', [
            failure('disk_full'),
            failure('network')
          ]),
          skippedDepots: null
        }
      }
    ]
  },
  {
    id: 'errors--rust-outcome-error-not-signed-in',
    calls: [
      {
        op: 'rustOutcomeToDepotOutcome',
        input: {
          outcome: rustOutcome('error', [
            failure('not_signed_in', { file: null })
          ]),
          skippedDepots: null
        }
      }
    ]
  },
  {
    id: 'errors--rust-outcome-error-all-blocked',
    calls: [
      {
        op: 'rustOutcomeToDepotOutcome',
        input: {
          outcome: rustOutcome('error', [
            failure('manifest_unavailable', {
              file: null,
              eresult: 40,
              message: 'every selected depot was skipped (Blocked)'
            })
          ]),
          skippedDepots: ['101', '102']
        }
      }
    ]
  },
  {
    // An error outcome with no failure record classifies `depot job failed`: the generic copy.
    id: 'errors--rust-outcome-error-no-failures',
    calls: [
      {
        op: 'rustOutcomeToDepotOutcome',
        input: { outcome: rustOutcome('error'), skippedDepots: null }
      }
    ]
  }
]

const RUN_STALL: FailureInput = {
  file: '',
  error: STALL_TEXT,
  cause: err(STALL_TEXT, { isStall: true, msSinceProgress: 480000 }),
  scope: 'run'
}
const FILE_CDN: FailureInput = {
  file: 'bin/a.bin',
  error: 'CDN 503',
  cause: err('CDN 503', { status: 503 })
}
const FILE_DECODE: FailureInput = {
  file: 'bin/b.bin',
  error: 'fetchChunk failed after 8 attempts: unknown_container',
  cause: err('fetchChunk failed after 8 attempts: unknown_container', {
    code: 'unknown_container'
  })
}
const FILE_KEY: FailureInput = {
  file: 'bin/c.bin',
  error: KEY_ERROR,
  cause: err(KEY_ERROR, { eresult: 40, code: 'E40' })
}
const FILE_NO_CAUSE: FailureInput = { file: 'bin/d.bin', error: 'io: EACCES' }

const OUTCOME_CASES: ErrorsCase[] = [
  {
    id: 'errors--select-primary-depot-failure',
    calls: [
      { op: 'selectPrimaryDepotFailure', input: [FILE_CDN, RUN_STALL] },
      { op: 'selectPrimaryDepotFailure', input: [FILE_DECODE, FILE_CDN] },
      { op: 'selectPrimaryDepotFailure', input: [FILE_NO_CAUSE] },
      { op: 'selectPrimaryDepotFailure', input: [] }
    ]
  },
  {
    id: 'errors--format-download-failure-summary',
    calls: [
      {
        op: 'formatDownloadFailureSummary',
        input: {
          appId: '100',
          failures: [FILE_CDN, FILE_DECODE, RUN_STALL],
          classificationKey: 'steam.download.error.stalled'
        }
      },
      {
        op: 'formatDownloadFailureSummary',
        input: {
          appId: '100',
          failures: [FILE_KEY, FILE_CDN],
          classificationKey: 'steam.download.error.depotBlocked'
        }
      },
      {
        op: 'formatDownloadFailureSummary',
        input: {
          appId: '100',
          failures: [FILE_NO_CAUSE],
          classificationKey: 'steam.download.error.generic'
        }
      },
      {
        op: 'formatDownloadFailureSummary',
        input: {
          appId: '100',
          failures: [RUN_STALL],
          classificationKey: 'steam.download.error.stalled'
        }
      }
    ]
  },
  {
    id: 'errors--describe-depot-failure',
    calls: (
      [
        str('plain string failure'),
        { form: 'value', value: 42 },
        { form: 'value', value: null },
        { form: 'undefined' },
        err('CDN 503'),
        err(''),
        err('', { code: 'unknown_container' }),
        err(KEY_ERROR, { eresult: 40, code: 'E40' }),
        err('x', { code: { nested: true }, eresult: [40] }),
        { form: 'object', value: { message: 'not an Error', eresult: 9 } },
        { form: 'object', value: {} }
      ] as ErrorInput[]
    ).map((input): Call => ({ op: 'describeDepotFailure', input }))
  }
]

const CASES: ErrorsCase[] = [
  ...CLASSIFY_CASES,
  ...PREDICATE_CASES,
  ...RUST_KIND_CASES,
  ...RUST_MAP_CASES,
  ...OUTCOME_CASES
]

// ---------------------------------------------------------------------------------------------
// Runner
// ---------------------------------------------------------------------------------------------

function runCase(p: SteamInstallOracleProfile, c: ErrorsCase): GoldenStep[] {
  takeCopies()
  return c.calls.map((call) => {
    const result = answer(call)
    if (
      call.op !== 'classifyDepotError' &&
      call.op !== 'classifyRustFailure' &&
      call.op !== 'rustOutcomeToDepotOutcome'
    ) {
      expect(takeCopies()).toEqual([])
    }
    return recordStep(p, call.op, call.input, result)
  })
}

beforeEach(() => {
  tSpy = jest.spyOn(i18next as unknown as { t: TFn }, 't')
})

afterEach(() => {
  jest.restoreAllMocks()
})

describe(`steam install oracle: ${FAMILY}`, () => {
  const caseIds = CASES.map((c) => c.id)
  const retired = retiredCases(FAMILY, [], MODE)

  it.each(CASES.filter((c) => !retired.has(c.id)).map((c) => [c.id, c]))(
    '%s',
    async (_id, c) => {
      await withSteamInstallOracleProfile((p) => {
        const steps = runCase(p, c)
        for (const step of steps) {
          if (
            step.op !== 'classifyDepotError' &&
            step.op !== 'classifyRustFailure'
          )
            continue
          const r = step.result as Record<string, unknown>
          expect(typeof r.key === 'string' && r.key.length > 0).toBe(true)
          expect(typeof r.default === 'string' && r.default.length > 0).toBe(
            true
          )
          expect(['retry', 'signIn', 'none']).toContain(r.action)
        }
        writeOrCompareGolden(
          FAMILY,
          c.id,
          goldenCase(p, { family: FAMILY, case: c.id, tag: TAG, steps }),
          MODE
        )
      })
    }
  )

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, caseIds, ERRORS_FLOOR, MODE)
    assertManifest(FAMILY, caseIds, ERRORS_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, ERRORS_FLOOR)
  })
})
