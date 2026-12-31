/**
 * Phase 80 plan 03 (D-03, RESEARCH Pitfall 2): renders every Steam-poll notification through the
 * REAL i18next, configured exactly as the Node sidecar configured it, and writes the strings to
 * `src-tauri/crates/gamelib-i18n/tests/fixtures/rendered.json`. The Rust `gamelib-i18n` crate's
 * test asserts it renders identically, so the two stacks cannot drift.
 *
 * Run: node meta/runTs.cjs --bundle --platform=node --target=node22 meta/genI18nGolden.ts
 *
 * The init options below were copied from the Node sidecar's `bootstrap.ts`, deleted in Phase 99
 * (`state.i18nReady = i18next.use(Backend).init({...})`): fs backend with a function `loadPath`
 * over `localeFileSegments`, `returnEmptyString/returnNull: false`, `fallbackLng: 'en'`,
 * `i18nextLanguageOptions(language)`, `ns: ['translation','gamelib']`, `defaultNS: 'translation'`.
 * The init set NO `interpolation` option, so i18next's default `escapeValue: true` applies:
 * interpolated values are HTML-escaped (`&` becomes `&amp;`). Rust must reproduce that.
 */
import { readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { createInstance } from 'i18next'
import Backend from 'i18next-fs-backend/cjs'
import {
  i18nextLanguageOptions,
  localeFileSegments,
  supportedLanguages,
  toI18nextCode
} from '../src/common/languages'

export interface GoldenRow {
  language: string
  key: string
  default: string
  params: Record<string, string | number>
  /** Present only when `false`: the row is one the TS renders with `escapeValue: false`. */
  escapeValue?: false
  rendered: string
}

interface Case {
  key: string
  default: string
  params: Record<string, string | number>
  /** `false` where the TS passes `interpolation: { escapeValue: false }` (a dialog message or the Humble expiry digest). */
  escapeValue?: boolean
}

// cwd, not __dirname: the bundle runs from a private temp dir (meta/runTs.cjs). Run from the repo root.
const REPO_ROOT = process.cwd()
const LOCALES_DIR = join(REPO_ROOT, 'public', 'locales')
export const GOLDEN_PATH = join(
  REPO_ROOT,
  'src-tauri',
  'crates',
  'gamelib-i18n',
  'tests',
  'fixtures',
  'rendered.json'
)

/** Every notification the Steam polls send (80-01-SUMMARY effect inventory). */
const POLL_CASES: Case[] = [
  {
    key: 'steam.waitingForSteam.notify',
    default: 'Restart Steam to finish installing {{game}}',
    params: { game: 'Test Game' }
  },
  {
    key: 'notify.install.finished',
    default: 'Installation Finished',
    params: {}
  },
  {
    key: 'steam.download.notify.depotSkipped',
    default:
      "Installed without depot {{depots}}. Steam wouldn't release its key for this account, so that content was skipped — the game should still run.",
    params: { depots: '2001, 2002' }
  },
  {
    key: 'gamelib:steam.uninstall.copySurvives',
    default:
      'Removed the {{removed}} copy. A {{survivor}} copy is still installed. To remove it too, uninstall the game again.',
    params: { removed: 'Mac Steam', survivor: 'Steam bridge' }
  },
  {
    key: 'notify.uninstalled',
    default: 'Game Uninstalled',
    params: {}
  },
  {
    key: 'gamelib:steam.resumeAvailable.notify',
    default:
      'An interrupted install for {{game}} is ready to resume — click Install to continue',
    params: { game: 'Test Game' }
  }
]

/** Edge cases beyond the poll keys; run for every language too. */
const EDGE_CASES: Case[] = [
  // Characters escapeValue touches (T-80-06).
  {
    key: 'steam.waitingForSteam.notify',
    default: 'Restart Steam to finish installing {{game}}',
    params: { game: `Tom & Jerry's <b>"Cheese"</b>` }
  },
  // Missing from every locale: inline default, interpolated.
  {
    key: 'steam.noSuchKey.anywhere',
    default: 'Inline fallback for {{game}}',
    params: { game: 'Test Game' }
  },
  // Same, in an explicit namespace.
  {
    key: 'gamelib:steam.noSuchKey.anywhere',
    default: 'Inline gamelib fallback',
    params: {}
  },
  // Param the default names but the call does not supply.
  {
    key: 'steam.noSuchKey.unknownParam',
    default: 'Hello {{who}} and {{ spaced }}',
    params: { spaced: 'S' }
  },
  // Numeric param.
  {
    key: 'steam.noSuchKey.numeric',
    default: 'Count {{n}}',
    params: { n: 3 }
  }
]

/** A name that carries every character `escapeValue` touches, to prove the escaping per row. */
const HOSTILE = `Tom & Jerry's <b>"Cheese"</b> / Co`

/**
 * The Humble expiry digest and the shortcut and Steam-shortcut strings the Rust shell renders
 * (94-09, Pitfall 8 and 11). The defaults and params are the ones the TS call sites passed
 * (`humble/expirationAlerts.ts`, `sidecar/shortcutsFlowRegistration.ts`,
 * `shortcuts/nonesteamgame/nonesteamgame.ts`, all deleted). `showErrorInFrontend`'s dialog message is the one
 * the TS renders unescaped, and so is the Humble expiry digest (every call passes
 * `interpolation: { escapeValue: false }`, since the OS notification is plain text, quick
 * 261128-3qh). Those rows carry `escapeValue: false` and Rust replays them through
 * `Catalog::t_unescaped`; every other row goes through `Catalog::t`.
 *
 * `count` rows: the `en` catalog holds `expiringBodyPlural`, `_one` and `_other` with the
 * same text, which is why Rust's base-key lookup agrees with i18next's plural resolution here (the
 * crate does not port plural suffixes; this golden fails if the three ever diverge).
 */
const HUMBLE_SHORTCUT_CASES: Case[] = [
  // The expiry digest (count 1 is the single copy, the plural copy runs for 2 and more).
  {
    key: 'humble.notification.expiringTitleSingle',
    default: 'Humble key expiring',
    params: {},
    escapeValue: false
  },
  {
    key: 'humble.notification.expiringTitlePlural',
    default: 'Humble keys expiring',
    params: {},
    escapeValue: false
  },
  {
    key: 'humble.notification.expiringBodySingle',
    default: "{{title}}'s Humble key now expires on {{date}}",
    params: { title: 'Fake Game One', date: '1/2/2027' },
    escapeValue: false
  },
  {
    key: 'humble.notification.expiringBodySingle',
    default: "{{title}}'s Humble key now expires on {{date}}",
    params: { title: HOSTILE, date: '12/31/2027' },
    escapeValue: false
  },
  {
    key: 'humble.notification.expiringBodyPlural',
    default: '{{count}} Humble keys gained expiration dates',
    params: { count: 1 },
    escapeValue: false
  },
  {
    key: 'humble.notification.expiringBodyPlural',
    default: '{{count}} Humble keys gained expiration dates',
    params: { count: 2 },
    escapeValue: false
  },
  {
    key: 'humble.notification.expiringBodyPlural',
    default: '{{count}} Humble keys gained expiration dates',
    params: { count: 5 },
    escapeValue: false
  },
  // The shortcut toasts (`box.shortcuts.*`, `shortcutsFlowRegistration.ts`).
  { key: 'box.shortcuts.title', default: 'Shortcuts', params: {} },
  {
    key: 'box.shortcuts.error',
    default: 'Shortcuts could not be created. See the log for details.',
    params: {}
  },
  {
    key: 'box.shortcuts.error-remove',
    default: 'Shortcuts could not be removed. See the log for details.',
    params: {}
  },
  {
    key: 'box.shortcuts.message',
    default: 'Shortcuts were created on Desktop and Start Menu',
    params: {}
  },
  {
    key: 'box.shortcuts.message-mac',
    default: 'Shortcuts were created on the Applications folder',
    params: {}
  },
  {
    key: 'gamelib:box.shortcuts.messageMacDesktop',
    default:
      'Shortcuts were created in the Applications folder and on the Desktop',
    params: {}
  },
  {
    key: 'box.shortcuts.message-remove',
    default: 'Shortcuts were removed from Desktop and Start Menu',
    params: {}
  },
  {
    key: 'box.shortcuts.message-remove-mac',
    default: 'Shortcuts were removed from the Applications folder',
    params: {}
  },
  {
    key: 'gamelib:box.shortcuts.messageRemoveMacDesktop',
    default:
      'Shortcuts were removed from the Applications folder and the Desktop',
    params: {}
  },
  // The Steam shortcut notifications (`nonesteamgame.ts`), escaped like the TS renders them.
  {
    key: 'notify.finished.add.steam.title',
    default: 'Added to Steam',
    params: {}
  },
  {
    key: 'notify.finished.remove.steam.title',
    default: 'Removed from Steam',
    params: {}
  },
  {
    key: 'notify.finished.add.steam.success',
    default:
      '{{game}} was successfully added to Steam. A restart of Steam is required for changes to take effect.',
    params: { game: 'Fake Game One' }
  },
  {
    key: 'notify.finished.add.steam.success',
    default:
      '{{game}} was successfully added to Steam. A restart of Steam is required for changes to take effect.',
    params: { game: HOSTILE }
  },
  {
    key: 'notify.finished.add.steam.corrupt',
    default:
      '{{game}} could not be added to all found Steam users. See logs for more info. A restart of Steam is required for changes to take effect.',
    params: { game: HOSTILE }
  },
  {
    key: 'notify.finished.remove.steam.success',
    default:
      '{{game}} was successfully removed from Steam. A restart of Steam is required for changes to take effect.',
    params: { game: HOSTILE }
  },
  {
    key: 'notify.finished.remove.steam.corrupt',
    default:
      '{{game}} could not be removed from all found Steam users. See logs for more info. A restart of Steam is required for changes to take effect.',
    params: { game: HOSTILE }
  },
  // The add-to-Steam error dialog: the title is escaped, the message is rendered unescaped.
  {
    key: 'box.error.add.steam.title',
    default: 'Error Adding Game to Steam',
    params: {}
  },
  {
    key: 'box.error.add.steam.body',
    default: 'Adding {{game}} to Steam failed with:{{newLine}} {{error}}',
    params: { game: 'Fake Game One', newLine: '\n', error: 'plain failure' }
  },
  {
    key: 'box.error.add.steam.body',
    default: 'Adding {{game}} to Steam failed with:{{newLine}} {{error}}',
    params: {
      game: HOSTILE,
      newLine: '\n',
      error: `EACCES: <path> "x" & 'y' /z`
    },
    escapeValue: false
  },
  // The same message escaped, to show the flag changes the render and nothing else does.
  {
    key: 'box.error.add.steam.body',
    default: 'Adding {{game}} to Steam failed with:{{newLine}} {{error}}',
    params: {
      game: HOSTILE,
      newLine: '\n',
      error: `EACCES: <path> "x" & 'y' /z`
    }
  }
]

/**
 * 95.3-13: the bridge update and verify copies Rust renders (research Pitfall 6, the
 * `plainTextInterpolationCensus` entry the TS update module carried moved here when that module
 * was deleted in 95.3-17). The refusals and failures interpolate a game title into a dialog or notification
 * message, which the TS renders with `escapeValue: false`, so those rows carry the flag and a
 * hostile title; the finish copies take no params and are plain rows. Each default is the en
 * catalog string.
 */
const MAINTENANCE_CASES: Case[] = [
  {
    key: 'gamelib:steam.update.refusedRunning',
    default: 'Quit {{title}} before updating it.',
    params: { title: HOSTILE },
    escapeValue: false
  },
  {
    key: 'gamelib:steam.update.branchUnknown',
    default:
      "GameLib can't see the {{branch}} branch of {{title}}, so it can't update it.",
    params: { branch: 'beta', title: HOSTILE },
    escapeValue: false
  },
  {
    key: 'gamelib:steam.update.notEnoughDisk',
    default:
      'Not enough free space to update {{title}}: needs {{needed}} free, {{available}} available.',
    params: { title: HOSTILE, needed: '1.95 GiB', available: '512 MiB' },
    escapeValue: false
  },
  {
    key: 'gamelib:steam.verify.refusedRunning',
    default: 'Quit {{title}} before verifying it.',
    params: { title: HOSTILE },
    escapeValue: false
  },
  {
    key: 'gamelib:steam.verify.busy',
    default:
      '{{title}} is installing or updating; verify it when that finishes.',
    params: { title: HOSTILE },
    escapeValue: false
  },
  {
    key: 'gamelib:steam.verify.failed',
    default: 'Could not verify {{title}}: {{error}}',
    params: { title: HOSTILE, error: 'Steam servers dropped the connection.' },
    escapeValue: false
  },
  {
    key: 'gamelib:steam.verify.followUpsFailed',
    default: 'Verified {{title}}, but the bridge follow-ups failed: {{errors}}',
    params: { title: HOSTILE, errors: 'place-shim: shim-not-built' },
    escapeValue: false
  },
  {
    key: 'gamelib:steam.verify.manifestUnreadable',
    default: 'The install manifest could not be read',
    params: {},
    escapeValue: false
  },
  {
    key: 'gamelib:steam.update.finished',
    default: 'Update finished',
    params: {}
  },
  {
    key: 'gamelib:steam.optInDlc.finished',
    default: 'Optional content updated',
    params: {}
  },
  {
    key: 'gamelib:steam.verify.clean',
    default: 'All files verified',
    params: {}
  },
  {
    key: 'gamelib:steam.verify.repaired',
    default: 'Repaired damaged files',
    params: {}
  }
]

/**
 * Phase 93 plan 03: integer CLDR plurals. `plural.json` holds two row shapes: category rows
 * (`Intl.PluralRules` over `PLURAL_COUNTS`, what `plural_category` must answer) and rendered rows
 * (real i18next with `count`, what `Catalog::t_count` must render).
 */
export const PLURAL_GOLDEN_PATH = join(
  REPO_ROOT,
  'src-tauri',
  'crates',
  'gamelib-i18n',
  'tests',
  'fixtures',
  'plural.json'
)

export type PluralRow =
  | { language: string; count: number; category: string }
  | {
      language: string
      count: number
      category: string
      key: string
      default: string
      params: Record<string, string>
      rendered: string
    }

/** Every locale directory: the shipped languages, and the few directories the app does not offer. */
const PLURAL_LANGUAGES: readonly string[] = readdirSync(LOCALES_DIR, {
  withFileTypes: true
})
  .filter((entry) => entry.isDirectory())
  .map((entry) => entry.name)
  .sort()

const range = (from: number, to: number) =>
  Array.from({ length: to - from + 1 }, (_, i) => from + i)
const PLURAL_COUNTS = [...range(0, 30), ...range(100, 111), 1000, 1001, 1000000]

/** Defaults and options as `src/backend/downloadmanager/utils.ts` passes them for the stall. */
const PLURAL_CASES: {
  key: string
  default: string
  params: Record<string, string>
  counts: number[]
}[] = [
  {
    key: 'gamelib:box.error.install.stalled',
    default:
      'No download progress for {{count}} minutes \u2014 the install was stopped',
    params: {
      defaultValue_one:
        'No download progress for {{count}} minute \u2014 the install was stopped'
    },
    // 0 is i18next's `_zero`-first lookup, whatever the language's category for 0.
    counts: [0, 1, 2, 5, 8, 21]
  },
  // In no catalog: the `defaultValue_<category>` option, then the default.
  {
    key: 'gamelib:plural.noSuchKey.anywhere',
    default: 'default for {{count}}',
    params: {
      defaultValue_one: 'one for {{count}}',
      defaultValue_few: 'few for {{count}}',
      defaultValue_many: 'many for {{count}}'
    },
    counts: [0, 1, 2, 5, 8, 21]
  }
]

export async function generatePlural(): Promise<PluralRow[]> {
  const rows: PluralRow[] = []
  for (const language of PLURAL_LANGUAGES) {
    // The tag i18next itself hands to Intl.PluralRules (`nb-NO`, never `nb_NO`).
    const rules = new Intl.PluralRules(toI18nextCode(language))
    for (const count of PLURAL_COUNTS) {
      rows.push({ language, count, category: rules.select(count) })
    }
    // A locale directory the app does not offer resolves to `en` on both sides; it has no render rows.
    if (!(supportedLanguages as readonly string[]).includes(language)) continue
    const i18n = await instanceFor(language)
    for (const c of PLURAL_CASES) {
      for (const count of c.counts) {
        rows.push({
          language,
          count,
          category: rules.select(count),
          key: c.key,
          default: c.default,
          params: c.params,
          rendered: i18n.t(c.key, {
            count,
            defaultValue: c.default,
            ...c.params
          })
        })
      }
    }
  }
  return rows
}

export function serializePlural(rows: PluralRow[]): string {
  return JSON.stringify(rows, null, 2) + '\n'
}

export function readCommittedPlural(): string {
  return readFileSync(PLURAL_GOLDEN_PATH, 'utf8')
}

/** Language settings beyond the shipped set: not shipped, hyphen variant, empty. */
const EXTRA_LANGUAGES = ['xx', 'nb-NO', 'pt-BR', 'zh-Hans', '']

async function instanceFor(language: string) {
  const i18n = createInstance()
  await i18n.use(Backend).init({
    initImmediate: false,
    backend: {
      allowMultiLoading: false,
      loadPath: (lng: string, namespace: string) =>
        join(LOCALES_DIR, ...localeFileSegments(lng, namespace))
    },
    debug: false,
    returnEmptyString: false,
    returnNull: false,
    fallbackLng: 'en',
    ...i18nextLanguageOptions(language),
    ns: ['translation', 'gamelib'],
    defaultNS: 'translation'
  })
  return i18n
}

export async function generate(): Promise<GoldenRow[]> {
  const rows: GoldenRow[] = []
  const languages = [...supportedLanguages, ...EXTRA_LANGUAGES]
  for (const language of languages) {
    const i18n = await instanceFor(language)
    for (const c of [
      ...POLL_CASES,
      ...EDGE_CASES,
      ...HUMBLE_SHORTCUT_CASES,
      ...MAINTENANCE_CASES
    ]) {
      const unescaped = c.escapeValue === false
      rows.push({
        language,
        key: c.key,
        default: c.default,
        params: c.params,
        ...(unescaped ? { escapeValue: false as const } : {}),
        // An unescaped row is rendered the way its TS call site does: an options object carrying
        // `interpolation: { escapeValue: false }`.
        rendered: unescaped
          ? i18n.t(c.key, {
              defaultValue: c.default,
              ...c.params,
              interpolation: { escapeValue: false }
            })
          : i18n.t(c.key, c.default, c.params)
      })
    }
  }
  return rows.sort(
    (a, b) =>
      a.language.localeCompare(b.language) ||
      a.key.localeCompare(b.key) ||
      JSON.stringify(a.params).localeCompare(JSON.stringify(b.params)) ||
      Number(a.escapeValue === false) - Number(b.escapeValue === false)
  )
}

export function serialize(rows: GoldenRow[]): string {
  return JSON.stringify(rows, null, 2) + '\n'
}

export function readCommitted(): string {
  return readFileSync(GOLDEN_PATH, 'utf8')
}

if (require.main === module) {
  Promise.all([generate(), generatePlural()])
    .then(([rows, pluralRows]) => {
      writeFileSync(GOLDEN_PATH, serialize(rows))
      console.log(`wrote ${rows.length} rows to ${GOLDEN_PATH}`)
      writeFileSync(PLURAL_GOLDEN_PATH, serializePlural(pluralRows))
      console.log(`wrote ${pluralRows.length} rows to ${PLURAL_GOLDEN_PATH}`)
    })
    .catch((error) => {
      console.error(error)
      process.exit(1)
    })
}
