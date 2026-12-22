/**
 * Gate for quick task 260816-hdg: `depotSignalCaptured`, the read-boundary normalization that stops a pre-D-17 residue cache
 * entry (`platformsCaptured: true` with NO `is_windows_native`) from asserting a depot signal it never captured.
 *
 * 98.4-08 (2026-12-21): the TypeScript helper (`steam/metadataCapture.ts`) is deleted. Its one caller was the Steam router's member
 * reads, deleted with the router; the rule is Rust's `depot_signal_captured` (`gamelib-steamcm` `refresh/meta_entry.rs`), whose own
 * unit tests hold the truth table. What stays here is the source gate over the Rust call sites and the HARD PROHIBITION on
 * `steamPlatformRow.ts`, which the residue shape makes worth keeping: an inverted comparison there would read the 370 residue
 * entries as "no Windows build".
 *
 * Every assertion runs against COMMENT-STRIPPED source: `steamPlatformRow.ts`'s own header quotes the forbidden inverted comparison
 * verbatim while explaining why it is forbidden. Matching is on the expression with tolerant whitespace, never a line number.
 */
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { stripSourceComments } from 'backend/testUtils/stripSourceComments'

const readStripped = (relPath: string): string =>
  stripSourceComments(readFileSync(join(__dirname, relPath), 'utf8'))

// 79-41: the Refresh assembly and the enrichment merge live in Rust; these gates read the
// Rust modules that now carry the rules (Rust tests there carry the behaviour).
const CM_REFRESH_DIR = join(
  __dirname,
  '../../../../../src-tauri/crates/gamelib-steamcm/src/refresh'
)
const readRust = (name: string): string =>
  readFileSync(join(CM_REFRESH_DIR, name), 'utf8')
const assembleRs = readRust('assemble.rs')
const enrichRs = readRust('enrich.rs')
const steamPlatformRowSource = readStripped(
  '../../../../frontend/screens/Library/components/InstallModal/steamPlatformRow.ts'
)

describe('source gate: the Rust depot-signal reads are normalized', () => {
  it('refresh/assemble.rs seeds GameInfo.steamPlatformsCaptured through depot_signal_captured', () => {
    expect(assembleRs).toMatch(/"steamPlatformsCaptured"/)
    expect(assembleRs).toMatch(/depot_signal_captured\(cached\)/)
  })

  it('refresh/assemble.rs imports depot_signal_captured from meta_entry', () => {
    expect(assembleRs).toMatch(/use super::meta_entry::\{depot_signal_captured/)
  })
})

describe('source gate: Phase 51 Plan 09 bridge verdict carry-forward (D-51-07)', () => {
  it("refresh/enrich.rs's enumerated write carries forward an existing bridge field, mirroring forcedWindowsViaBottle", () => {
    expect(enrichRs).toMatch(
      /entry\.bridge\s*=\s*cached\s*\.and_then\(\|c\| c\.bridge\.clone\(\)\)/
    )
  })
})

describe('source gate: the HARD PROHIBITION on steamPlatformRow.ts', () => {
  it('hasSteamWindowsDepot keeps its strict equality against the depot field', () => {
    expect(steamPlatformRowSource).toMatch(/is_windows_native === true/)
  })

  it('does NOT contain the treatsAbsentAsAvailable inverted comparison', () => {
    expect(steamPlatformRowSource).not.toMatch(/is_windows_native !== false/)
  })
})
