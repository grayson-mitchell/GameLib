/**
 * The permanent identity scan over every committed `gamelib-steambridge` golden (95-02, T-95-05).
 *
 * The bridge oracle harness (retired in 97.3-18) normalised profile paths to
 * `<HOME>` before anything is written. This test is the check that nothing slipped past it, and the
 * check on any golden written some other way. It walks two roots in the crate's `tests/fixtures`:
 * `golden`, plus `install_root`, which holds the recorded install-root vectors (T-95.2-06). It
 * fails on a macOS, Linux or Windows home path naming an account (`/Users/<name>`, `/home/<name>`,
 * `C:\Users\<name>`, whatever the JSON escaping) and on a SteamID64 that is not a synthetic one
 * (`7656119000...`; a real individual account starts `76561197` or `76561198`). A failure names the
 * file and the rule, never the value.
 *
 * It imports no bridge module, so it outlives every TypeScript deletion in Phase 95. An absent root
 * walks zero files in `scanTree` (the planted test pins that); each scan root carries a file floor
 * (`GOLDEN_FILE_FLOOR`, `INSTALL_ROOT_FILE_FLOOR`), so an emptied or moved root fails.
 */
import { mkdirSync, readFileSync, readdirSync, writeFileSync } from 'fs'
import { dirname, join, relative } from 'path'
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import { createFakeHomeProfile } from 'backend/testUtils/fakeHomeProfile'

/** Where the committed `gamelib-steambridge` golden families live (the TypeScript recorder is retired, 97.3-18). */
const GOLDEN_ROOT = join(
  __dirname,
  '..',
  '..',
  '..',
  'src-tauri',
  'crates',
  'gamelib-steambridge',
  'tests',
  'fixtures',
  'golden'
)

/** Account names that name a role, never a person. */
const SYNTHETIC_ACCOUNTS: readonly string[] = [
  'shared',
  'public',
  'default',
  // 97.2-10: the names the 97.1 and 97.2 recorders seed their fake homes and path vectors with: `/home/tester` (the DRM
  // setup and launch rigs), `/Users/example` (the restore rig) and `C:\Users\g` (the overlay path-rule vector, a Windows
  // app folder the rule must refuse). None is an account.
  'tester',
  'example',
  'g'
]

interface Rule {
  name: string
  /** Matches the text; capture group 1 is the value the rule judges. */
  pattern: RegExp
  /** Whether a captured value is acceptable. */
  ok: (value: string) => boolean
}

const isSyntheticAccount = (value: string): boolean =>
  SYNTHETIC_ACCOUNTS.includes(value.toLowerCase())

/** A synthetic SteamID64 sits in the `76561190...` block, which no real account is issued from. */
const isSyntheticSteamId = (value: string): boolean =>
  value.startsWith('76561190')

// A path segment that follows `/Users/` or `/home/`. A `<` starts a placeholder (`<HOME>`).
const ACCOUNT = `([^/\\\\"'\\s<]+)`
// Not preceded by a word, dot or dash, so a URL path such as `github.com/home/x` is not a home dir.
const NOT_URL = `(?<![\\w.\\-])`

const RULES: Rule[] = [
  {
    name: 'macOS home path',
    pattern: new RegExp(`${NOT_URL}/Users/${ACCOUNT}`, 'g'),
    ok: isSyntheticAccount
  },
  {
    name: 'Linux home path',
    pattern: new RegExp(`${NOT_URL}/home/${ACCOUNT}`, 'g'),
    ok: isSyntheticAccount
  },
  {
    name: 'Windows home path',
    // `C:\Users\x` as raw text, or `C:\\Users\\x` as JSON-escaped text, or with forward slashes.
    pattern: new RegExp(
      `[A-Za-z]:(?:\\\\\\\\|\\\\|/)Users(?:\\\\\\\\|\\\\|/)${ACCOUNT}`,
      'gi'
    ),
    ok: isSyntheticAccount
  },
  {
    name: 'SteamID64',
    // 17 digits in the individual-account block, as a whole token (not inside a longer digit run).
    pattern: /(?<!\d)(7656119\d{10})(?!\d)/g,
    ok: isSyntheticSteamId
  }
]

/** The names of the rules `text` breaks. Never returns a value. */
function findViolations(text: string): string[] {
  const broken: string[] = []
  for (const rule of RULES) {
    for (const match of text.matchAll(rule.pattern)) {
      if (!rule.ok(match[1] ?? '')) {
        broken.push(rule.name)
        break
      }
    }
  }
  return broken
}

function walk(dir: string): string[] {
  const out: string[] = []
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const full = join(dir, entry.name)
    if (entry.isDirectory()) out.push(...walk(full))
    else out.push(full)
  }
  return out
}

/** Every `rel/path: rule` under `root` over its `*.json` files; a root that does not exist yields no files. */
function scanTree(root: string): { files: number; offenders: string[] } {
  let all: string[]
  try {
    all = walk(root)
  } catch {
    return { files: 0, offenders: [] }
  }
  const files = all.filter((file) => file.endsWith('.json'))
  const offenders: string[] = []
  for (const file of files) {
    const rel = relative(root, file).split('\\').join('/')
    for (const rule of findViolations(readFileSync(file, 'utf8'))) {
      offenders.push(`${rel}: ${rule}`)
    }
  }
  return { files: files.length, offenders }
}

/**
 * The scan must read at least this many committed golden files, so an emptied or moved root cannot pass
 * it vacuously. Every plan that commits a family raises it by that family's file count (cases plus its
 * MANIFEST.json): 95-05 commits `walk` (36 cases), `originals` (36) and `coverage` (25); 95-06 commits
 * `place` (83), `verdict` (27) and `launch_exe` (59); 95.1-01 commits `redist_pure` (12 files) and
 * `redist_run` (74); 95.1-05 commits `bottle_remove` (27); 95.2-01 commits `install_flow` (25). Those four,
 * plus one added case each in `originals`, `verdict` and `launch_exe`, were committed without a raise,
 * and quick 261209-u8v brought the floor back to the measured 413 on 2026-12-09. Phases 96-11 to 96-14 then
 * committed `bottle_lifecycle` (60 cases plus its MANIFEST.json) and the other 96 families with no raise, and 96-14
 * brought the floor to the measured 659 on 2026-12-10. 96-20 commits `launch_flow` (30 cases plus its MANIFEST.json) and brings
 * the floor to the measured 690. 96-22 adds 26 cases to `launch_flow` (56 cases plus its MANIFEST.json) and brings it to the
 * measured 716. 96-23 commits `session_monitor` (31 cases plus its MANIFEST.json) and brings the floor to the measured 748.
 * 96-25 adds the launch deadline and Stop cases to `session_monitor` (14 cases) and brings it to the measured 762.
 */
const GOLDEN_FILE_FLOOR = 766

/**
 * The dir holding the `install_root` vectors, which `steamBridgeInstallRoot.oracle.test.ts` records on a
 * fake HOME (written only with `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1`) and `golden_install_root.rs` replays.
 * It sits outside `golden/` because both loaders read it from there, so it is scanned as its own root.
 */
const INSTALL_ROOT_FIXTURE_ROOT = join(dirname(GOLDEN_ROOT), 'install_root')

/** The dir holds exactly one recorded file, `vectors.json`, so an emptied, moved or mis-rooted dir fails. */
const INSTALL_ROOT_FILE_FLOOR = 1

describe('Phase 95 steambridge golden redaction scan', () => {
  it('no committed steambridge golden names the operator or carries a real SteamID64', () => {
    const { files, offenders } = scanTree(GOLDEN_ROOT)
    assertAtOrAboveFloor(
      'steambridge golden files scanned',
      files,
      GOLDEN_FILE_FLOOR
    )
    expect(offenders).toEqual([])
  })

  it('no committed install_root vector names the operator or carries a real SteamID64', () => {
    const { files, offenders } = scanTree(INSTALL_ROOT_FIXTURE_ROOT)
    assertAtOrAboveFloor(
      'steambridge install_root fixture files scanned',
      files,
      INSTALL_ROOT_FILE_FLOOR
    )
    expect(offenders).toEqual([])
  })

  describe('planted negatives: each rule fails on a planted value and passes on its safe form', () => {
    it('a planted /Users/<name> path fails, a placeholder does not', () => {
      expect(findViolations('"/Users/alice/Library/x"')).toEqual([
        'macOS home path'
      ])
      expect(findViolations('"<HOME>/Library/x"')).toEqual([])
      expect(findViolations('"/Users/Shared/x"')).toEqual([])
    })

    it('a planted /home/<name> path fails, a URL path does not', () => {
      expect(findViolations('"/home/bob/.local/share"')).toEqual([
        'Linux home path'
      ])
      expect(findViolations('"https://example.invalid/home/page"')).toEqual([])
    })

    it('a planted C:\\Users\\<name> path fails raw and JSON-escaped, a placeholder does not', () => {
      expect(findViolations('C:\\Users\\carol\\AppData')).toEqual([
        'Windows home path'
      ])
      expect(findViolations('"C:\\\\Users\\\\carol\\\\AppData"')).toEqual([
        'Windows home path'
      ])
      expect(findViolations('"<HOME>\\\\AppData"')).toEqual([])
    })

    it('a planted real-looking SteamID64 fails, a synthetic one and a longer digit run do not', () => {
      expect(findViolations('{"steamId": "76561198012345678"}')).toEqual([
        'SteamID64'
      ])
      expect(findViolations('{"steamId": "76561197960265729"}')).toEqual([
        'SteamID64'
      ])
      expect(findViolations('{"steamId": "76561190000000001"}')).toEqual([])
      expect(findViolations('{"size": 765611980123456789}')).toEqual([])
    })

    it('a planted golden in a walked tree is found and named without its value', () => {
      const profile = createFakeHomeProfile({ prefix: 'gamelib-redaction-' })
      try {
        const root = join(profile.root, 'golden')
        const bad = join(root, 'place', 'c.json')
        mkdirSync(dirname(bad), { recursive: true })
        writeFileSync(bad, '{"path": "/Users/alice/x"}')
        writeFileSync(join(root, 'place', 'd.json'), '{"path": "<HOME>/x"}')
        writeFileSync(join(root, 'place', 'notes.txt'), '/Users/alice/x')
        const { files, offenders } = scanTree(root)
        expect(files).toBe(2)
        expect(offenders).toEqual(['place/c.json: macOS home path'])
        expect(offenders.join()).not.toContain('alice')
      } finally {
        profile.dispose()
      }
    })

    it('a missing golden root scans nothing instead of throwing', () => {
      expect(scanTree(join(GOLDEN_ROOT, 'no-such-dir'))).toEqual({
        files: 0,
        offenders: []
      })
    })
  })
})
