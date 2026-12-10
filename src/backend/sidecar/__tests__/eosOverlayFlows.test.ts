/**
 * The sidecar no longer registers any EOS (Epic Online Services) overlay channel (Phase 91.1 Plan 22, D-22): all eight are native `legendary`
 * channels answered by the Rust shell, and `eosOverlayFlowRegistration.ts` is deleted (with it the sidecar's one place that wired them).
 * The registration module is gone, `handlers.ts` does not name it, and no sidecar source names an EOS channel in code (one owner per channel,
 * D-12). The native router's manifest tests (`native_manifest_legendary_*`, Rust) prove the other side: each channel has a handler there.
 *
 * The fail-closed gate proof that lived here (Phase 35 plan 26, REQ-35-17, T-35-122: `remove()` refuses on every non-`true` `confirmed`,
 * `enable()`'s not-installed branch reports `installNow: true`) exercised the TypeScript `eos_overlay.ts`, deleted in 91.2-14 (D-42). Its Rust
 * twins are the crate's `golden_eos` replays and the shell's `legendary_native` tests.
 */

import { existsSync, readdirSync, readFileSync } from 'fs'
import { join } from 'path'

import { stripSourceComments } from 'backend/testUtils/stripSourceComments'

const EOS_CHANNELS = [
  'getEosOverlayStatus',
  'getLatestEosOverlayVersion',
  'updateEosOverlayInfo',
  'installEosOverlay',
  'removeEosOverlay',
  'enableEosOverlay',
  'disableEosOverlay',
  'isEosOverlayEnabled'
]

const SIDECAR_DIR = join(__dirname, '..')

describe('the sidecar registers no EOS overlay channel -- all eight are native `legendary` channels', () => {
  it('the registration module is deleted and handlers.ts does not name it', () => {
    expect(existsSync(join(SIDECAR_DIR, 'eosOverlayFlowRegistration.ts'))).toBe(
      false
    )
    const handlers = readFileSync(join(SIDECAR_DIR, 'handlers.ts'), 'utf-8')
    expect(handlers).not.toContain('registerEosOverlayFlows')
    expect(handlers).not.toContain('eosOverlayFlowRegistration')
  })

  it('no sidecar source file names an EOS overlay channel in code (comment-stripped)', () => {
    const sources = readdirSync(SIDECAR_DIR).filter((f) => f.endsWith('.ts'))
    // Anti-vacuity: the scan reads the family, not an empty directory.
    expect(sources.length).toBeGreaterThan(10)
    for (const file of sources) {
      const stripped = stripSourceComments(
        readFileSync(join(SIDECAR_DIR, file), 'utf-8')
      )
      for (const channel of EOS_CHANNELS) {
        expect({ file, channel, named: stripped.includes(channel) }).toEqual({
          file,
          channel,
          named: false
        })
      }
    }
  })

  it('gate self-test (anti-vacuity): a comment-only mention of a channel is not detected, a registration is', () => {
    expect(
      stripSourceComments(
        '// enableEosOverlay is native\nconst a = 1'
      ).includes('enableEosOverlay')
    ).toBe(false)
    expect(
      stripSourceComments(
        "ipc.handle('enableEosOverlay', async () => 1)"
      ).includes('enableEosOverlay')
    ).toBe(true)
  })
})
