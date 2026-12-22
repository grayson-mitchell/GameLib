/**
 * Phase 63 (D-03, D-01): one implementation, two front ends. The TS scan op lists in `scanTypes`
 * and the gamelib-scan library ops must not drift. The channel half went with the rustInvoke wire
 * (98.5-10). Static reads only, no spawn.
 */
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { defined } from 'backend/testUtils/indexed'
import { CLI_ONLY_SCAN_OPS, SCAN_OPS } from '../scanTypes'

const ROOT = join(__dirname, '..', '..', '..', '..')
const libRs = readFileSync(
  join(ROOT, 'src-tauri/crates/gamelib-scan/src/lib.rs'),
  'utf8'
)

function extractConst(source: string, name: string): string[] {
  const m = new RegExp(`pub const ${name}:[^=]*=\\s*&\\[([^\\]]*)\\]`).exec(
    source
  )
  if (!m) throw new Error(`${name} not found`)
  return [...defined(m[1], `${name} body`).matchAll(/"([^"]+)"/g)].map((x) =>
    defined(x[1], `${name} entry`)
  )
}

const OPS = extractConst(libRs, 'OPS')
const CLI_ONLY = extractConst(libRs, 'CLI_ONLY_OPS')

describe('scan op parity (D-03)', () => {
  it('anti-vacuity: OPS extraction found the ops', () => {
    expect(OPS.length).toBeGreaterThanOrEqual(7)
    expect(CLI_ONLY.length).toBeGreaterThanOrEqual(1)
  })

  it('scanTypes SCAN_OPS and CLI_ONLY_SCAN_OPS equal the library', () => {
    expect([...SCAN_OPS].sort()).toEqual([...OPS].sort())
    expect([...CLI_ONLY_SCAN_OPS].sort()).toEqual([...CLI_ONLY].sort())
  })
})
