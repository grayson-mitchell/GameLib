/**
 * Phase 94 (plan 11): the gamelib-shortcuts OPS and the shell's handlers must not drift. The
 * channel half went with the rustInvoke wire (98.5-10). Static reads only, no spawn.
 */
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { defined } from 'backend/testUtils/indexed'
import { readTauriShellProductionSource } from 'backend/testUtils/tauriShellSource'

const ROOT = join(__dirname, '..', '..', '..')
const libRs = readFileSync(
  join(ROOT, 'src-tauri/crates/gamelib-shortcuts/src/lib.rs'),
  'utf8'
)

function extractOps(source: string): string[] {
  const m = /pub const OPS:[^=]*=\s*&\[([^\]]*)\]/.exec(source)
  if (!m) throw new Error('OPS not found')
  return [...defined(m[1], 'OPS body').matchAll(/"([^"]+)"/g)].map((x) =>
    defined(x[1], 'OPS entry')
  )
}

const OPS = extractOps(libRs)

describe('shortcuts ops (plan 94-11)', () => {
  it('anti-vacuity: extraction found the ops and the extractor rejects a missing const', () => {
    expect(OPS.length).toBeGreaterThanOrEqual(1)
    expect(() => extractOps('nothing here')).toThrow('OPS not found')
  })
})

describe('shortcuts shell arms', () => {
  const shell = readTauriShellProductionSource()

  it('every op has one rpc handler and one crate call', () => {
    for (const op of OPS) {
      expect(
        (shell.match(new RegExp(`fn rpc_${op}\\(`, 'g')) ?? []).length
      ).toBe(1)
      expect(shell).toContain(`gamelib_shortcuts::dispatch_sync("${op}"`)
    }
  })
})
