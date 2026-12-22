/**
 * Phase 82 (plan 05, D-07): the gamelib-safety OPS and the shell handlers must not drift. The
 * channel constants went with the rustInvoke wire (98.5-10). Static reads only, no spawn.
 */
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { defined } from 'backend/testUtils/indexed'
import { readTauriShellProductionSource } from 'backend/testUtils/tauriShellSource'

const ROOT = join(__dirname, '..', '..', '..')
const libRs = readFileSync(
  join(ROOT, 'src-tauri/crates/gamelib-safety/src/lib.rs'),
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

describe('safety ops (plan 82-05)', () => {
  it('anti-vacuity: extraction found the ops and the extractor rejects a missing const', () => {
    expect(OPS).toHaveLength(2)
    expect(() => extractOps('nothing here')).toThrow('OPS not found')
  })
})

describe('safety shell arms', () => {
  const shell = readTauriShellProductionSource()

  // Phase 98.5 deleted the rustInvoke router, so the arms are gone; the native callers run the handlers.
  it('every op has exactly one rpc handler, into the gamelib-safety dispatch', () => {
    for (const op of OPS) {
      expect(
        (shell.match(new RegExp(`fn rpc_${op}\\(`, 'g')) ?? []).length
      ).toBe(1)
      expect(shell).toContain(`gamelib_safety::dispatch("${op}", args)`)
    }
  })

  it('the safety arm file logs nothing (T-28-04)', () => {
    const src = readFileSync(
      join(ROOT, 'src-tauri/src/safety_dispatch.rs'),
      'utf8'
    )
    expect(src).not.toMatch(/log(Info|Warning|Error|Debug)|println!|eprintln!/)
  })
})
