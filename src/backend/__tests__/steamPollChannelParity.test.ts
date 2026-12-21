/**
 * Phase 80 (plan 18): the gamelib-steampoll OPS and the shell handlers must not drift. Static reads only, no
 * spawn. The TS `STEAMPOLL_OPS` mirror this also compared was deleted with the backend in 98.5-09, and the
 * channel constants with the rustInvoke wire in 98.5-10.
 */
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { defined } from 'backend/testUtils/indexed'
import { readTauriShellProductionSource } from 'backend/testUtils/tauriShellSource'

const ROOT = join(__dirname, '..', '..', '..')
const dispatchRs = readFileSync(
  join(ROOT, 'src-tauri/crates/gamelib-steampoll/src/dispatch.rs'),
  'utf8'
)

function extractOps(source: string): string[] {
  const m = /pub const OPS:[^=]*=\s*&\[([^\]]*)\]/.exec(source)
  if (!m) throw new Error('OPS not found')
  return [...defined(m[1], 'OPS body').matchAll(/"([^"]+)"/g)].map((x) =>
    defined(x[1], 'OPS entry')
  )
}

const OPS = extractOps(dispatchRs)

describe('steampoll ops (plan 80-18)', () => {
  it('anti-vacuity: extraction found the ops and the extractor rejects a missing const', () => {
    expect(OPS).toHaveLength(28)
    expect(() => extractOps('nothing here')).toThrow('OPS not found')
  })
})

describe('steampoll shell handlers', () => {
  const shell = readTauriShellProductionSource()

  // Phase 98.5 deleted the rustInvoke router and the wrappers only it called. A wrapper that is left has
  // a native caller and still passes straight to the crate op of its own name.
  it('every rpc handler left is a crate op, into the gamelib-steampoll dispatch', () => {
    const handlers = [...shell.matchAll(/fn rpc_(steampoll_\w+)\(/g)].map((m) =>
      defined(m[1], 'steampoll handler name')
    )
    expect(handlers.length).toBeGreaterThan(0)
    expect(new Set(handlers).size).toBe(handlers.length)
    for (const op of handlers) {
      expect(OPS).toContain(op)
      expect(shell).toContain(`gamelib_steampoll::dispatch("${op}", args)`)
    }
  })
})
