/**
 * Tests for `meta/logSecretGate.ts`.
 *
 * The central negative proof this suite owes is the one the debug ledger
 * (`.planning/debug/resolved/log-upload-has-no-redaction.md`) demanded: the
 * gate must flag the ACTUAL historical defect — `storeManagers/gog/user.ts`
 * interpolating the raw stdout of `gogdl auth --code` into a `logError` — and
 * must NOT flag the shape that replaced it. A gate that cannot fail against the
 * one defect it was built for is worthless, so that pair is asserted first.
 *
 * The second thing it owes is proof that the repo-wide ratchet can fail. A
 * green scan over `src/backend` means nothing on its own: it would look
 * identical if `scanScope` silently matched no files, or if the vocabulary had
 * been quietly emptied. The `non-vacuity` block sabotages a scratch copy and
 * asserts the same measurement the ratchet relies on moves.
 */

import {
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync
} from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

import {
  DEFAULT_SCOPE_ROOT,
  EXCLUDED_IDENTIFIERS,
  FILE_EXEMPT_MARKER,
  PROCESS_OUTPUT_IDENTIFIERS,
  SECRET_IDENTIFIERS,
  ScopeLoadError,
  formatReport,
  scanScope,
  scanSource
} from '../logSecretGate'
import { at } from './fixtures/indexed'

const REPO_ROOT = join(__dirname, '..', '..')

// The exact call site that leaked, reconstructed from the ledger's Evidence
// section (gog/user.ts:97 as it stood before 2026-08-22).
const HISTORICAL_DEFECT = `
  const { stdout } = await libraryManagerMap['gog'].runRunnerCommand(
    ['auth', '--code', code],
    { abortId: 'gogdl-auth', logSanitizer: authLogSanitizer }
  )
  try {
    data = JSON.parse(stdout.trim())
  } catch (err) {
    logError(
      \`GOG login failed to parse std output from gogdl. stdout: \${stdout.trim()}, error \${err}\`,
      LogPrefix.Gog
    )
  }
`

// The shape that replaced it, as shipped.
const SHIPPED_FIX = `
  const { stdout } = await libraryManagerMap['gog'].runRunnerCommand(
    ['auth', '--code', code],
    { abortId: 'gogdl-auth', logSanitizer: authLogSanitizer }
  )
  try {
    data = JSON.parse(stdout.trim())
  } catch (err) {
    logError(
      \`GOG login failed to parse std output from gogdl. stdoutLength: \${stdout.trim().length}, error \${err}\`,
      LogPrefix.Gog
    )
  }
`

describe('logSecretGate', () => {
  describe('the historical defect', () => {
    it('flags gog/user.ts:97 as it stood before the fix — the proof the gate can fail', () => {
      const result = scanSource('user.ts', HISTORICAL_DEFECT)

      expect(result.violations).toHaveLength(1)
      expect(result.violations[0]).toMatchObject({
        kind: 'process-output',
        identifier: 'stdout'
      })
    })

    it('does NOT flag the shape that replaced it — stdout.trim().length is a reduction', () => {
      const result = scanSource('user.ts', SHIPPED_FIX)

      expect(result.violations).toHaveLength(0)
    })
  })

  describe('violations', () => {
    it.each([...PROCESS_OUTPUT_IDENTIFIERS])(
      'flags raw `%s` interpolated into a template',
      (identifier) => {
        const result = scanSource(
          'fixture.ts',
          `logError(\`failed: \${${identifier}}\`, LogPrefix.Backend)`
        )

        expect(result.violations).toHaveLength(1)
        expect(result.violations[0]).toMatchObject({
          kind: 'process-output',
          identifier
        })
      }
    )

    it.each([...SECRET_IDENTIFIERS])(
      'flags a bare secret-named identifier `%s`',
      (identifier) => {
        const result = scanSource(
          'fixture.ts',
          `logInfo(\`value=\${${identifier}}\`, LogPrefix.Backend)`
        )

        expect(result.violations).toHaveLength(1)
        expect(result.violations[0]).toMatchObject({
          kind: 'secret-identifier',
          identifier
        })
      }
    )

    it('flags a property access — the real gog/games.ts:696 shape', () => {
      const result = scanSource(
        'fixture.ts',
        `logInfo(result.stdout, { prefix: LogPrefix.Gog })`
      )

      expect(result.violations).toHaveLength(1)
      expect(at(result.violations, 0, 'violations').identifier).toBe('stdout')
    })

    it('flags an array-argument call — the real bottle.ts:805 shape', () => {
      const result = scanSource(
        'fixture.ts',
        `logError(['cxbottle failed', name, stderr], LogPrefix.Steam)`
      )

      expect(result.violations).toHaveLength(1)
      expect(at(result.violations, 0, 'violations').identifier).toBe('stderr')
    })

    it('flags a writer-method call, not just the module-level helper', () => {
      const result = scanSource(
        'fixture.ts',
        `heroicLogWriter.logInfo([\`stdout: \${stdout}\`])`
      )

      expect(result.violations).toHaveLength(1)
    })

    it.each(['logErrorSettled', 'logInfoSettled'])(
      'flags the promise-returning sibling `%s`',
      (fn) => {
        const result = scanSource(
          'fixture.ts',
          `${fn}(\`token=\${refreshToken}\`, LogPrefix.Backend)`
        )

        expect(result.violations).toHaveLength(1)
      }
    )
  })

  describe('never flagged — the presence/length convention', () => {
    it.each([
      ['len', 'logInfo(`len=${token.length}`, LogPrefix.Backend)'],
      ['optional length', 'logInfo(`len=${token?.length}`, LogPrefix.Backend)'],
      ['Boolean', 'logInfo(`present=${Boolean(token)}`, LogPrefix.Backend)'],
      ['double negation', 'logInfo(`present=${!!stdout}`, LogPrefix.Backend)'],
      ['single negation', 'logError(`missing=${!stdout}`, LogPrefix.Backend)'],
      [
        'byteLength',
        'logInfo(`bytes=${stdout.byteLength}`, LogPrefix.Backend)'
      ],
      [
        'explicit redactor',
        'logInfo(redactNileLoginData(stdout), LogPrefix.Nile)'
      ],
      [
        'describeSchemaFailure',
        'logWarning(describeSchemaFailure(cookie), LogPrefix.Backend)'
      ]
    ])('never flags the %s form', (_label, source) => {
      const result = scanSource('fixture.ts', source)

      expect(result.violations).toHaveLength(0)
    })

    it('never flags a call that is not a log call', () => {
      const result = scanSource(
        'fixture.ts',
        `logWriter.writeString(\`\\nMods deploy log:\\n\${result.stdout}\`)`
      )

      expect(result.violations).toHaveLength(0)
    })

    it('never flags an identifier in key position', () => {
      const result = scanSource(
        'fixture.ts',
        `logInfo({ stdout: stdout.length }, LogPrefix.Backend)`
      )

      expect(result.violations).toHaveLength(0)
    })

    it.each(['stdoutLength', 'stderrLines', 'tokenCount', 'cookieJarSize'])(
      'never flags the similarly-named binding `%s` (the vocabulary is anchored)',
      (identifier) => {
        const result = scanSource(
          'fixture.ts',
          `logInfo(\`v=\${${identifier}}\`, LogPrefix.Backend)`
        )

        expect(result.violations).toHaveLength(0)
      }
    )
  })

  describe('the excluded vocabulary — measured false positives stay out', () => {
    it.each([...EXCLUDED_IDENTIFIERS])(
      'never flags `%s`, which the measurement showed is almost always benign',
      (identifier) => {
        const result = scanSource(
          'fixture.ts',
          `logInfo(\`v=\${${identifier}}\`, LogPrefix.Backend)`
        )

        expect(result.violations).toHaveLength(0)
      }
    )

    it('never flags the real game_config.ts:326 settings-key shape', () => {
      const result = scanSource(
        'fixture.ts',
        'logInfo(`${this.appName}: Setting ${key} to ${JSON.stringify(value)}`)'
      )

      expect(result.violations).toHaveLength(0)
    })

    it('never flags the real helperProcess.ts:124 exit-code shape', () => {
      const result = scanSource(
        'fixture.ts',
        'logWarning(`bridge helper exited (code=${code} signal=${signal})`, LogPrefix.Steam)'
      )

      expect(result.violations).toHaveLength(0)
    })
  })

  describe('exemptions', () => {
    it('exempts a call site whose preceding comment carries the marker and a reason', () => {
      const result = scanSource(
        'fixture.ts',
        [
          `// ${FILE_EXEMPT_MARKER} stderr of tar -xf, not an auth command`,
          'logError(`Extracting Error: ${stderr}`, LogPrefix.Backend)'
        ].join('\n')
      )

      expect(result.violations).toHaveLength(0)
      expect(result.exemptions).toHaveLength(1)
      expect(at(result.exemptions, 0, 'exemptions').reason).toBe(
        'stderr of tar -xf, not an auth command'
      )
    })

    it('does NOT exempt a bare marker with no reason — an unexplained exemption is not one', () => {
      const result = scanSource(
        'fixture.ts',
        [
          `// ${FILE_EXEMPT_MARKER}`,
          'logError(`Extracting Error: ${stderr}`, LogPrefix.Backend)'
        ].join('\n')
      )

      expect(result.violations).toHaveLength(1)
      expect(result.exemptions).toHaveLength(0)
    })

    it('does not leak to the NEXT call — the marker is call-site scoped', () => {
      const result = scanSource(
        'fixture.ts',
        [
          'function f() {',
          `  // ${FILE_EXEMPT_MARKER} stderr of rsync, not an auth command`,
          '  logError(`Error: ${stderr}`, LogPrefix.Backend)',
          '  logError(`Error again: ${stderr}`, LogPrefix.Backend)',
          '}'
        ].join('\n')
      )

      expect(result.exemptions).toHaveLength(1)
      expect(result.violations).toHaveLength(1)
      expect(at(result.violations, 0, 'violations').line).toBe(4)
    })

    it('has NO whole-file escape hatch — a marker at the top of the file exempts nothing below it', () => {
      const result = scanSource(
        'fixture.ts',
        [
          `// ${FILE_EXEMPT_MARKER} this file is fine, trust me`,
          '',
          'function f() {',
          '  logError(`Error: ${stderr}`, LogPrefix.Backend)',
          '}'
        ].join('\n')
      )

      expect(result.violations).toHaveLength(1)
      expect(result.exemptions).toHaveLength(0)
    })

    it('accepts a block comment carrying the marker', () => {
      const result = scanSource(
        'fixture.ts',
        [
          `/* ${FILE_EXEMPT_MARKER} stderr of mv -f, not an auth command */`,
          'logError(`Error: ${stderr}`, LogPrefix.Backend)'
        ].join('\n')
      )

      expect(result.violations).toHaveLength(0)
      expect(result.exemptions).toHaveLength(1)
    })
  })

  describe('formatReport', () => {
    it('names both ways out when there are violations', () => {
      const report = scanScope({
        root: mkScratchScope('logError(`Error: ${stderr}`, LogPrefix.Backend)'),
        repoRoot: REPO_ROOT
      })
      const text = formatReport(report)

      expect(text).toContain('reaches a log call unreduced')
      expect(text).toContain('keyPresent=')
      expect(text).toContain(FILE_EXEMPT_MARKER)
      expect(text).toContain('no whole-file exemption')
    })

    it('omits the remediation hint when clean', () => {
      const report = scanScope({
        root: mkScratchScope(
          'logInfo(`len=${token.length}`, LogPrefix.Backend)'
        ),
        repoRoot: REPO_ROOT
      })

      expect(formatReport(report)).not.toContain('Fix:')
    })
  })

  describe('scanScope', () => {
    it('refuses an empty scope — a glob matching nothing must not report green', () => {
      const dir = mkdtempSync(join(tmpdir(), 'log-secret-gate-empty-'))
      try {
        expect(() => scanScope({ root: dir, repoRoot: REPO_ROOT })).toThrow(
          ScopeLoadError
        )
      } finally {
        rmSync(dir, { recursive: true, force: true })
      }
    })

    it('skips __tests__ and __mocks__ — fixtures deliberately carry fake secrets', () => {
      const dir = mkdtempSync(join(tmpdir(), 'log-secret-gate-skip-'))
      try {
        const tests = join(dir, '__tests__')
        mkdirSync(tests)
        writeFileSync(
          join(tests, 'thing.ts'),
          'logError(`Error: ${stderr}`, LogPrefix.Backend)'
        )
        writeFileSync(join(dir, 'real.ts'), 'export const x = 1')

        const report = scanScope({ root: dir, repoRoot: REPO_ROOT })

        expect(report.scannedFiles).toBe(1)
        expect(report.violations).toHaveLength(0)
      } finally {
        rmSync(dir, { recursive: true, force: true })
      }
    })
  })

  // -------------------------------------------------------------------------
  // The repo-wide ratchet. This is the part that runs in CI on every push.
  // -------------------------------------------------------------------------
  describe(`ratchet over ${DEFAULT_SCOPE_ROOT}`, () => {
    const auditReport = () => scanScope({ repoRoot: REPO_ROOT })

    it('finds zero violations', () => {
      const report = auditReport()

      expect(formatReport(report)).toContain('found 0 violation(s)')
      expect(report.violations).toEqual([])
    })

    it('actually scanned the tree — a scan of nothing would also report zero', () => {
      const report = auditReport()

      // 200 -> 198 at 98.4-11 (2026-12-21): the releases fetch, the wine releases listener, the app-folder step, the wine manager and Epic sign-in shims are deleted; measured 199.
      expect(report.scannedFiles).toBeGreaterThan(198)
    })

    // 13th added 2026-10-12: `wine --version` stdout in tools/index.ts's
    // winetricks banner probe. A version string, not an auth command, and the
    // raw value is what a parser fix for an unrecognised wine build needs.
    // 14th added 2026-10-25 (quick-261025-kon): stderr of the fixed `reg add`
    // DllOverrides write in steam/bridge/bottleDllOverrides.ts, logged
    // (truncated) so a non-applied override is distinguishable in the log.
    // Dropped to 13 by quick-261029-toq: a retired store manager's `games.ts` held one exemption and
    // was deleted with it.
    // Back to 14 by quick-261103-wjs: stderr of the Steam installer launch
    // (powershell Start-Process -Verb RunAs / macOS open) in steam/clientSetup.ts.
    // Its only input is the downloaded installer path, and the stderr is the one
    // diagnostic for a cancelled UAC prompt.
    // 15th added by Phase 61 (61-07): stderr of `cxbottle --create` in
    // engine/perGameBottle.ts, the store-agnostic twin of the bottle.ts:882
    // exemption. Its only inputs are the bottle name and template.
    // Down to 14 by Phase 87 Plan 37 (D-06): the 13th, the `wine --version` probe in tools/index.ts, was
    // deleted with the TS tools tree (Rust spawns that probe now). A deletion, not a loosened gate.
    // Down to 13 by Phase 87 Plan 56c (D-06): the 15th above, `cxbottle --create` stderr in engine/perGameBottle.ts, was
    // deleted with the engine directory (Rust creates the bottle now). A deletion, not a loosened gate.
    // Down to 12 by Phase 88.2 Plan 24 (D-02): the stderr of `cmd /c winepath` (path translation) in
    // commandRunner.ts was deleted with the runner (Rust writes the one redacted command line now). A deletion, not a
    // loosened gate.
    // Down to 11 by Phase 90 Plan 17 (D-08): the stderr of the Steam installer launch in steam/clientSetup.ts was deleted
    // with that module (Rust's client setup launches the installer now). A deletion, not a loosened gate.
    // Down to 10 by Phase 96.1 Plan 09: the stderr of `cxbottle --create` in steam/bridgeBottleLifecycle.ts was deleted with
    // the TS provision (Rust creates the bridge bottle now). A deletion, not a loosened gate.
    // Down to 9 on main by Phase 91.2 Plan 14 (D-42): the two stdout/stderr exemptions in storeManagers/legendary/library.ts
    // were deleted with that file (Rust's Epic library runs legendary now). A deletion, not a loosened gate.
    // 8 after the merge of main into phase/95 (2026-12-11): both deletions apply, 11 - 1 - 2 = 8.
    // Down to 7 by Phase 96.3 Plan 15: the stderr of `cxbottle --create` in steam/provisionBottle.ts was deleted with that
    // module (Rust's bottled setup creates the bottle now). A deletion, not a loosened gate.
    // Down to 6 after the merge of main (2026-12-15): main's Phase 92.1 Plan 16 (D-19) deleted the REDmod deploy stdout exemption in
    // storeManagers/gog/games.ts; 7 - 1 = 6. A deletion, not a loosened gate.
    // Down to 5 by Phase 97.3 Plan 09: the stderr of the fixed `reg add` DllOverrides write in steam/bridge/bottleDllOverrides.ts
    // was deleted with the TS bridge launch head that called it (Rust's head writes the overrides now). A deletion, not a loosened gate.
    // Down to 4 by Phase 98.4 Plan 09 (2026-12-21): the stderr of the VC runtime probe in `detectVCRedist` was deleted with that function
    // (Rust's `frontend_ready_native` runs the probe now and logs no stderr). A deletion, not a loosened gate.
    it('carries exactly 4 exemptions — adding a 5th must be a conscious act', () => {
      const report = auditReport()

      expect(report.exemptions).toHaveLength(4)
    })

    it('pins WHICH files hold them, so a silent swap at the same count still fails', () => {
      const report = auditReport()
      const files = [...new Set(report.exemptions.map((e) => e.file))].sort()

      expect(files).toEqual(['src/backend/utils.ts'])
    })

    it('every exemption names the command whose output it is', () => {
      const report = auditReport()

      for (const exemption of report.exemptions) {
        expect(exemption.reason.length).toBeGreaterThan(10)
      }
    })

    it('every exemption is process output — no secret-named identifier is exempted anywhere', () => {
      const report = auditReport()
      const identifiers = [
        ...new Set(report.exemptions.map((e) => e.identifier))
      ].sort()

      // 92.1-18: the one `stdout` exemption was GOG's REDmod deploy (deleted in 92.1-16); every one left is a `stderr`.
      expect(identifiers.length).toBeGreaterThan(0)
      for (const identifier of identifiers) {
        expect(['stderr', 'stdout']).toContain(identifier)
      }
    })

    // Non-vacuity: prove the ratchet above can fail. If a sabotaged copy of a
    // real file scanned identically to the real one, the green run would be
    // measuring nothing.
    it('non-vacuity: a scratch copy of utils.ts with the gog defect appended IS caught', () => {
      const dir = mkdtempSync(join(tmpdir(), 'log-secret-gate-sabotage-'))
      try {
        const realPath = join(REPO_ROOT, 'src/backend/utils.ts')
        const sabotaged = join(dir, 'utils.sabotaged.ts')
        writeFileSync(
          sabotaged,
          `${readFileSync(realPath, 'utf-8')}\n${HISTORICAL_DEFECT}\n`
        )

        const before = auditReport()
        const after = scanScope({
          repoRoot: REPO_ROOT,
          extraFiles: [sabotaged]
        })

        expect(before.violations).toHaveLength(0)
        expect(after.violations).toHaveLength(1)
        expect(after.violations[0]).toMatchObject({
          kind: 'process-output',
          identifier: 'stdout'
        })
      } finally {
        rmSync(dir, { recursive: true, force: true })
      }
    })
  })
})

/**
 * Writes `source` into a throwaway scope root and returns its path. Used by the
 * `formatReport` cases, which need a real `ScopeScanReport` rather than a
 * hand-built one so the report wording is exercised end to end.
 */
function mkScratchScope(source: string): string {
  const dir = mkdtempSync(join(tmpdir(), 'log-secret-gate-scope-'))
  writeFileSync(join(dir, 'fixture.ts'), source)
  return dir
}
