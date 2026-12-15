/**
 * Source pin of the backend's i18next interpolation census (quick 261204-bjt, after 261204-7je).
 *
 * The per-surface rule. i18next escapes interpolated values for HTML by default. An OS notification, a MESSAGE
 * frame (MessageBoxModal's default branch, a React text node) and a native message box (rfd) show text as given,
 * so an escaped value reaches the user as `Baldur&#39;s Gate 3`. So does a value text (an InstallResult error, a
 * log line): it is shown or re-interpolated later, and the later surface escapes it itself if it is an ERROR frame.
 * Plain and value text therefore takes `interpolation: { escapeValue: false }`. ERROR-frame text keeps the
 * escaping default, because MessageBoxModal's `decodeHTML` decodes it; unescaped, a `&lt;` in a value would decode.
 *
 * The three classes, per options-carrying translate call (`i18next.t(` or a bare `t(` imported from i18next):
 * - plain: the text reaches a plain-text surface or is a value; the call must pass the option;
 * - escaped: the text reaches an ERROR frame; the call must not pass it;
 * - inert: no interpolated value can hold an escapable character (a number, `\n`, a defaultValue or `ns` only),
 *   so the option would change nothing; neither is asserted.
 *
 * 95.3-17: the bridge update module's three plain copies (refused while running, branch unknown, not enough disk) are
 * rendered by `gamelib-steambridge` through `Copies::t_unescaped` and are rows of `gamelib-i18n`'s rendered golden
 * (95.3-13); the module and its entry are gone.
 *
 * What this covers: the files in CENSUS, whose options-carrying calls must be exactly the classified keys, and
 * every file under `src/backend/storeManagers/steam/`, which must be in CENSUS once it has an options-carrying call.
 * What it does not: other backend files, the renderer's `t()` (its init sets `escapeValue: false`) and Rust (see
 * gamelib-i18n's `t` / `t_unescaped` docs). `gog/setup.ts` is left out on purpose: batch neighbour 261204-bjw edits
 * it, and its one call already passes the option.
 *
 * Merged into Phase 90.2 (plan 90.2-28), where four of the original files had moved: `gameLaunch.ts` to
 * `bridge/bridgeLaunchNotices.ts` (90.2-16), `gameLaunchOverlay.ts` to `bridge/overlay/launchOverlay.ts`, and
 * `gameInstall.ts`'s engine download to `bridgeInstallDriver.ts` (then `gameInstallBridge.ts`); `updateLaunchPrompt.ts` (five plain calls) and
 * `depotErrors.ts` (one inert call) went to Rust in Phase 90.1, where gamelib-steaminstall `update.rs` renders the
 * five prompts through `t_unescaped` and `errors.rs` keeps the escaping `t`.
 */
import { readFileSync, readdirSync } from 'node:fs'
import { join, relative, sep } from 'node:path'

import { stripSourceComments } from '../testUtils/stripSourceComments'

const REPO_ROOT = join(__dirname, '..', '..', '..')
const STEAM_DIR = join(REPO_ROOT, 'src', 'backend', 'storeManagers', 'steam')

interface CensusFile {
  file: string
  plain: string[]
  escaped: string[]
  inert: string[]
}

const CENSUS: CensusFile[] = [
  {
    file: 'src/backend/storeManagers/steam/gameEngineDialogs.ts',
    plain: [
      'gamelib:steam.engine.downloadFailed',
      'gamelib:steam.engine.restoreFailed',
      'gamelib:steam.engine.sharedBottle',
      'gamelib:steam.engine.markerNewer',
      'gamelib:steam.engine.drmSwitchRefused'
    ],
    escaped: [],
    inert: []
  },
  {
    file: 'src/backend/storeManagers/steam/bridge/bridgeLaunchNotices.ts',
    plain: [
      'gamelib:steam.bridge.drm.detail',
      'gamelib:steam.engine.crossoverRequired.drm',
      'gamelib:steam.engine.crossoverRequired.bottled',
      'gamelib:steam.engine.downloadFailed',
      'gamelib:steam.engine.overrideUnavailable',
      'gamelib:steam.engine.selectionRejected',
      'gamelib:steam.engine.restoreFailed',
      'gamelib:steam.engine.sharedBottle',
      'gamelib:steam.engine.markerNewer'
    ],
    escaped: [],
    inert: []
  },
  {
    file: 'src/backend/storeManagers/steam/engine/pinnedEngine.ts',
    plain: ['gamelib:steam.engine.downloadFailed'],
    escaped: [],
    inert: []
  },
  {
    file: 'src/backend/storeManagers/steam/bridge/overlay/launchOverlay.ts',
    plain: ['gamelib:steam.overlay.toast.body'],
    escaped: [],
    inert: []
  },
  // 94-30: the `src/backend/humble/expirationAlerts.ts` entry is deleted with the file (the expiration alerts are Rust's).
  {
    file: 'src/backend/storeManagers/nile/setup.ts',
    plain: ['gamelib:box.nile.setupFailed.message'],
    escaped: [],
    inert: []
  },
  {
    file: 'src/backend/downloadmanager/utils.ts',
    plain: [],
    escaped: ['gamelib:box.error.install.failed'],
    inert: ['gamelib:box.error.install.stalled']
  },
  {
    file: 'src/backend/sidecar/installFlowRegistration.ts',
    plain: [],
    escaped: ['box.error.moving'],
    inert: []
  },
  // 91.2-14: the `legendary/launchFailure.ts` entry (3 escaped calls) is deleted with the file (Epic's launch is Rust's).
  {
    file: 'src/backend/sidecar/appShellFlowRegistration.ts',
    plain: [],
    escaped: [],
    inert: ['box.warning.snap.message', 'box.warning.snap.checkbox']
  },
  {
    file: 'src/backend/gamedetails/dispatch.ts',
    plain: [],
    escaped: [],
    inert: ['launch.default']
  }
]

interface TranslateCall {
  /** The first argument when it is a single- or double-quoted literal, else null. */
  key: string | null
  /** Whether a later argument is an object literal. */
  hasOptions: boolean
  /** Whether that options argument passes `escapeValue: false`. */
  unescaped: boolean
  /** The call's first line, comment-stripped, for failure messages. */
  snippet: string
}

const QUOTES = new Set(["'", '"', '`'])
const OPENERS = new Set(['(', '{', '['])
const CLOSERS = new Set([')', '}', ']'])

/** Index just past the string literal opening at `i` (escapes and template `${...}` included). */
function skipString(text: string, i: number): number {
  const quote = text.charAt(i)
  let at = i + 1
  while (at < text.length) {
    const c = text.charAt(at)
    if (c === '\\') {
      at += 2
      continue
    }
    if (quote === '`' && c === '$' && text.charAt(at + 1) === '{') {
      at = skipBalanced(text, at + 2)
      continue
    }
    if (c === quote) return at + 1
    at++
  }
  return at
}

/** Index just past the closer that balances an opener already consumed before `i`. */
function skipBalanced(text: string, i: number): number {
  let depth = 0
  let at = i
  while (at < text.length) {
    const c = text.charAt(at)
    if (QUOTES.has(c)) {
      at = skipString(text, at)
      continue
    }
    if (OPENERS.has(c)) depth++
    else if (CLOSERS.has(c)) {
      if (depth === 0) return at + 1
      depth--
    }
    at++
  }
  return at
}

/** Every `i18next.t(` and bare `t(` call in comment-stripped source, nested calls included. */
function scanTranslateCalls(source: string): TranslateCall[] {
  const text = stripSourceComments(source)
  const calls: TranslateCall[] = []
  const opener = /i18next\.t\(|(^|[^A-Za-z0-9_$.])t\(/g
  let match: RegExpExecArray | null
  while ((match = opener.exec(text)) !== null) {
    const start = match.index + match[0].length
    const args: string[] = []
    let depth = 0
    let at = start
    let argStart = start
    while (at < text.length) {
      const c = text.charAt(at)
      if (QUOTES.has(c)) {
        at = skipString(text, at)
        continue
      }
      if (OPENERS.has(c)) depth++
      else if (CLOSERS.has(c)) {
        if (depth === 0) break
        depth--
      } else if (c === ',' && depth === 0) {
        args.push(text.slice(argStart, at))
        argStart = at + 1
      }
      at++
    }
    args.push(text.slice(argStart, at))
    const first = (args[0] ?? '').trim()
    const literal = /^(['"])((?:\\.|(?!\1).)*)\1$/.exec(first)
    const options = args.slice(1).find((arg) => arg.trim().startsWith('{'))
    calls.push({
      key: literal ? (literal[2] ?? null) : null,
      hasOptions: options !== undefined,
      unescaped: options !== undefined && /escapeValue:\s*false/.test(options),
      snippet: text.slice(match.index, start + 60).split('\n')[0] ?? ''
    })
    // Resume inside the arguments, so a call nested in another call's arguments is found too.
    opener.lastIndex = start
  }
  return calls
}

function optionCalls(relPath: string): TranslateCall[] {
  const source = readFileSync(join(REPO_ROOT, relPath), 'utf8')
  return scanTranslateCalls(source).filter((call) => call.hasOptions)
}

function toRepoRel(abs: string): string {
  return relative(REPO_ROOT, abs).split(sep).join('/')
}

function walkSteam(dir: string, out: string[]): void {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const full = join(dir, entry.name)
    if (entry.isDirectory()) {
      if (entry.name === '__tests__') continue
      walkSteam(full, out)
    } else if (entry.name.endsWith('.ts') && !entry.name.includes('.test.')) {
      out.push(full)
    }
  }
}

describe('plain-text interpolation census (quick 261204-bjt)', () => {
  it('the table holds 17 plain, 2 escaped and 4 inert calls', () => {
    const count = (pick: (f: CensusFile) => string[]) =>
      CENSUS.reduce((sum, f) => sum + pick(f).length, 0)
    expect({
      files: CENSUS.length,
      plain: count((f) => f.plain),
      escaped: count((f) => f.escaped),
      inert: count((f) => f.inert)
      // 94-30: 12 files and 26 plain calls before expirationAlerts.ts (4 plain) was deleted with src/backend/humble/.
      // 95.3-17: 11 files and 22 plain calls before the bridge update module (3 plain) was deleted.
      // 96.2-22: 19 plain calls before 96.2-20 deleted the didntStart.body call with the TS deadline callback.
      // 91.2-14 (main): 11 files and 5 escaped calls before launchFailure.ts (3 escaped) was deleted.
      // Merge of main into phase/95 (2026-12-11): both deletions apply, 9 files, 18 plain, 2 escaped.
      // 96.4-03: 17 plain; `exitedBeforeStartText` (1 plain) was deleted, Rust renders the notice.
    }).toEqual({ files: 9, plain: 17, escaped: 2, inert: 4 })
  })

  it('every steam file with an options-carrying translate call is classified', () => {
    const files: string[] = []
    walkSteam(STEAM_DIR, files)
    const classified = new Set(CENSUS.map((f) => f.file))
    const unclassified = files
      .map(toRepoRel)
      .filter((rel) => !classified.has(rel))
      .map((rel) => ({ rel, keys: optionCalls(rel).map((c) => c.key) }))
      .filter(({ keys }) => keys.length > 0)
      .map(({ rel, keys }) => `${rel}: ${keys.join(', ')}`)
    expect(unclassified).toEqual([])
  })

  describe.each(CENSUS)('$file', ({ file, plain, escaped, inert }) => {
    it('its options-carrying calls are exactly the classified keys', () => {
      const calls = optionCalls(file)
      const unkeyed = calls
        .filter((c) => c.key === null)
        .map((c) => `non-literal key at: ${c.snippet}`)
      expect(unkeyed).toEqual([])
      expect(calls.map((c) => c.key).sort()).toEqual(
        [...plain, ...escaped, ...inert].sort()
      )
    })

    it('every plain call passes interpolation: { escapeValue: false }', () => {
      const missing = optionCalls(file)
        .filter((c) => c.key !== null && plain.includes(c.key))
        .filter((c) => !c.unescaped)
        .map((c) => c.key)
      expect(missing).toEqual([])
    })

    it('no ERROR-frame call passes it', () => {
      const unescaped = optionCalls(file)
        .filter((c) => c.key !== null && escaped.includes(c.key))
        .filter((c) => c.unescaped)
        .map((c) => c.key)
      expect(unescaped).toEqual([])
    })
  })
})
