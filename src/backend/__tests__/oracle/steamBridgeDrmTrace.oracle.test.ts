/**
 * The DRM trace grammar oracle (Phase 97.1-02, D-13): the `drm_trace` golden family the Rust `drm::trace` module is held
 * to (record before port, 95 D-03). It drives the real `drmTrace.ts` exports over text, and `prepareDrmTraceFile` and
 * `relogDrmTrace` of `gameDrmLaunch.ts` over a fake HOME (the DRM boundary: nothing here reads a game or a CrossOver).
 *
 * A step records `{ op, input, result }`:
 * - `parse_drm_trace_line`: `input` is `{ line }`, `result` is the event or `null`;
 * - `format_drm_trace_line`: `input` is `{ event }`, `result` is the canonical line;
 * - `app_log_payload`: `input` is `{ line }`, `result` is the line without its logger header;
 * - `parse_drm_launch_anchor`: `input` is `{ payload }`, `result` is the anchor or `null`;
 * - `parse_drm_trace_file`: `input` is `{ appId, text }`, `result` is `{ status: 'ok', events, rejected }` or
 *   `{ status: 'oversize' }`;
 * - `parse_drm_trace_file_sized`: the same over a generated text (`input` is `{ appId, lines, totalChars }`: `lines` valid
 *   game `call` lines, then spaces to `totalChars` chars), so the line and byte caps are held without a 260 KB golden;
 *   `result` is the counts and the first and last event;
 * - `extract_drm_evidence`: `input` is `{ appId, text }`, `result` is the `DrmEvidence`;
 * - `extract_drm_evidence_sized`: `input` is `{ appId, kind, count }` (an anchor and `count` generated relog lines of
 *   `kind` `call` or `p2p-send`), `result` is the counts that show a cap;
 * - `score_legacy_p2p_join`: `input` is `{ events }`, `result` is the five flags;
 * - `drm_app_log_segment_for`: `input` is `{ appId, files }`, `result` is `{ location, segment, evidence }`: where the
 *   segment starts (`{ fileIndex, lineIndex }` or `null`), its text, and the evidence over that text;
 * - `prepare_drm_trace_file`: `input` is `{ appFolder, appId, now, setup }`, `result` is `{ status: 'ok', traceFile,
 *   traceRoot, traceRootMode }` or `{ status: 'error', cause }`, and the step's `tree` is the app folder after the call;
 * - `relog_drm_trace`: `input` is `{ appId, traceFile, setup }`, `result` is `{ status, ..., lines }`: what the TypeScript
 *   answered and the log lines it wrote.
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TypeScript (write mode exists here, never from Rust); the
 * default run recomputes and compares byte for byte.
 */
import {
  chmodSync,
  mkdirSync,
  statSync,
  symlinkSync,
  truncateSync,
  writeFileSync
} from 'node:fs'
import { dirname, join } from 'node:path'
import { logInfo } from 'backend/logger'
import {
  prepareDrmTraceFile,
  relogDrmTrace
} from 'backend/storeManagers/steam/gameDrmLaunch'
import {
  appLogPayload,
  drmAppLogSegmentFor,
  drmAppLogSegmentLocation,
  extractDrmEvidence,
  formatDrmTraceLine,
  parseDrmLaunchAnchor,
  parseDrmTraceFile,
  parseDrmTraceLine,
  scoreLegacyP2pJoin,
  type DrmP2pEvent,
  type DrmTraceEvent
} from 'backend/storeManagers/steam/bridge/drm/drmTrace'
import { treeManifest } from 'backend/testUtils/steamBridgeOracle/fixtureTrees'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  seedFiles,
  steamBridgeGoldenMode,
  syncManifest,
  withSteamBridgeOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type GoldenStep,
  type SteamBridgeOracleProfile
} from 'backend/testUtils/steamBridgeOracle/harness'

jest.mock('backend/logger', () => ({
  logError: jest.fn(),
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  logDebug: jest.fn(),
  LogPrefix: new Proxy({}, { get: (_target, key) => String(key) })
}))

const FAMILY = 'drm_trace'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is the
 * floor.
 */
const DRM_TRACE_FLOOR = 106

const ID = (name: string): string => `${FAMILY}--${name}`

const APP = '219990'
/** The logger header every app-log line carries. */
const H = '(12:00:00) [INFO]:    [Steam]:        '
const TRACE_PATH = `/g/a b/Library/Application Support/GameLib/steam-bridge/drm/trace/${APP}-1.log`
const ANCHOR_BODY = (id = APP): string =>
  `[bridge-drm] appId=${id} mode=steamclient-layer crossover=26.3.0.39832 client=1761084000 trace=${TRACE_PATH}`
const ANCHOR = ANCHOR_BODY()

/** One raw trace line. */
const T = (tail: string, id = APP): string => `[drm-trace] appId=${id} ${tail}`
/** One relogged trace line as gamelib.log holds it. */
const R = (tail: string, id = APP): string =>
  `${H}bridge drm [${id}]: ${T(tail, id)}`
const GAME = 'pid=200 role=game'
const HELPER = 'pid=100 role=helper'
const CREATE = (iface = 'SteamClient021'): string =>
  `${GAME} event=create-interface iface=${iface}`
const CALL = (name: string, who = GAME): string =>
  `${who} event=call name=${name}`
const GETID = 'ISteamUser_SteamUser023_GetSteamID'

interface Setup {
  kind: 'symlink' | 'dir' | 'sparse' | 'file' | 'chmod'
  /** A path under the profile's HOME. */
  path: string
  /** The link target, or the content of a file. */
  to?: string
  /** The size of a sparse file, or the mode of a `chmod`. */
  size?: number
}

interface Ctx {
  home: string
  line(line: string): void
  parse(line: string): void
  format(event: DrmTraceEvent): void
  payload(line: string): void
  anchor(payload: string): void
  file(text: string, appId?: string): void
  sized(appId: string, lines: number, totalChars: number): void
  evidence(appId: string, text: string): void
  evidenceSized(appId: string, kind: 'call' | 'p2p-send', count: number): void
  score(events: DrmP2pEvent[]): void
  segment(
    appId: string,
    files: Array<{ name: string; mtimeMs: number; text: string }>
  ): void
  prepare(appFolder: string, appId: string, now: number, setup?: Setup[]): void
  relog(appId: string, traceFile: string, setup?: Setup[]): void
}

interface TraceCase {
  id: string
  /** Files seeded under HOME before the case runs (home-relative path to content). */
  seed?: Record<string, string>
  run(ctx: Ctx): void
}

/** A case over raw lines: each is parsed, and each that parses is formatted back. */
function lines(name: string, raw: string[]): TraceCase {
  return { id: ID(name), run: (c) => raw.forEach((l) => c.line(l)) }
}

/** A case over lines none of which parse. */
function refuses(name: string, raw: string[]): TraceCase {
  return {
    id: ID(name),
    run: (c) =>
      raw.forEach((l) => {
        expect(parseDrmTraceLine(l)).toBeNull()
        c.parse(l)
      })
  }
}

function payloads(name: string, raw: string[]): TraceCase {
  return { id: ID(name), run: (c) => raw.forEach((l) => c.payload(l)) }
}

function anchors(name: string, raw: string[]): TraceCase {
  return { id: ID(name), run: (c) => raw.forEach((l) => c.anchor(l)) }
}

function evidence(name: string, text: string[], appId = APP): TraceCase {
  return { id: ID(name), run: (c) => c.evidence(appId, text.join('\n')) }
}

/** A p2p event of the evidence, for the scoring cases. */
const P = (
  seq: number,
  kind: DrmP2pEvent['kind'],
  peer: string,
  rest: { bytes?: number; ok?: boolean } = {}
): DrmP2pEvent => ({ seq, kind, peer, ...rest })

const emoji = (n: number): string => '\u{1F600}'.repeat(n)

/** `n` repeats of `unit`, joined by newlines. */
const rep = (unit: string, n: number): string =>
  Array.from({ length: n }, () => unit).join('\n')

const OLD_ID_FILES = (
  ids: number[],
  withTwins: number[] = []
): Record<string, string> => {
  const files: Record<string, string> = {}
  for (const id of ids) {
    files[`Games/Demo/steam-bridge/drm/trace/${APP}-${id}.log`] = `trace ${id}`
  }
  for (const id of withTwins) {
    files[`Games/Demo/steam-bridge/drm/trace/${APP}-${id}.wine.log`] =
      `wine ${id}`
  }
  return files
}

const CASES: TraceCase[] = [
  // ----- the line grammar: one case per arm ---------------------------------------------------
  {
    id: ID('parse-and-format-a-create-interface-line'),
    run: (c) => {
      const line = T(CREATE())
      c.parse(line)
      const event = parseDrmTraceLine(line)
      if (event === null) throw new Error('the tracer line must parse')
      c.format(event)
    }
  },
  lines('line-call', [T(CALL(GETID))]),
  lines('line-callback-plain', [T(`${GAME} event=callback id=1`)]),
  lines('line-callback-lobby-enter-resp', [
    T(`${GAME} event=callback id=504 resp=1`),
    T(`${GAME} event=callback id=504 resp=0`),
    T(`${GAME} event=callback id=504 resp=-1`)
  ]),
  lines('line-callback-connection-state', [
    T(`${GAME} event=callback id=1221 state=3`),
    T(`${GAME} event=callback id=1221 state=-2`)
  ]),
  lines('line-callback-p2p-session-request-peer', [
    T(`${GAME} event=callback id=1202 peer=2`),
    T(`${GAME} event=callback id=1202 peer=16`)
  ]),
  lines('line-p2p-accept', [
    T(`${GAME} event=p2p op=accept peer=2 ok=1`),
    T(`${GAME} event=p2p op=accept peer=2 ok=0`)
  ]),
  lines('line-p2p-send-and-read', [
    T(`${GAME} event=p2p op=send peer=3 bytes=128`),
    T(`${GAME} event=p2p op=read peer=3 bytes=0`)
  ]),
  lines('line-apps-build-id', [
    T(`${GAME} event=apps op=build-id ret=12345`),
    T(`${GAME} event=apps op=build-id-given ret=-1`),
    T(`${GAME} event=apps op=build-id ret=-0`)
  ]),
  lines('line-helper-role', [T(CREATE().replace('role=game', 'role=helper'))]),
  lines('line-trailing-cr-is-stripped', [
    `${T(CREATE())}\r`,
    `${T(CALL(GETID))}\r`
  ]),
  lines('line-field-length-limits-are-accepted', [
    T(
      `pid=1234567890 role=game event=create-interface iface=${'a'.repeat(64)}`,
      '1234567890'
    ),
    T(`${GAME} event=call name=${'b'.repeat(128)}`),
    T(`${GAME} event=callback id=99999`)
  ]),
  lines('line-p2p-bytes-at-the-u32-limit', [
    T(`${GAME} event=p2p op=send peer=2 bytes=4294967295`)
  ]),

  // ----- the line grammar: refusals ------------------------------------------------------------
  refuses('refuse-resp-off-504', [T(`${GAME} event=callback id=505 resp=1`)]),
  refuses('refuse-state-off-1221', [
    T(`${GAME} event=callback id=1222 state=3`)
  ]),
  refuses('refuse-peer-off-1202', [
    T(`${GAME} event=callback id=1203 peer=2`),
    T(`${GAME} event=callback id=504 peer=2`)
  ]),
  refuses('refuse-peer-zero', [
    T(`${GAME} event=callback id=1202 peer=0`),
    T(`${GAME} event=callback id=1202 peer=00`),
    T(`${GAME} event=p2p op=accept peer=0 ok=1`),
    T(`${GAME} event=p2p op=send peer=0 bytes=1`),
    T(`${GAME} event=p2p op=read peer=05 bytes=1`)
  ]),
  refuses('refuse-p2p-bytes-over-the-u32-limit', [
    T(`${GAME} event=p2p op=send peer=2 bytes=4294967296`),
    T(`${GAME} event=p2p op=read peer=2 bytes=99999999999`)
  ]),
  refuses('refuse-bad-head-fields', [
    T(`pid=0 role=game event=call name=a`),
    T(`pid=12345678901 role=game event=call name=a`),
    T(`pid=-1 role=game event=call name=a`),
    T(`pid=1 role=Game event=call name=a`),
    T(`pid=1 role=other event=call name=a`),
    T(`pid=1 event=call name=a`),
    T(`pid=1 role=game event=call name=a`, '12345678901'),
    T(`pid=1 role=game event=call name=a`, ''),
    T(`pid=1 role=game event=call name=a`, 'abc')
  ]),
  refuses('refuse-bad-field-values', [
    T(`${GAME} event=create-interface iface=${'a'.repeat(65)}`),
    T(`${GAME} event=create-interface iface=bad-char`),
    T(`${GAME} event=create-interface iface=`),
    T(`${GAME} event=call name=${'b'.repeat(129)}`),
    T(`${GAME} event=call name=has space`),
    T(`${GAME} event=callback id=0`),
    T(`${GAME} event=callback id=100000`),
    T(`${GAME} event=callback id=504 resp=1234`),
    T(`${GAME} event=callback id=504 resp=`),
    T(`${GAME} event=p2p op=accept peer=2 ok=2`),
    T(`${GAME} event=p2p op=peek peer=2 bytes=1`),
    T(`${GAME} event=apps op=build-id ret=12345678901`),
    T(`${GAME} event=apps op=other ret=1`),
    T(`${GAME} event=unknown`)
  ]),
  refuses('refuse-leading-or-trailing-noise', [
    ` ${T(CREATE())}`,
    `${T(CREATE())} `,
    `${T(CREATE())}\r\r`,
    `${T(CREATE())}\n`,
    `x${T(CREATE())}`,
    `${T(CREATE())} extra=1`,
    '',
    '\r'
  ]),
  refuses('refuse-a-line-carrying-the-logger-header', [`${H}${T(CREATE())}`]),
  refuses('refuse-a-line-over-the-length-cap', [
    `${T(CREATE())}${' '.repeat(600)}`
  ]),

  // ----- the logger header ----------------------------------------------------------------------
  payloads('payload-strips-level-and-prefix', [
    `${H}${ANCHOR}`,
    '(09:05:01) [WARNING]: [Backend]: body text',
    '(23:59:59) [ERROR]:   [Launcher]:  body text'
  ]),
  payloads('payload-strips-the-level-alone', [
    '(12:00:00) [INFO]:    body text',
    '(12:00:00) [DEBUG]: body text'
  ]),
  payloads('payload-leaves-a-headerless-line', [
    ANCHOR,
    'no header at all',
    '',
    '(12:00:00) [info]: lowercase level',
    '(1:00:00) [INFO]: short clock',
    '12:00:00 [INFO]: no parens',
    ' (12:00:00) [INFO]: leading space'
  ]),
  payloads('payload-strips-one-header-only', [
    `${H}(12:00:01) [INFO]: [Steam]: inner header`,
    `${H}[Steam]: second prefix`
  ]),
  payloads('payload-whitespace-is-the-js-set', [
    '(12:00:00) [INFO]:\t[Steam]:\tbody',
    '(12:00:00) [INFO]: [Steam]: body',
    '(12:00:00) [INFO]:　[Steam]:　body',
    '(12:00:00) [INFO]:​[Steam]: zero-width is not whitespace',
    '(12:00:00) [INFO]:[Steam]: no space after the level'
  ]),

  // ----- the launch anchor ------------------------------------------------------------------------
  anchors('anchor-a-genuine-launch-anchor', [ANCHOR]),
  anchors('anchor-trace-path-runs-to-the-end-with-spaces', [
    ANCHOR_BODY().replace(TRACE_PATH, '/a b  c/d e.log'),
    ANCHOR_BODY().replace(TRACE_PATH, '/')
  ]),
  anchors('anchor-crossover-part-counts', [
    ANCHOR.replace('26.3.0.39832', '26.3.1'),
    ANCHOR.replace('26.3.0.39832', '26.3.0.39832.7'),
    ANCHOR.replace('26.3.0.39832', '26.3'),
    ANCHOR.replace('26.3.0.39832', '26.3.0.39832.7.8'),
    ANCHOR.replace('26.3.0.39832', '12345.3.0'),
    ANCHOR.replace('26.3.0.39832', '26.3.0.1234567')
  ]),
  anchors('anchor-refuses-malformed-fields', [
    ANCHOR.replace('mode=steamclient-layer', 'mode=other'),
    ANCHOR.replace('client=1761084000', 'client=abc'),
    ANCHOR.replace('client=1761084000', `client=${'1'.repeat(21)}`),
    ANCHOR.replace(`appId=${APP}`, 'appId=12345678901'),
    ANCHOR.replace(`appId=${APP}`, 'appId='),
    ANCHOR.replace('trace=/', 'trace='),
    ANCHOR.replace('trace=/', 'trace=x/'),
    ANCHOR.replace('[bridge-drm]', '[bridge-drm ]'),
    `${ANCHOR} `,
    ` ${ANCHOR}`,
    `${H}${ANCHOR}`
  ]),
  anchors('anchor-refuses-control-characters-in-the-trace', [
    `${ANCHOR}\u0001`,
    `${ANCHOR}\t`,
    `${ANCHOR}\u007f`,
    `${ANCHOR}\u0085`,
    `${ANCHOR} `
  ]),
  anchors('anchor-a-trailing-cr-is-stripped', [`${ANCHOR}\r`, `${ANCHOR}\r\r`]),
  anchors('anchor-trace-length-limits', [
    ANCHOR_BODY().replace(TRACE_PATH, `/${'a'.repeat(1023)}`),
    ANCHOR_BODY().replace(TRACE_PATH, `/${'a'.repeat(1024)}`),
    ANCHOR_BODY().replace(TRACE_PATH, `/${'a'.repeat(1100)}`)
  ]),
  anchors('anchor-lengths-count-utf16-units', [
    ANCHOR_BODY().replace(TRACE_PATH, `/${emoji(500)}`),
    ANCHOR_BODY().replace(TRACE_PATH, `/${emoji(511)}`),
    ANCHOR_BODY().replace(TRACE_PATH, `/${emoji(512)}`),
    ANCHOR_BODY().replace(TRACE_PATH, `/${emoji(600)}`),
    ANCHOR_BODY().replace(TRACE_PATH, '/café/日本')
  ]),
  anchors('anchor-payload-cap', [
    ANCHOR_BODY().replace(TRACE_PATH, `/${'a'.repeat(1023)}`) + ' '.repeat(210),
    ANCHOR_BODY() + 'a'.repeat(1300)
  ]),

  // ----- a whole trace file --------------------------------------------------------------------
  {
    id: ID('file-events-rejects-and-blank-lines'),
    run: (c) =>
      c.file(
        [
          T(CREATE()),
          '',
          '\r',
          T(CALL(GETID)) + '\r',
          T(CREATE(), '1'),
          'garbage',
          ANCHOR,
          `${H}${T(CREATE())}`,
          T(`${HELPER} event=create-interface iface=SteamClient021`),
          ''
        ].join('\n')
      )
  },
  {
    id: ID('file-empty-and-blank-only'),
    run: (c) => {
      c.file('')
      c.file('\n\n\r\n')
    }
  },
  {
    id: ID('file-another-app-id-is-all-rejected'),
    run: (c) => c.file([T(CREATE()), T(CALL(GETID))].join('\n'), '1')
  },
  {
    id: ID('file-line-cap'),
    run: (c) => {
      c.sized(APP, 1024, 0)
      c.sized(APP, 1030, 0)
    }
  },
  {
    id: ID('file-byte-cap'),
    run: (c) => {
      c.sized(APP, 3, 262144)
      c.sized(APP, 3, 262145)
      c.sized(APP, 0, 262144)
    }
  },

  // ----- the evidence --------------------------------------------------------------------------
  {
    id: ID('evidence-after-the-last-anchor'),
    run: (c) => {
      // Events before the last anchor are an earlier launch and are not counted.
      c.evidence(
        APP,
        [
          `${H}${ANCHOR}`,
          R(CREATE('SteamClient019')),
          R(CALL('ISteamUser_SteamUser020_BLoggedOn')),
          `${H}${ANCHOR}`,
          R(`pid=300 role=game event=create-interface iface=SteamClient021`),
          R(`pid=300 role=game event=call name=${GETID}`),
          R(`${HELPER} event=create-interface iface=SteamClient021`)
        ].join('\n')
      )
    }
  },
  evidence('evidence-no-anchor-is-empty', [R(CREATE()), R(CALL(GETID))]),
  evidence('evidence-an-anchor-for-another-app-is-no-anchor', [
    `${H}${ANCHOR_BODY('1')}`,
    R(CREATE()),
    R(CALL(GETID))
  ]),
  {
    id: ID('evidence-a-non-digit-app-id-is-empty'),
    run: (c) => {
      for (const id of ['', 'abc', '2199x0', '219990\n', '-1']) {
        c.evidence(id, [`${H}${ANCHOR}`, R(CREATE())].join('\n'))
      }
    }
  },
  evidence('evidence-trace-lines-for-another-app-are-ignored', [
    `${H}${ANCHOR}`,
    R(CREATE(), '1'),
    R(CALL(GETID), '1'),
    R(CREATE())
  ]),
  evidence('evidence-a-trace-line-whose-own-app-differs-from-its-prefix', [
    `${H}${ANCHOR}`,
    `${H}bridge drm [${APP}]: ${T(CREATE(), '1')}`
  ]),
  evidence('evidence-helper-only-trace', [
    `${H}${ANCHOR}`,
    R(`${HELPER} event=create-interface iface=SteamClient021`),
    R(CALL(GETID, HELPER))
  ]),
  evidence('evidence-a-game-pid-equal-to-a-helper-pid-conflicts', [
    `${H}${ANCHOR}`,
    R(CREATE()),
    R(CALL(GETID)),
    R(`pid=200 role=helper event=create-interface iface=SteamClient021`)
  ]),
  evidence('evidence-a-forged-anchor-inside-a-helper-line-is-no-anchor', [
    `${H}bridge helper [${APP}]: [t] FWD unknown ver=x] ${ANCHOR}`,
    R(CREATE()),
    R(CALL(GETID))
  ]),
  evidence('evidence-a-trace-line-without-the-relog-prefix-is-not-counted', [
    `${H}${ANCHOR}`,
    `${H}${T(CREATE())}`,
    T(CREATE()),
    `${H}bridge helper [${APP}]: ${T(CREATE())}`,
    `${H}bridge drm [${APP}] ${T(CREATE())}`,
    `${H}bridge drm [${APP}]:${T(CREATE())}`
  ]),
  evidence('evidence-calls-and-interfaces-keep-first-seen-order', [
    `${H}${ANCHOR}`,
    R(CREATE('SteamClient021')),
    R(CALL('b_call')),
    R(CREATE('SteamUser023')),
    R(CALL('a_call')),
    R(CREATE('SteamClient021')),
    R(CALL('b_call')),
    R(CALL('c_call'))
  ]),
  evidence('evidence-callbacks-and-connection-states-are-sorted', [
    `${H}${ANCHOR}`,
    R(`${GAME} event=callback id=1221 state=3`),
    R(`${GAME} event=callback id=1202 peer=2`),
    R(`${GAME} event=callback id=1221 state=-2`),
    R(`${GAME} event=callback id=504 resp=0`),
    R(`${GAME} event=callback id=1221 state=3`),
    R(`${GAME} event=callback id=7`),
    R(`${GAME} event=callback id=1221 state=10`)
  ]),
  evidence('evidence-lobby-enter-needs-resp-1', [
    `${H}${ANCHOR}`,
    R(`${GAME} event=callback id=504 resp=0`),
    R(`${GAME} event=callback id=504`)
  ]),
  evidence('evidence-lobby-enter-with-resp-1', [
    `${H}${ANCHOR}`,
    R(`${GAME} event=callback id=504 resp=1`)
  ]),
  evidence('evidence-p2p-events-in-order-with-sequence-numbers', [
    `${H}${ANCHOR}`,
    R(CREATE()),
    R(`${GAME} event=callback id=1202 peer=2`),
    R(`${HELPER} event=callback id=1202 peer=2`),
    R(`${GAME} event=apps op=build-id ret=5`),
    R(`${GAME} event=p2p op=accept peer=2 ok=1`),
    R(`${GAME} event=p2p op=send peer=2 bytes=10`),
    R(`${GAME} event=p2p op=read peer=2 bytes=20`),
    R(`${GAME} event=p2p op=accept peer=3 ok=0`)
  ]),
  evidence('evidence-apps-events-count-in-the-sequence-only', [
    `${H}${ANCHOR}`,
    R(`${GAME} event=apps op=build-id ret=5`),
    R(`${GAME} event=apps op=build-id-given ret=6`),
    R(`${GAME} event=p2p op=send peer=2 bytes=1`)
  ]),
  evidence('evidence-an-over-length-line-is-skipped', [
    `${H}${ANCHOR}`,
    R(CREATE()),
    R(CALL('x'.repeat(100))) + ' '.repeat(600),
    R(CALL(GETID))
  ]),
  evidence('evidence-a-line-at-the-length-limit-is-read', [
    `${H}${ANCHOR}`,
    R(CALL('x'.repeat(128)))
  ]),
  evidence('evidence-an-anchor-line-over-the-skip-length-is-no-anchor', [
    // The header's whitespace is free, so the line is long but the payload is a genuine anchor: the evidence read skips a
    // line over 1408 chars before the payload is parsed.
    `(12:00:00) [INFO]:${' '.repeat(1500)}${ANCHOR}`,
    R(CREATE())
  ]),
  evidence('evidence-lines-without-a-header-and-with-crlf', [
    ANCHOR + '\r',
    `bridge drm [${APP}]: ${T(CREATE())}\r`,
    `bridge drm [${APP}]: ${T(CALL(GETID))}\r`
  ]),
  evidence('evidence-a-relog-line-outside-the-grammar-is-skipped', [
    `${H}${ANCHOR}`,
    R(CREATE()),
    R('garbage that is not an event'),
    R(CALL(GETID))
  ]),
  {
    id: ID('evidence-the-considered-line-cap'),
    run: (c) => {
      c.evidenceSized(APP, 'call', 1024)
      c.evidenceSized(APP, 'call', 1100)
    }
  },
  {
    id: ID('evidence-the-p2p-event-cap'),
    run: (c) => {
      c.evidenceSized(APP, 'p2p-send', 256)
      c.evidenceSized(APP, 'p2p-send', 300)
    }
  },

  // ----- the legacy P2P join --------------------------------------------------------------------
  {
    id: ID('score-complete'),
    run: (c) =>
      c.score([
        P(1, 'request', '2'),
        P(2, 'accept', '2', { ok: true }),
        P(3, 'send', '2', { bytes: 5 }),
        P(4, 'read', '2', { bytes: 7 })
      ])
  },
  {
    id: ID('score-partial-missing-the-read'),
    run: (c) =>
      c.score([
        P(1, 'request', '2'),
        P(2, 'accept', '2', { ok: true }),
        P(3, 'send', '2', { bytes: 5 })
      ])
  },
  {
    id: ID('score-zero-byte-send-and-read-do-not-count'),
    run: (c) =>
      c.score([
        P(1, 'request', '2'),
        P(2, 'accept', '2', { ok: true }),
        P(3, 'send', '2', { bytes: 0 }),
        P(4, 'read', '2', { bytes: 0 })
      ])
  },
  {
    id: ID('score-an-accept-before-the-request-does-not-count'),
    run: (c) =>
      c.score([
        P(1, 'accept', '2', { ok: true }),
        P(2, 'request', '2'),
        P(3, 'send', '2', { bytes: 5 }),
        P(4, 'read', '2', { bytes: 7 })
      ])
  },
  {
    id: ID('score-a-refused-accept-after-the-request-still-counts'),
    run: (c) =>
      c.score([
        P(1, 'request', '2'),
        P(2, 'accept', '2', { ok: false }),
        P(3, 'send', '2', { bytes: 5 }),
        P(4, 'read', '2', { bytes: 7 })
      ])
  },
  {
    id: ID('score-the-best-peer-wins-and-a-tie-keeps-the-first'),
    run: (c) => {
      c.score([
        P(1, 'request', '2'),
        P(2, 'send', '3', { bytes: 5 }),
        P(3, 'read', '3', { bytes: 5 }),
        P(4, 'accept', '2', { ok: true })
      ])
      c.score([
        P(1, 'send', '2', { bytes: 1 }),
        P(2, 'read', '3', { bytes: 1 })
      ])
      c.score([
        P(1, 'read', '3', { bytes: 1 }),
        P(2, 'send', '2', { bytes: 1 })
      ])
    }
  },
  {
    id: ID('score-no-events-and-request-only'),
    run: (c) => {
      c.score([])
      c.score([P(1, 'request', '9')])
    }
  },

  // ----- the segment of an app log one launch wrote ---------------------------------------------
  {
    id: ID('segment-slices-from-the-last-genuine-anchor'),
    run: (c) =>
      c.segment(APP, [
        {
          name: 'a',
          mtimeMs: 1,
          text: `junk\n${H}${ANCHOR}\nold\n${H}${ANCHOR}\nA`
        },
        { name: 'b', mtimeMs: 2, text: 'newer' }
      ])
  },
  {
    id: ID('segment-none-without-an-anchor'),
    run: (c) => {
      c.segment(APP, [{ name: 'c', mtimeMs: 1, text: 'x' }])
      c.segment(APP, [])
    }
  },
  {
    id: ID('segment-a-forged-anchor-in-a-helper-line-is-none'),
    run: (c) =>
      c.segment(APP, [
        {
          name: 'd',
          mtimeMs: 1,
          text: `${H}bridge helper [${APP}]: [t] FWD x] ${ANCHOR}`
        }
      ])
  },
  {
    id: ID('segment-the-newest-file-with-an-anchor-wins'),
    run: (c) =>
      c.segment(APP, [
        { name: 'old', mtimeMs: 10, text: `${H}${ANCHOR}\nfrom old\n` },
        { name: 'new', mtimeMs: 20, text: `before\n${H}${ANCHOR}\nfrom new` },
        { name: 'newest', mtimeMs: 30, text: 'no anchor here' }
      ])
  },
  {
    id: ID('segment-an-older-file-when-the-newest-has-none'),
    run: (c) =>
      c.segment(APP, [
        { name: 'newest', mtimeMs: 30, text: 'only events\n' },
        { name: 'old', mtimeMs: 10, text: `${H}${ANCHOR}\nfrom old` }
      ])
  },
  {
    id: ID('segment-appends-newer-files-in-ascending-order'),
    run: (c) =>
      c.segment(APP, [
        { name: 'c', mtimeMs: 30, text: 'third' },
        { name: 'a', mtimeMs: 10, text: `${H}${ANCHOR}\nfirst` },
        { name: 'b', mtimeMs: 20, text: 'second\n' },
        { name: 'older', mtimeMs: 5, text: 'never read' }
      ])
  },
  {
    id: ID('segment-evidence-spans-files'),
    run: (c) =>
      c.segment(APP, [
        {
          name: 'rotated',
          mtimeMs: 10,
          text: [`${H}${ANCHOR}`, R(CREATE())].join('\n')
        },
        {
          name: 'gamelib.log',
          mtimeMs: 20,
          text: [
            R(CALL(GETID)),
            R(`${HELPER} event=create-interface iface=SteamClient021`)
          ].join('\n')
        }
      ])
  },
  {
    id: ID('segment-equal-mtimes-keep-the-order-given'),
    run: (c) => {
      c.segment(APP, [
        { name: 'x', mtimeMs: 5, text: `${H}${ANCHOR}\nfrom x` },
        { name: 'y', mtimeMs: 5, text: `${H}${ANCHOR}\nfrom y` }
      ])
      c.segment(APP, [
        { name: 'y', mtimeMs: 5, text: `${H}${ANCHOR}\nfrom y` },
        { name: 'x', mtimeMs: 5, text: `${H}${ANCHOR}\nfrom x` }
      ])
    }
  },
  {
    id: ID('segment-an-anchor-for-another-app-is-ignored'),
    run: (c) => {
      c.segment(APP, [
        { name: 'a', mtimeMs: 1, text: `${H}${ANCHOR_BODY('1')}\nx` }
      ])
      c.segment('1', [
        { name: 'a', mtimeMs: 1, text: `${H}${ANCHOR_BODY('1')}\nx` }
      ])
    }
  },
  {
    id: ID('segment-a-non-digit-app-id-is-none'),
    run: (c) => {
      for (const id of ['', 'abc', '2199x0']) {
        c.segment(id, [{ name: 'a', mtimeMs: 1, text: `${H}${ANCHOR}` }])
      }
    }
  },
  {
    id: ID('segment-an-anchor-line-the-evidence-read-skips'),
    run: (c) =>
      c.segment(APP, [
        {
          name: 'a',
          mtimeMs: 1,
          text: `(12:00:00) [INFO]:${' '.repeat(1500)}${ANCHOR}\n${R(CREATE())}`
        }
      ])
  },

  // ----- the trace-file writer ------------------------------------------------------------------
  {
    id: ID('prepare-keeps-the-newest-seven-old-launches'),
    seed: {
      ...OLD_ID_FILES(
        [1001, 1002, 1003, 1004, 1005, 1006, 1007, 1008, 1009],
        [1002, 1004]
      ),
      'Games/Demo/steam-bridge/drm/trace/219990-1005.stage.wine.log':
        'stage 1005',
      'Games/Demo/steam-bridge/drm/trace/219990-1001.stage.wine.log':
        'stage 1001',
      'Games/Demo/steam-bridge/drm/trace/219990-1001.overlay.wine.log':
        'overlay 1001',
      'Games/Demo/steam-bridge/drm/trace/1-1001.log': 'another app',
      'Games/Demo/steam-bridge/drm/trace/2199901-1001.log': 'a longer app id',
      'Games/Demo/steam-bridge/drm/trace/219990-x.log': 'not a launch id',
      'Games/Demo/steam-bridge/drm/trace/notes.txt': 'notes',
      'Games/Demo/steam-bridge/overlay/trace/219990-1001.log':
        'the overlay root is not pruned'
    },
    run: (c) => c.prepare(join(c.home, 'Games', 'Demo'), APP, 1795953600123)
  },
  {
    id: ID('prepare-the-first-launch-makes-the-trace-root-private'),
    run: (c) => c.prepare(join(c.home, 'Games', 'Demo'), APP, 1795953600000)
  },
  {
    id: ID('prepare-fewer-than-eight-launches-removes-nothing'),
    seed: OLD_ID_FILES([5, 6, 7, 8, 9]),
    run: (c) => c.prepare(join(c.home, 'Games', 'Demo'), APP, 2000)
  },
  {
    id: ID('prepare-exactly-seven-old-launches-removes-nothing'),
    seed: OLD_ID_FILES([1, 2, 3, 4, 5, 6, 7]),
    run: (c) => c.prepare(join(c.home, 'Games', 'Demo'), APP, 2000)
  },
  {
    id: ID('prepare-an-orphan-wine-log-is-pruned-with-its-launch'),
    seed: {
      ...OLD_ID_FILES([10, 11, 12, 13, 14, 15, 16], [10]),
      'Games/Demo/steam-bridge/drm/trace/219990-3.wine.log': 'orphan wine log'
    },
    run: (c) => c.prepare(join(c.home, 'Games', 'Demo'), APP, 2000)
  },
  {
    id: ID('prepare-ids-compare-as-numbers'),
    seed: OLD_ID_FILES([9, 10, 100, 99, 7, 8, 11, 12]),
    run: (c) => c.prepare(join(c.home, 'Games', 'Demo'), APP, 2000)
  },
  {
    id: ID('prepare-a-link-or-directory-named-like-a-log-is-left-alone'),
    seed: OLD_ID_FILES([1, 2, 3, 4, 5, 6, 7, 8]),
    run: (c) =>
      c.prepare(join(c.home, 'Games', 'Demo'), APP, 2000, [
        {
          kind: 'symlink',
          path: join(c.home, 'Games/Demo/steam-bridge/drm/trace/219990-0.log'),
          to: join(c.home, 'Games/Demo/steam-bridge/drm/trace/219990-8.log')
        },
        {
          kind: 'dir',
          path: join(
            c.home,
            'Games/Demo/steam-bridge/drm/trace/219990-0.wine.log'
          )
        }
      ])
  },
  {
    id: ID('prepare-a-loose-trace-root-is-made-private'),
    seed: OLD_ID_FILES([1]),
    run: (c) =>
      c.prepare(join(c.home, 'Games', 'Demo'), APP, 2000, [
        {
          kind: 'chmod',
          path: join(c.home, 'Games/Demo/steam-bridge/drm/trace'),
          size: 0o755
        }
      ])
  },
  {
    id: ID('prepare-refuses-a-relative-app-folder'),
    run: (c) => {
      c.prepare('Games/Demo', APP, 2000)
      c.prepare('', APP, 2000)
    }
  },
  {
    id: ID('prepare-refuses-a-control-character-in-the-app-folder'),
    run: (c) => c.prepare(`${c.home}/Games/De\u0001mo`, APP, 2000)
  },
  {
    id: ID('prepare-refuses-an-app-id-that-is-not-one-to-ten-digits'),
    run: (c) => {
      c.prepare(join(c.home, 'Games', 'Demo'), 'abc', 2000)
      c.prepare(join(c.home, 'Games', 'Demo'), '12345678901', 2000)
      c.prepare(join(c.home, 'Games', 'Demo'), '', 2000)
    }
  },
  {
    id: ID('prepare-refuses-a-trace-root-that-is-a-link'),
    run: (c) => {
      c.prepare(join(c.home, 'Games', 'Demo'), APP, 2000, [
        { kind: 'dir', path: join(c.home, 'elsewhere') },
        { kind: 'dir', path: join(c.home, 'Games/Demo/steam-bridge/drm') },
        {
          kind: 'symlink',
          path: join(c.home, 'Games/Demo/steam-bridge/drm/trace'),
          to: join(c.home, 'elsewhere')
        }
      ])
    }
  },
  {
    id: ID('prepare-the-launch-id-is-the-truncated-stamp'),
    run: (c) => {
      c.prepare(join(c.home, 'Games', 'Demo'), APP, 1795953600123.9)
      c.prepare(join(c.home, 'Games', 'Demo'), APP, 0)
    }
  },

  // ----- the relog writer -----------------------------------------------------------------------
  {
    id: ID('relog-a-trace-file-with-events'),
    seed: {
      'Games/Demo/steam-bridge/drm/trace/219990-1.log': [
        T(CREATE()),
        T(CALL(GETID)),
        'garbage',
        T(CREATE(), '1'),
        '',
        T(`${HELPER} event=create-interface iface=SteamClient021`),
        T(`${GAME} event=callback id=1202 peer=2`) + '\r',
        T(`${GAME} event=callback id=504 resp=1`),
        T(`${GAME} event=p2p op=send peer=2 bytes=64`),
        T(`${GAME} event=apps op=build-id ret=3`)
      ].join('\n')
    },
    run: (c) =>
      c.relog(
        APP,
        join(c.home, 'Games/Demo/steam-bridge/drm/trace/219990-1.log')
      )
  },
  {
    id: ID('relog-never-copies-raw-bytes'),
    seed: {
      'Games/Demo/steam-bridge/drm/trace/219990-2.log': [
        ANCHOR,
        `${H}${ANCHOR}`,
        `bridge drm [${APP}]: ${T(CREATE())}`,
        `${T(CREATE())} injected=1`,
        T(CREATE()).replace('role=game', 'role=game\u0001'),
        T(CREATE()),
        `${T(CALL('after_a_forged_line'))}\r`
      ].join('\n')
    },
    run: (c) =>
      c.relog(
        APP,
        join(c.home, 'Games/Demo/steam-bridge/drm/trace/219990-2.log')
      )
  },
  {
    id: ID('relog-an-empty-file'),
    seed: { 'Games/Demo/steam-bridge/drm/trace/219990-3.log': '' },
    run: (c) =>
      c.relog(
        APP,
        join(c.home, 'Games/Demo/steam-bridge/drm/trace/219990-3.log')
      )
  },
  {
    id: ID('relog-another-app-id-is-all-rejected'),
    seed: {
      'Games/Demo/steam-bridge/drm/trace/219990-4.log': [
        T(CREATE(), '1'),
        T(CALL(GETID), '1')
      ].join('\n')
    },
    run: (c) =>
      c.relog(
        APP,
        join(c.home, 'Games/Demo/steam-bridge/drm/trace/219990-4.log')
      )
  },
  {
    id: ID('relog-missing'),
    run: (c) =>
      c.relog(
        APP,
        join(c.home, 'Games/Demo/steam-bridge/drm/trace/219990-5.log'),
        [
          {
            kind: 'dir',
            path: join(c.home, 'Games/Demo/steam-bridge/drm/trace')
          }
        ]
      )
  },
  {
    id: ID('relog-refused-a-symlink'),
    run: (c) =>
      c.relog(
        APP,
        join(c.home, 'Games/Demo/steam-bridge/drm/trace/219990-6.log'),
        [
          {
            kind: 'file',
            path: join(c.home, 'Games/Demo/steam-bridge/drm/trace/real.log'),
            to: T(CREATE())
          },
          {
            kind: 'symlink',
            path: join(
              c.home,
              'Games/Demo/steam-bridge/drm/trace/219990-6.log'
            ),
            to: join(c.home, 'Games/Demo/steam-bridge/drm/trace/real.log')
          }
        ]
      )
  },
  {
    id: ID('relog-refused-a-directory'),
    run: (c) =>
      c.relog(
        APP,
        join(c.home, 'Games/Demo/steam-bridge/drm/trace/219990-7.log'),
        [
          {
            kind: 'dir',
            path: join(c.home, 'Games/Demo/steam-bridge/drm/trace/219990-7.log')
          }
        ]
      )
  },
  {
    id: ID('relog-oversize'),
    run: (c) => {
      c.relog(
        APP,
        join(c.home, 'Games/Demo/steam-bridge/drm/trace/219990-8.log'),
        [
          {
            kind: 'sparse',
            path: join(
              c.home,
              'Games/Demo/steam-bridge/drm/trace/219990-8.log'
            ),
            size: 262145
          }
        ]
      )
    }
  },
  {
    id: ID('relog-a-file-at-the-byte-cap-is-read'),
    run: (c) =>
      c.relog(
        APP,
        join(c.home, 'Games/Demo/steam-bridge/drm/trace/219990-9.log'),
        [
          {
            kind: 'sparse',
            path: join(
              c.home,
              'Games/Demo/steam-bridge/drm/trace/219990-9.log'
            ),
            size: 262144
          }
        ]
      )
  },
  {
    id: ID('relog-error-the-parent-of-the-trace-file-is-a-file'),
    run: (c) =>
      c.relog(
        APP,
        join(c.home, 'Games/Demo/steam-bridge/drm/trace/219990-10.log/x'),
        [
          {
            kind: 'file',
            path: join(
              c.home,
              'Games/Demo/steam-bridge/drm/trace/219990-10.log'
            ),
            to: 'a file where a directory should be'
          }
        ]
      )
  }
]

const CASE_IDS = CASES.map((c) => c.id)

/** The generated text of a `*_sized` step, built identically by the Rust replay. */
function sizedText(lines: number, totalChars: number): string {
  const body = Array.from(
    { length: lines },
    () => `[drm-trace] appId=${APP} pid=1 role=game event=call name=a`
  ).join('\n')
  if (totalChars === 0) return body
  const pad = totalChars - body.length - (lines > 0 ? 1 : 0)
  if (pad < 0) throw new Error('the generated text is longer than totalChars')
  return `${body}${lines > 0 ? '\n' : ''}${' '.repeat(pad)}`
}

function evidenceSizedText(
  appId: string,
  kind: 'call' | 'p2p-send',
  count: number
): string {
  const out = [`${H}${ANCHOR_BODY(appId)}`]
  for (let i = 0; i < count; i++) {
    out.push(
      kind === 'call'
        ? R(`${GAME} event=call name=c${i}`, appId)
        : R(`${GAME} event=p2p op=send peer=2 bytes=${i + 1}`, appId)
    )
  }
  return out.join('\n')
}

function applySetup(setup: Setup[]): void {
  for (const s of setup) {
    mkdirSync(dirname(s.path), { recursive: true })
    if (s.kind === 'dir') mkdirSync(s.path, { recursive: true })
    else if (s.kind === 'chmod') chmodSync(s.path, s.size ?? 0o700)
    else if (s.kind === 'file') writeFileSync(s.path, s.to ?? '')
    else if (s.kind === 'sparse') {
      writeFileSync(s.path, '')
      truncateSync(s.path, s.size ?? 0)
    } else if (s.to !== undefined) symlinkSync(s.to, s.path)
  }
}

function runCase(p: SteamBridgeOracleProfile, def: TraceCase): GoldenStep[] {
  const steps: GoldenStep[] = []
  const rec = (op: string, input: unknown, result: unknown): void => {
    steps.push(recordStep(p, op, input, result))
  }
  const withTree = (
    folder: string,
    op: string,
    input: unknown,
    result: unknown
  ): void => {
    steps.push({
      ...recordStep(p, op, input, result),
      tree: treeManifest(folder)
    })
  }
  def.run({
    home: p.home,
    line: (line) => {
      rec('parse_drm_trace_line', { line }, parseDrmTraceLine(line))
      const event = parseDrmTraceLine(line)
      if (event !== null) {
        rec('format_drm_trace_line', { event }, formatDrmTraceLine(event))
      }
    },
    parse: (line) => {
      rec('parse_drm_trace_line', { line }, parseDrmTraceLine(line))
    },
    format: (event) => {
      rec('format_drm_trace_line', { event }, formatDrmTraceLine(event))
    },
    payload: (line) => {
      rec('app_log_payload', { line }, appLogPayload(line))
    },
    anchor: (payload) => {
      rec('parse_drm_launch_anchor', { payload }, parseDrmLaunchAnchor(payload))
    },
    file: (text, appId = APP) => {
      rec(
        'parse_drm_trace_file',
        { appId, text },
        parseDrmTraceFile(text, appId)
      )
    },
    sized: (appId, lines, totalChars) => {
      const parsed = parseDrmTraceFile(sizedText(lines, totalChars), appId)
      rec(
        'parse_drm_trace_file_sized',
        { appId, lines, totalChars },
        parsed.status === 'oversize'
          ? parsed
          : {
              status: 'ok',
              events: parsed.events.length,
              rejected: parsed.rejected,
              first: parsed.events[0] ?? null,
              last: parsed.events[parsed.events.length - 1] ?? null
            }
      )
    },
    evidence: (appId, text) => {
      rec(
        'extract_drm_evidence',
        { appId, text },
        extractDrmEvidence(appId, text)
      )
    },
    evidenceSized: (appId, kind, count) => {
      const e = extractDrmEvidence(appId, evidenceSizedText(appId, kind, count))
      rec(
        'extract_drm_evidence_sized',
        { appId, kind, count },
        {
          anchored: e.anchored,
          calls: e.gameCalls.length,
          firstCall: e.gameCalls[0] ?? null,
          lastCall: e.gameCalls[e.gameCalls.length - 1] ?? null,
          p2p: e.gameP2p.length,
          firstSeq: e.gameP2p[0]?.seq ?? null,
          lastSeq: e.gameP2p[e.gameP2p.length - 1]?.seq ?? null
        }
      )
    },
    score: (events) => {
      rec('score_legacy_p2p_join', { events }, scoreLegacyP2pJoin(events))
    },
    segment: (appId, files) => {
      const location = drmAppLogSegmentLocation(appId, files)
      const segment = drmAppLogSegmentFor(appId, files)
      expect(location === null).toBe(segment === null)
      rec(
        'drm_app_log_segment_for',
        { appId, files },
        {
          location,
          segment,
          evidence: segment === null ? null : extractDrmEvidence(appId, segment)
        }
      )
    },
    prepare: (appFolder, appId, now, setup = []) => {
      applySetup(setup)
      const r = prepareDrmTraceFile(appFolder, appId, now)
      const result =
        r.status === 'ok'
          ? {
              status: 'ok',
              traceFile: r.traceFile,
              traceRoot: r.traceRoot,
              traceRootMode: (statSync(r.traceRoot).mode & 0o777).toString(8)
            }
          : { status: 'error', cause: r.cause }
      // The tree is the one folder every case works in; it exists even when the call refused before making anything.
      const games = join(p.home, 'Games')
      mkdirSync(games, { recursive: true })
      withTree(
        games,
        'prepare_drm_trace_file',
        { appFolder, appId, now, setup },
        result
      )
    },
    relog: (appId, traceFile, setup = []) => {
      applySetup(setup)
      ;(logInfo as jest.Mock).mockClear()
      const r = relogDrmTrace(appId, traceFile)
      const written = (logInfo as jest.Mock).mock.calls.map(
        (call) => (call as unknown[])[0] as string
      )
      rec(
        'relog_drm_trace',
        { appId, traceFile, setup },
        { ...r, lines: written }
      )
    }
  })
  return steps
}

const TAG: GateTag = 'none'

describe('steam bridge oracle: drm_trace', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await withSteamBridgeOracleProfile((p) => {
      const seed = def.seed ?? {}
      seedFiles(p, seed)
      const steps = runCase(p, def)
      const recorded = JSON.stringify(steps)
      expect(recorded).not.toContain('/Users/')
      expect(steps.length).toBeGreaterThan(0)
      writeOrCompareGolden(
        FAMILY,
        def.id,
        goldenCase(p, {
          family: FAMILY,
          case: def.id,
          tag: TAG,
          seed: { files: seed },
          steps
        }),
        MODE
      )
      return Promise.resolve()
    })
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, DRM_TRACE_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, DRM_TRACE_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, DRM_TRACE_FLOOR)
  })
})
