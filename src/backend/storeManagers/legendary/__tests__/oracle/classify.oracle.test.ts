/**
 * The legendary classifier oracle (91-06, D-13): `classifyLegendaryStatus` (signInProbe/classify.ts) and
 * `classifyLegendaryLaunchFailure` with `LEGENDARY_LAUNCH_OUTPUT_CAP` (launchFailure.ts) recorded from the
 * TypeScript over the real 91-03 transcripts, before any Rust for them exists.
 *
 * Every case is a golden `<slice>/classify/<case>.json`:
 *   - `classify--status-<case>` and `classify--launch-<case>`: a committed transcript, read the way the
 *     TS reads it (every chunk through a bounded capture: 64 000 characters for the sign-in probe,
 *     `LEGENDARY_LAUNCH_OUTPUT_CAP` for a launch), `errored` from the exit (a non-zero code or a signal),
 *     `aborted` false. The golden names the transcript and records the answer, not the text; the Rust
 *     test reads the same transcript. `source` is the transcript's own `real` or `synthetic` label.
 *   - `classify--status-marker-*`, `classify--launch-marker-*`: inline strings (each marker alone, the
 *     rows of `classify.test.ts`, the cap boundary). A long filler is a recipe `{ filler: { char, count } }`
 *     so the golden stays small.
 *   - one named case per title of `launchFailure.test.ts` (its `slug(title)`), proven by
 *     `assertCasesCoverTitles`; the four source-text gates are not ported (D-15).
 *
 * A recorded answer that looks wrong is kept as recorded (D-15, D-20); the SUMMARY lists those.
 * `GAMELIB_WRITE_LEGENDARY_GOLDEN=1` writes the goldens; the default compares. Deleted with the TS in 91.1;
 * the goldens stay.
 */
import { join } from 'path'
import {
  EPIC_AUTH_FAILURE_MARKER,
  EPIC_NETWORK_FAILURE_MARKER,
  SIGN_IN_PROBE_OUTPUT_CAP,
  classifyLegendaryStatus
} from 'backend/signInProbe/classify'
import { createBoundedOutputCapture } from 'backend/utils/boundedOutputCapture'
import {
  assertCasesCoverTitles,
  slug,
  tsTestTitles
} from 'backend/testUtils/launchOracle/census'
import {
  assertManifest,
  expectEmptyCasesToFail,
  loadTranscript,
  syncManifest,
  withLegendaryOracleProfile,
  writeOrCompareGolden,
  type Transcript
} from 'backend/testUtils/legendaryOracle/harness'
import {
  LEGENDARY_LAUNCH_LOGIN_FAILED_MARKER,
  LEGENDARY_LAUNCH_OUTPUT_CAP,
  classifyLegendaryLaunchFailure,
  legendaryLaunchFailureDialog
} from '../../launchFailure'

const SLICE = 'classify'
/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const CLASSIFY_FLOOR = 52

interface ClassifyCase {
  id: string
  /** What the golden holds; computed by running the TS. */
  run: () => unknown
}

/** A recorded output: the answer, or the error the TS threw. */
const failedOf = (transcript: Transcript): boolean =>
  transcript.meta.exit.code !== 0 || transcript.meta.exit.signal !== null

/** Every chunk of a transcript through a bounded capture, as `onOutput` feeds it. */
function captureOf(transcript: Transcript, cap: number) {
  const capture = createBoundedOutputCapture(cap)
  for (const chunk of transcript.chunks) capture.onOutput(chunk.text)
  return capture
}

// ---------------------------------------------------------------------------------------------
// Real transcripts
// ---------------------------------------------------------------------------------------------

/** The 91-03 status and list transcripts the probe could read. */
const STATUS_TRANSCRIPTS = [
  'status-offline-json',
  'status-json',
  'status-json-expired-token',
  'list-third-party',
  'list-third-party-expired-token',
  'list-empty-config',
  'list-network-down'
] as const

/** The 91-03 dry-run and failure transcripts a launch could end in, and (91-07) the 91-04 dry-runs and lifecycle failure. */
const LAUNCH_TRANSCRIPTS = [
  'launch-dry-run-not-installed',
  'launch-dry-run-installed',
  'launch-dry-run-no-bottle',
  'install-unknown-app',
  'status-json',
  'status-json-expired-token',
  'list-third-party-expired-token',
  'list-empty-config',
  'list-network-down'
] as const

const transcriptStatusCase = (name: string): ClassifyCase => ({
  id: `classify--status-${name}`,
  run: () => {
    const transcript = loadTranscript(name)
    const capture = captureOf(transcript, SIGN_IN_PROBE_OUTPUT_CAP)
    const input = {
      observed: capture.observed(),
      errored: failedOf(transcript),
      aborted: false
    }
    return {
      fn: 'classifyLegendaryStatus',
      transcript: name,
      source: transcript.meta.source,
      capCharacters: SIGN_IN_PROBE_OUTPUT_CAP,
      capturedCharacters: capture.text().length,
      input,
      output: classifyLegendaryStatus({ output: capture.text(), ...input })
    }
  }
})

const transcriptLaunchCase = (name: string): ClassifyCase => ({
  id: `classify--launch-${name}`,
  run: () => {
    const transcript = loadTranscript(name)
    const capture = captureOf(transcript, LEGENDARY_LAUNCH_OUTPUT_CAP)
    const input = { errored: failedOf(transcript), aborted: false }
    return {
      fn: 'classifyLegendaryLaunchFailure',
      transcript: name,
      source: transcript.meta.source,
      capCharacters: LEGENDARY_LAUNCH_OUTPUT_CAP,
      capturedCharacters: capture.text().length,
      input,
      output: classifyLegendaryLaunchFailure({
        output: capture.text(),
        ...input
      })
    }
  }
})

// ---------------------------------------------------------------------------------------------
// Inline cases: the markers and the rows of classify.test.ts
// ---------------------------------------------------------------------------------------------

/** `classify.test.ts` uses a made-up display name; the placeholder the redaction writes stands in, as a name value would trip the leak scan. */
const epicHealthy = '{"account": "<DISPLAY_NAME>", "games_available": 12}'

interface StatusRow {
  name: string
  output: string
  observed?: boolean
  errored?: boolean
  aborted?: boolean
}

const STATUS_ROWS: readonly StatusRow[] = [
  {
    name: 'marker-auth-only',
    output: EPIC_AUTH_FAILURE_MARKER,
    errored: true
  },
  {
    name: 'marker-network-only',
    output: EPIC_NETWORK_FAILURE_MARKER,
    errored: true
  },
  {
    name: 'marker-login-failed-only',
    output: `[cli] ERROR: ${LEGENDARY_LAUNCH_LOGIN_FAILED_MARKER}!`,
    errored: true
  },
  {
    name: 'auth-marker-errored-both-failure-branches',
    output: `[Core] ERROR: ${EPIC_AUTH_FAILURE_MARKER}! Please login again.\nLog in failed!`,
    errored: true
  },
  {
    name: 'auth-marker-clean-exit',
    output: `${EPIC_AUTH_FAILURE_MARKER}! Please login again.`
  },
  { name: 'healthy-json-clean-exit', output: epicHealthy },
  {
    name: 'network-failure-line-is-unknown',
    output: `${EPIC_NETWORK_FAILURE_MARKER}: ConnectionError\nLog in failed!`,
    errored: true
  },
  {
    name: 'aborted-with-auth-marker-is-unknown',
    output: `${EPIC_AUTH_FAILURE_MARKER}!`,
    aborted: true,
    errored: true
  },
  {
    name: 'account-not-logged-in-is-unknown',
    output: '{"account": "<not logged in>"}'
  },
  {
    name: 'zero-chunk-capture-is-unknown',
    output: epicHealthy,
    observed: false
  },
  {
    name: 'other-non-zero-exit-is-unknown',
    output: 'Traceback (most recent call last):',
    errored: true
  },
  {
    name: 'healthy-looking-but-errored-is-unknown',
    output: epicHealthy,
    errored: true
  },
  { name: 'empty-output-clean-exit-is-unknown', output: '' },
  {
    // The two markers together: auth wins (it is tested first).
    name: 'auth-and-network-markers-auth-wins',
    output: `${EPIC_NETWORK_FAILURE_MARKER}\n${EPIC_AUTH_FAILURE_MARKER}`,
    errored: true
  },
  {
    // A CRLF capture, as a Windows pipe could deliver it.
    name: 'crlf-auth-marker',
    output: `[Core] ERROR: ${EPIC_AUTH_FAILURE_MARKER}! Please login again.\r\n[cli] ERROR: Log in failed!\r\n`,
    errored: true
  }
]

const statusRowCase = (row: StatusRow): ClassifyCase => ({
  id: `classify--status-${row.name}`,
  run: () => {
    const input = {
      output: row.output,
      observed: row.observed ?? true,
      errored: row.errored ?? false,
      aborted: row.aborted ?? false
    }
    return {
      fn: 'classifyLegendaryStatus',
      input,
      output: classifyLegendaryStatus(input)
    }
  }
})

const authLine = `[Core] ERROR: ${EPIC_AUTH_FAILURE_MARKER}! Please login again.`
const networkLine = `[Core] ERROR: ${EPIC_NETWORK_FAILURE_MARKER}: ConnectionError(...), please try again later.`
const loginLine = `[cli] ERROR: ${LEGENDARY_LAUNCH_LOGIN_FAILED_MARKER}!`

/** A launch output through the bounded capture the launch uses, then the classifier. */
function launchRecipeCase(
  name: string,
  recipe: { filler?: { char: string; count: number }; text: string },
  input: { errored: boolean; aborted: boolean }
): ClassifyCase {
  return {
    id: `classify--launch-${name}`,
    run: () => {
      const full = `${recipe.filler ? recipe.filler.char.repeat(recipe.filler.count) : ''}${recipe.text}`
      const capture = createBoundedOutputCapture(LEGENDARY_LAUNCH_OUTPUT_CAP)
      capture.onOutput(full)
      return {
        fn: 'classifyLegendaryLaunchFailure',
        capCharacters: LEGENDARY_LAUNCH_OUTPUT_CAP,
        recipe,
        input,
        capturedCharacters: capture.text().length,
        output: classifyLegendaryLaunchFailure({
          output: capture.text(),
          ...input
        })
      }
    }
  }
}

const failed = { errored: true, aborted: false }
/** Characters of filler that put the end of `text` exactly `endsAt` characters into the output. */
const fillerEndingAt = (text: string, endsAt: number) => ({
  char: 'x',
  count: endsAt - text.length
})

const LAUNCH_MARKER_CASES: ClassifyCase[] = [
  launchRecipeCase('marker-auth', { text: authLine }, failed),
  launchRecipeCase('marker-network', { text: networkLine }, failed),
  launchRecipeCase('marker-login', { text: loginLine }, failed),
  launchRecipeCase(
    'marker-crlf-auth',
    { text: `${authLine}\r\n${loginLine}\r\n` },
    failed
  ),
  launchRecipeCase(
    'marker-crlf-network',
    { text: `${networkLine}\r\n${loginLine}\r\n` },
    failed
  ),
  launchRecipeCase(
    // The marker ends on the last character the cap keeps: found.
    'marker-ends-at-cap',
    {
      filler: fillerEndingAt(
        EPIC_AUTH_FAILURE_MARKER,
        LEGENDARY_LAUNCH_OUTPUT_CAP
      ),
      text: EPIC_AUTH_FAILURE_MARKER
    },
    failed
  ),
  launchRecipeCase(
    // One character later: the cap cuts the marker, so it is not found.
    'marker-one-character-past-cap',
    {
      filler: fillerEndingAt(
        EPIC_AUTH_FAILURE_MARKER,
        LEGENDARY_LAUNCH_OUTPUT_CAP + 1
      ),
      text: EPIC_AUTH_FAILURE_MARKER
    },
    failed
  ),
  launchRecipeCase(
    'marker-wholly-after-cap',
    {
      filler: { char: 'x', count: LEGENDARY_LAUNCH_OUTPUT_CAP },
      text: authLine
    },
    failed
  ),
  launchRecipeCase(
    'marker-network-ends-at-cap',
    {
      filler: fillerEndingAt(
        EPIC_NETWORK_FAILURE_MARKER,
        LEGENDARY_LAUNCH_OUTPUT_CAP
      ),
      text: EPIC_NETWORK_FAILURE_MARKER
    },
    failed
  ),
  launchRecipeCase(
    'marker-login-ends-at-cap',
    {
      filler: fillerEndingAt(
        LEGENDARY_LAUNCH_LOGIN_FAILED_MARKER,
        LEGENDARY_LAUNCH_OUTPUT_CAP
      ),
      text: LEGENDARY_LAUNCH_LOGIN_FAILED_MARKER
    },
    failed
  ),
  launchRecipeCase(
    'no-marker-game-crash',
    { text: 'wine: unhandled page fault' },
    failed
  )
]

// ---------------------------------------------------------------------------------------------
// One named case per title of launchFailure.test.ts
// ---------------------------------------------------------------------------------------------

const TEST_FILE = join(__dirname, '..', 'launchFailure.test.ts')

/** The strings `launchFailure.test.ts` classifies. */
const authOutput = `${authLine}\n${loginLine}`
const networkOutput = `${networkLine}\n${loginLine}`
const genericOutput = loginLine

const classifyLaunch = (
  output: string,
  input: { errored: boolean; aborted: boolean } = failed
) => ({
  input: { output, ...input },
  output: classifyLegendaryLaunchFailure({ output, ...input })
})

/** A recording `t`: the key, the default and the options of each call, answering the default. */
function dialogOf(kind: 'credentials' | 'network' | 'login') {
  const calls: Array<{
    key: string
    defaultValue: string
    options: Record<string, unknown> | null
  }> = []
  const dialog = legendaryLaunchFailureDialog(
    kind,
    'SOMA',
    (key, defaultValue, options) => {
      calls.push({ key, defaultValue, options: options ?? null })
      return defaultValue
    }
  )
  return { kind, title: 'SOMA', calls, dialog }
}

const TITLE_CASES: ReadonlyArray<readonly [string, () => unknown]> = [
  [
    'classifyLegendaryLaunchFailure > pins the shared markers',
    () => ({
      fn: 'markers',
      markers: {
        EPIC_AUTH_FAILURE_MARKER,
        EPIC_NETWORK_FAILURE_MARKER,
        LEGENDARY_LAUNCH_LOGIN_FAILED_MARKER
      },
      samples: { authOutput, networkOutput, genericOutput },
      contains: {
        authOutput: authOutput.includes(EPIC_AUTH_FAILURE_MARKER),
        networkOutput: networkOutput.includes(EPIC_NETWORK_FAILURE_MARKER),
        genericOutput: genericOutput.includes(
          LEGENDARY_LAUNCH_LOGIN_FAILED_MARKER
        )
      }
    })
  ],
  [
    "classifyLegendaryLaunchFailure > returns 'credentials' for the stored-credentials marker",
    () => ({
      fn: 'classifyLegendaryLaunchFailure',
      ...classifyLaunch(authOutput)
    })
  ],
  [
    "classifyLegendaryLaunchFailure > returns 'network' for the login-request marker",
    () => ({
      fn: 'classifyLegendaryLaunchFailure',
      ...classifyLaunch(networkOutput)
    })
  ],
  [
    "classifyLegendaryLaunchFailure > returns 'login' when only the generic marker is present",
    () => ({
      fn: 'classifyLegendaryLaunchFailure',
      ...classifyLaunch(genericOutput)
    })
  ],
  [
    'classifyLegendaryLaunchFailure > prefers auth over network over generic',
    () => ({
      fn: 'classifyLegendaryLaunchFailure',
      authOverNetwork: classifyLaunch(`${networkOutput}\n${authOutput}`),
      networkOverGeneric: classifyLaunch(`${genericOutput}\n${networkOutput}`)
    })
  ],
  [
    'classifyLegendaryLaunchFailure > returns null when the launch did not error, even with a marker',
    () => ({
      fn: 'classifyLegendaryLaunchFailure',
      ...classifyLaunch(authOutput, { errored: false, aborted: false })
    })
  ],
  [
    'classifyLegendaryLaunchFailure > returns null when the launch was aborted, even with a marker',
    () => ({
      fn: 'classifyLegendaryLaunchFailure',
      ...classifyLaunch(authOutput, { errored: true, aborted: true })
    })
  ],
  [
    'classifyLegendaryLaunchFailure > returns null for an errored launch with no marker (a game crash)',
    () => ({
      fn: 'classifyLegendaryLaunchFailure',
      crash: classifyLaunch('wine: unhandled page fault'),
      empty: classifyLaunch('')
    })
  ],
  [
    'legendaryLaunchFailureDialog > maps %s to %s',
    () => ({
      fn: 'legendaryLaunchFailureDialog',
      dialogs: [dialogOf('credentials'), dialogOf('network'), dialogOf('login')]
    })
  ],
  [
    'LEGENDARY_LAUNCH_OUTPUT_CAP > is a positive number no larger than the sign-in probe cap',
    () => ({
      fn: 'constants',
      LEGENDARY_LAUNCH_OUTPUT_CAP,
      SIGN_IN_PROBE_OUTPUT_CAP
    })
  ]
]

/** The four source-text gates of launchFailure.test.ts: not a behaviour, so not a golden (D-15). */
const NOT_PORTED: Record<string, string> = Object.fromEntries(
  [
    'launchFailure.ts source gate (secrets) > imports no logging module and makes no console call',
    'games.ts launch() wiring gate > captures bounded output and classifies the failure',
    'games.ts launch() wiring gate > shows the dialog through showDialogBoxModalAuto',
    'games.ts launch() wiring gate > never logs the captured text'
  ].map((title) => [title, 'source-text gate, dropped per D-15'])
)

const titleCase = (title: string, run: () => unknown): ClassifyCase => ({
  id: slug(title),
  run
})

const CASES: readonly ClassifyCase[] = [
  ...STATUS_TRANSCRIPTS.map(transcriptStatusCase),
  ...LAUNCH_TRANSCRIPTS.map(transcriptLaunchCase),
  ...STATUS_ROWS.map(statusRowCase),
  ...LAUNCH_MARKER_CASES,
  ...TITLE_CASES.map(([title, run]) => titleCase(title, run))
]

describe('legendary classify oracle', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    await withLegendaryOracleProfile((profile) => {
      writeOrCompareGolden(SLICE, c.id, profile.normaliseValue(c.run()))
    })
  })

  it('has the vacuous-pass guards', () => {
    const ids = CASES.map((c) => c.id)
    syncManifest(SLICE, ids, CLASSIFY_FLOOR)
    assertManifest(SLICE, ids, CLASSIFY_FLOOR)
  })

  it('an empty case list fails the floor', () => {
    expectEmptyCasesToFail(SLICE, CLASSIFY_FLOOR)
  })

  it('every title of launchFailure.test.ts has a named case or a reasoned exclusion', () => {
    const titles = tsTestTitles(TEST_FILE)
    assertCasesCoverTitles(
      CASES.map((c) => c.id),
      titles,
      NOT_PORTED
    )
    // A case keyed by a title that no longer exists would hide a rename.
    const known = new Set(titles)
    for (const [title] of TITLE_CASES) expect(known.has(title)).toBe(true)
  })

  it('every status and launch transcript named here is committed and says whether it is real', () => {
    for (const name of new Set([
      ...STATUS_TRANSCRIPTS,
      ...LAUNCH_TRANSCRIPTS
    ])) {
      expect(['real', 'synthetic']).toContain(loadTranscript(name).meta.source)
    }
  })
})
