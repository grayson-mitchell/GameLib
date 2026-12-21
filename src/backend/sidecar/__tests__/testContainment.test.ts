/**
 * Gates on the Backend jest project's structural containment.
 *
 * **Block D** (plan 34.2-23, T-34.2-84) reads `jest.config.js` and `jest.setupContainment.ts` and asserts the
 * mechanism that redirects `os.homedir()` and the HOME/USERPROFILE/APPDATA/LOCALAPPDATA/XDG_* variables for every
 * backend test file is still wired up (`structuralContainment.test.ts` proves its effect).
 *
 * **Block E** (plan 34.2-29) keeps the other jest projects, which run without that setup, from importing a module
 * that could write under the real home.
 *
 * Blocks A to C tested the sidecar suites' per-suite mock kits and classified the files of this directory; they were
 * deleted with those suites and the backend in 98.5-09.
 *
 * Every gate in this file carries a self-test proving that gate can fail.
 */

import { existsSync, readdirSync, readFileSync } from 'fs'
import { join, relative } from 'path'
import {
  stripSourceComments as stripComments,
  stripTrailingLineCommentTs
} from 'backend/testUtils/stripSourceComments'

// ── Block D: structural containment gate (plan 34.2-23, T-34.2-84) ─────────

const JEST_CONFIG_PATH = join(__dirname, '..', '..', 'jest.config.js')
const JEST_SETUP_CONTAINMENT_PATH = join(
  __dirname,
  '..',
  '..',
  'jest.setupContainment.ts'
)

/**
 * True if `source` (comment-stripped) wires a `setupFiles` entry naming
 * `jest.setupContainment` -- the single registration point plan 34.2-19
 * added to `src/backend/jest.config.js`. Shared by the real-file assertion
 * below and its own self-test, so the self-test proves the SAME logic that
 * gates the real file can fail.
 */
function hasSetupContainmentEntry(source: string): boolean {
  const stripped = stripComments(source)
  return /setupFiles\s*:\s*\[[^\]]*jest\.setupContainment/.test(stripped)
}

const REQUIRED_CONTAINMENT_ENV_VARS = [
  'HOME',
  'USERPROFILE',
  'APPDATA',
  'LOCALAPPDATA',
  'XDG_CONFIG_HOME',
  'XDG_STATE_HOME',
  'XDG_DATA_HOME',
  'XDG_CACHE_HOME'
]

/**
 * WR-01: true iff `source` assigns `process.env.<key> =` as an actual code
 * statement. Matches on comment-stripped source: this gate hunts a *code
 * statement* (an assignment that a docblock line can merely mention without
 * making true). On RAW source a docblock line mentioning `process.env.HOME =`
 * satisfied it identically to the real assignment, so deleting the real
 * assignment left the gate green. Do not move this back onto raw source.
 * Self-test below.
 */
function assignsContainmentEnvVar(source: string, key: string): boolean {
  return new RegExp(`process\\.env\\.${key}\\s*=`).test(stripComments(source))
}

/**
 * WR-02: true iff `source` (comment-stripped) registers the load-bearing
 * containment mechanism `jest.setupContainment.ts`'s own docstring calls
 * "THE load-bearing fix" -- the `jest.mock` module-registry substitution for
 * BOTH the bare `'os'` specifier and the `'node:os'` specifier, with a
 * `homedir` override (an arrow function) AND a `userInfo` override. Before
 * this plan, Block D gated only the eight `process.env` assignments the
 * containment module itself labels "defense-in-depth" -- deleting the
 * `jest.mock('node:os', ...)` registration (the exact CR-02 regression) left
 * Block D fully green. Self-tests below.
 */
function hasContainmentOsMock(source: string): boolean {
  const stripped = stripComments(source)
  const hasBareOsMock = /jest\.mock\(\s*['"]os['"]/.test(stripped)
  const hasNodeOsMock = /jest\.mock\(\s*['"]node:os['"]/.test(stripped)
  const hasHomedirOverride = /homedir\s*:\s*\([^)]*\)\s*=>/.test(stripped)
  const hasUserInfoOverride = /userInfo\s*:\s*\(/.test(stripped)
  return (
    hasBareOsMock && hasNodeOsMock && hasHomedirOverride && hasUserInfoOverride
  )
}

describe('Block D: structural containment gate -- gates BOTH the load-bearing os/node:os module-registry substitution (WR-02) AND the defence-in-depth process.env assignments (WR-01), on comment-stripped source (plan 34.2-23 T-34.2-84, hardened by plan 34.2-29)', () => {
  it('src/backend/jest.config.js still wires a setupFiles entry naming jest.setupContainment', () => {
    const source = readFileSync(JEST_CONFIG_PATH, 'utf-8')
    expect(hasSetupContainmentEntry(source)).toBe(true)
  })

  // Structural-gate self-test: proves hasSetupContainmentEntry (the SAME
  // function the gate above calls) can actually fail against a config that
  // lacks the entry, not just pass against the real file.
  it('structural gate self-test: a synthetic jest.config.js lacking the setupFiles entry is detected as missing', () => {
    const synthetic = [
      'module.exports = {',
      "  displayName: 'Backend',",
      "  roots: ['<rootDir>/src/backend']",
      '}'
    ].join('\n')
    expect(hasSetupContainmentEntry(synthetic)).toBe(false)
  })

  it.each(REQUIRED_CONTAINMENT_ENV_VARS)(
    'src/backend/jest.setupContainment.ts still assigns process.env.%s, matched on comment-stripped source (WR-01)',
    (key) => {
      const source = readFileSync(JEST_SETUP_CONTAINMENT_PATH, 'utf-8')
      expect(assignsContainmentEnvVar(source, key)).toBe(true)
    }
  )

  // WR-01 self-test: proves assignsContainmentEnvVar (the SAME function the
  // gate above calls) rejects a docblock-only occurrence of the assignment
  // it is supposed to require as a real code statement.
  it('WR-01 self-test: a synthetic source whose only process.env.HOME = occurrence sits on a docblock line is rejected', () => {
    const synthetic = [
      '/**',
      ' * process.env.HOME = containmentRoot',
      ' */',
      'const unrelated = 1'
    ].join('\n')
    expect(assignsContainmentEnvVar(synthetic, 'HOME')).toBe(false)
  })

  it('src/backend/jest.setupContainment.ts still registers the load-bearing os/node:os homedir+userInfo mock (WR-02)', () => {
    const source = readFileSync(JEST_SETUP_CONTAINMENT_PATH, 'utf-8')
    expect(hasContainmentOsMock(source)).toBe(true)
  })

  it("WR-02 self-test: a synthetic factory registered only for the bare 'os' specifier is rejected (documents the pre-34.2-25 CR-02 state)", () => {
    const synthetic = [
      'function mockOsFactory() {',
      "  return { homedir: () => '/tmp/fake', userInfo: () => ({ homedir: '/tmp/fake' }) }",
      '}',
      "jest.mock('os', mockOsFactory)"
    ].join('\n')
    expect(hasContainmentOsMock(synthetic)).toBe(false)
  })

  it('WR-02 self-test: a synthetic factory registered for both specifiers but with no homedir override is rejected', () => {
    const synthetic = [
      'function mockOsFactory() {',
      "  return { userInfo: () => ({ homedir: '/tmp/fake' }) }",
      '}',
      "jest.mock('os', mockOsFactory)",
      "jest.mock('node:os', mockOsFactory)"
    ].join('\n')
    expect(hasContainmentOsMock(synthetic)).toBe(false)
  })

  it('WR-02 self-test: a synthetic factory overriding homedir but not userInfo is rejected', () => {
    const synthetic = [
      'function mockOsFactory() {',
      "  return { homedir: () => '/tmp/fake' }",
      '}',
      "jest.mock('os', mockOsFactory)",
      "jest.mock('node:os', mockOsFactory)"
    ].join('\n')
    expect(hasContainmentOsMock(synthetic)).toBe(false)
  })

  it('WR-02 self-test: a synthetic factory registered for both specifiers with homedir and userInfo overrides is accepted', () => {
    const synthetic = [
      'function mockOsFactory() {',
      "  return { homedir: () => '/tmp/fake', userInfo: () => ({ homedir: '/tmp/fake' }) }",
      '}',
      "jest.mock('os', mockOsFactory)",
      "jest.mock('node:os', mockOsFactory)"
    ].join('\n')
    expect(hasContainmentOsMock(synthetic)).toBe(true)
  })
})

// STRUCTURAL GATE RED PROOF (recorded verbatim in 34.2-23-SUMMARY.md): the
// `setupFiles` entry in `src/backend/jest.config.js` was temporarily
// commented out; running this suite made the "still wires a setupFiles
// entry" test above fail; the entry was restored and
// `git diff --exit-code src/backend/jest.config.js` returned 0.

// ── Block E: cross-project containment scope gate (plan 34.2-29,
// CR-02 secondary) ───────────────────────────────────────────────────────
//
// `src/backend/jest.config.js`'s `setupFiles` comment justifies registering
// `jest.setupContainment.ts` on the Backend project ONLY by asserting the
// destruction path is "reachable only from `src/backend`, so the
// frontend/common/preload/meta jest projects are deliberately untouched" --
// true today, hand-maintained, and previously UNENFORCED: nothing failed if
// a `meta` or `preload` suite started importing `backend/logger` tomorrow.
// This block enforces that assumption AT DEPTH 1: if a
// frontend/common/preload/meta test file ever imports one of the
// containment-relevant module specifiers below DIRECTLY, it would run WITHOUT
// the containment `setupFiles` entry (that entry is registered on the Backend
// jest project only), reopening the destruction path in a project nobody is
// watching for it.
//
// IN-08 (gap cycle 4, corrected 2026-08-23): this used to say the block
// "converts that assumption into an enforced invariant", full stop, which
// overstates what it does. `importsContainmentModule` reads the import
// specifiers of the test file ITSELF and nothing further. A frontend test that
// imports a frontend module which in turn imports `backend/logger` is
// invisible to this gate.
//
// Deliberately NOT made transitive, and the reasoning is worth recording so
// the decision is not re-litigated as an oversight. Going transitive here
// means resolving the full import graph of every `*.test.ts(x)` file across
// four whole project trees, on every run of this suite, with a hand-rolled
// resolver that would have to understand this repo's path aliases, its `.tsx`
// and `index.ts` resolution, and its `node_modules` boundary -- a resolver
// whose own bugs fail SILENTLY in the passing direction, which is the defect
// class this entire gap cycle exists to close. The narrow gate catches the
// direct import, which is how every real instance of this has actually
// appeared, and the structural `setupFiles` containment remains the mechanism
// that makes a missed one non-destructive rather than merely undetected.
// (`structuralContainment.test.ts`'s WR-05 block does walk an import graph
// transitively, but over ONE file's imports, not four project trees -- and it
// throws rather than skips on anything it cannot resolve, which is affordable
// at that scale and would be a permanent maintenance tax at this one.) `meta/__tests__/buildSidecarSea.test.ts` reads backend
// source as TEXT only (an esbuild `--alias:electron=./src/backend/...`
// CLI-arg string) -- this gate matches only quoted import/require
// specifiers, never an arbitrary string mention, so that file continues to
// be allowed.

/** Module specifiers whose real implementation reaches the destruction path
 * `jest.setupContainment.ts` exists to contain (`os.homedir()` /
 * `resolveAppDataDir()`). */
const CONTAINMENT_MODULE_SPECIFIERS = [
  // 98.5-11 (2026-12-22): `backend/constants/paths` and `backend/sidecar/pathShim` are deleted with the sidecar
  // backend; the logger is the one module left that reaches the home directory.
  'backend/logger'
]

/**
 * True if comment-stripped `source` contains an `import ... from` or
 * `require(...)` specifier naming `moduleSpecifier`, either as the bare
 * form (`'backend/logger'`, resolved via this project's `baseUrl`) or a
 * relative form ending in the same path (`'../../../backend/logger'`, any
 * number of `../` segments). Matches only within a quoted import/require
 * specifier -- never an arbitrary string mention elsewhere in the file.
 */
function importsContainmentModule(
  source: string,
  moduleSpecifier: string
): boolean {
  // IN-08 (gap cycle 4, fixed 2026-08-23): `stripComments` alone left TRAILING
  // comments in place, so `const x = 1 // import a from 'backend/logger'` was
  // reported as a violation. Measured before the fix, and it is a FALSE
  // POSITIVE -- the direction that makes someone weaken a gate to get a green
  // run.
  //
  // The review prescribed "fix the shared stripper per CR-01". That remedy is
  // wrong: CR-01's fix HAS landed (this gate already calls the shared util),
  // and that util deliberately does NOT strip trailing comments, because a
  // naive `/\/\/.*$/gm` pass is the WR-08 regression class that cut six
  // `main.rs` lines containing `"https://"` literals in half. Its docstring
  // says so, and directs callers needing trailing-comment stripping to layer
  // one on top -- which is what happens here.
  //
  // `stripTrailingLineCommentTs`, not `stripTrailingLineComment`: the latter
  // tracks double quotes only, because Rust lifetimes (`&'a str`) put unpaired
  // single quotes in ordinary code. Applied to TypeScript it would truncate
  // `const a = 'https://x'` at the `//`.
  const stripped = stripComments(source)
    .split('\n')
    .map(stripTrailingLineCommentTs)
    .join('\n')
  const escaped = moduleSpecifier.replace(/\//g, '\\/')
  const pattern = new RegExp(
    `(?:from\\s+|require\\(\\s*)['"](?:\\.\\./)*${escaped}['"]`
  )
  return pattern.test(stripped)
}

/** Recursively collects every `*.test.ts`/`*.test.tsx` file under `rootDir`,
 * skipping `node_modules`. Returns `[]` for a directory that does not
 * exist, so a project that has not yet grown any tests does not crash the
 * gate. */
function collectTestFilesRecursive(rootDir: string): string[] {
  if (!existsSync(rootDir)) return []
  const results: string[] = []
  for (const entry of readdirSync(rootDir, { withFileTypes: true })) {
    if (entry.name === 'node_modules') continue
    const fullPath = join(rootDir, entry.name)
    if (entry.isDirectory()) {
      results.push(...collectTestFilesRecursive(fullPath))
    } else if (entry.isFile() && /\.test\.tsx?$/.test(entry.name)) {
      results.push(fullPath)
    }
  }
  return results
}

const REPO_ROOT = join(__dirname, '..', '..', '..', '..')
const EXTERNAL_PROJECT_DIRS = [
  join(REPO_ROOT, 'src', 'frontend'),
  join(REPO_ROOT, 'src', 'common'),
  join(REPO_ROOT, 'src', 'preload'),
  join(REPO_ROOT, 'meta')
]

interface ContainmentImportViolation {
  file: string
  specifier: string
}

/** Every (file, specifier) pair where a frontend/common/preload/meta
 * `*.test.ts(x)` file imports a containment-relevant backend module. */
function findCrossProjectContainmentViolations(): ContainmentImportViolation[] {
  const violations: ContainmentImportViolation[] = []
  for (const projectDir of EXTERNAL_PROJECT_DIRS) {
    for (const filePath of collectTestFilesRecursive(projectDir)) {
      const source = readFileSync(filePath, 'utf-8')
      for (const specifier of CONTAINMENT_MODULE_SPECIFIERS) {
        if (importsContainmentModule(source, specifier)) {
          violations.push({ file: relative(REPO_ROOT, filePath), specifier })
        }
      }
    }
  }
  return violations
}

describe('Block E: cross-project containment scope gate (plan 34.2-29, CR-02 secondary)', () => {
  it('no frontend/common/preload/meta *.test.ts(x) file imports a containment-relevant backend module', () => {
    expect(findCrossProjectContainmentViolations()).toEqual([])
  })

  it('self-test: a synthetic source importing backend/logger is detected', () => {
    const synthetic = "import { logInfo } from 'backend/logger'\n"
    expect(importsContainmentModule(synthetic, 'backend/logger')).toBe(true)
  })

  it('self-test: a synthetic source importing an unrelated backend module is accepted (not flagged by any containment specifier)', () => {
    const synthetic = "import type { ValidStoreName } from 'common/types'\n"
    for (const specifier of CONTAINMENT_MODULE_SPECIFIERS) {
      expect(importsContainmentModule(synthetic, specifier)).toBe(false)
    }
  })

  it('self-test (IN-08): a TRAILING comment naming a containment module is NOT a violation', () => {
    // Measured as a false positive before the fix. The failure direction
    // matters: a gate that reports work nobody did is the kind someone
    // eventually weakens to get a green run.
    const synthetic = "const x = 1 // import a from 'backend/logger'\n"
    expect(importsContainmentModule(synthetic, 'backend/logger')).toBe(false)
  })

  it('self-test (IN-08): a real import on the SAME line as a //-bearing string literal is still detected', () => {
    // The other direction, and the reason `stripTrailingLineCommentTs` exists
    // rather than a naive `/\/\/.*$/`. A naive pass cuts at the `//` inside
    // the single-quoted URL and loses the import that follows it.
    const synthetic =
      "const u = 'https://example.com'; import { logInfo } from 'backend/logger'\n"
    expect(importsContainmentModule(synthetic, 'backend/logger')).toBe(true)
  })

  it('self-test (IN-08): a //-bearing literal does not by itself trip the gate', () => {
    // Non-vacuity for the test above: it must pass because of the import, not
    // because the URL happens to contain the specifier-ish text.
    const synthetic = "const u = 'https://example.com/backend/logger'\n"
    expect(importsContainmentModule(synthetic, 'backend/logger')).toBe(false)
  })

  it('self-test: a relative-form import (../../../backend/logger) is detected the same as the bare form', () => {
    const synthetic = "import { logInfo } from '../../../backend/logger'\n"
    expect(importsContainmentModule(synthetic, 'backend/logger')).toBe(true)
  })
})

// BLOCK E DELIBERATE-BREAK PROOF (recorded verbatim in 34.2-29-SUMMARY.md):
// a real import of a containment module (then the TS log-path module) was
// temporarily added to `src/common/types/__tests__/storePolicy.test.ts`;
// running this suite made the real-file gate above fail, naming that exact
// file and specifier; the line was reverted and
// `git status --porcelain` confirmed clean.
