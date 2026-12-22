/**
 * Phase 73 (D-03), amended by Phase 90.1 (SC2, 90.1-27, 2026-12-04): the gamelib-depot OPS and the
 * shell. The crate has all four ops (the CLI and gamelib-steaminstall's in-process host use them);
 * the shell has no handler for any of them and hosts no depot job. 98.5-10 removed the rustInvoke
 * wire, and with it this file's transport, schema and contract pins. Static reads only, no spawn.
 */
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { defined } from 'backend/testUtils/indexed'
import { readTauriShellProductionSource } from 'backend/testUtils/tauriShellSource'
import { sidecarInternalCallers } from '../../common/types/ipc/sidecarInternal'

const ROOT = join(__dirname, '..', '..', '..')
const libRs = readFileSync(
  join(ROOT, 'src-tauri/crates/gamelib-depot/src/lib.rs'),
  'utf8'
)
const shellSource = readTauriShellProductionSource()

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

describe('depot ops and the shell (D-03, SC2)', () => {
  it('anti-vacuity: OPS extraction found the four ops and the extractor rejects a missing name', () => {
    expect([...OPS].sort()).toEqual([
      'depot_finalize',
      'depot_job_cancel',
      'depot_job_run',
      'depot_manifest_summary'
    ])
    expect(() => extractConst(libRs, 'NO_SUCH_CONST')).toThrow('not found')
  })

  it('no depot op has a shell handler, and the shell has no depot job host', () => {
    for (const op of OPS) {
      expect(shellSource).not.toContain(`fn rpc_${op}(`)
    }
    expect(shellSource).not.toMatch(/gamelib_depot::dispatch\(/)
    expect(shellSource).not.toMatch(/\bShellJobHost\b/)
    // Positive control: a kept neighbour's handler, through the same reader.
    expect(
      shellSource.match(/^pub\(crate\) fn rpc_downloads_enqueue\(/gm) ?? []
    ).toHaveLength(1)
  })

  // 2026-12-04 (90.1-26): the Node half of the depot callback round trip is deleted
  // (depotHostRegistration.ts and its three schemas); 90.1-27 deleted the shell half with ShellJobHost.
  it('the shell-caller depot channels are gone from sidecarInternal and from the shell', () => {
    for (const c of [
      'depotCdnToken',
      'depotManifestRequestCode',
      'depotJobEvent'
    ]) {
      expect(Object.keys(sidecarInternalCallers)).not.toContain(c)
      expect(shellSource).not.toContain(`"${c}"`)
    }
  })
})
