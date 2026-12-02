/**
 * Phase 90 (90-17, D-10, SC2): the sidecar boot holds no Steam session policy. The four steps that configured the Rust
 * CM client, paid the owed Mac Steam go-online record, built the token store and swept the orphaned token are gone
 * (Rust runs their twins since 90-14), and so is the configure gate that wrapped the host transport. What remains is
 * the ordering of the Steam steps that stayed.
 */
import { readFileSync } from 'fs'
import { join } from 'path'

jest.mock('backend/logger', () => ({
  logInfo: jest.fn(),
  logError: jest.fn(),
  logWarning: jest.fn(),
  logDebug: jest.fn(),
  LogPrefix: new Proxy({}, { get: (_t, k) => String(k) })
}))

type Boot = typeof import('../bootstrap')

/** The boot step names, loaded from a fresh registry. */
function stepNames(): readonly string[] {
  let m: Boot | undefined
  jest.isolateModules(() => {
    // eslint-disable-next-line @typescript-eslint/no-require-imports
    m = require('../bootstrap') as Boot
  })
  return (m as Boot).BOOT_STEP_NAMES
}

const bootstrapSource = (): string =>
  readFileSync(join(__dirname, '../bootstrap.ts'), 'utf-8')

describe('boot steamcm wiring (90-17)', () => {
  it.each([
    'steam-token-store',
    'steamcm-configure',
    'mac-steam-online-restore',
    'orphaned-token-cleanup'
  ])('the %s step is gone', (name) => {
    expect(stepNames()).not.toContain(name)
    expect(bootstrapSource()).not.toContain(`name: '${name}'`)
  })

  it('keeps the Steam steps that stayed: session state, anonymous source, user shim, adoption resume', () => {
    const names = stepNames()
    for (const name of [
      'steam-session-state',
      'steam-anonymous-client',
      'steam-user',
      'steam-adoption-resume',
      'secret-stores'
    ]) {
      expect(names).toContain(name)
    }
  })

  it('orders steam-adoption-resume directly after steam-library-mirror, after rpc-server (Phase 81 D-07)', () => {
    const names = stepNames()
    const at = (n: string) => names.indexOf(n)
    expect(at('steam-adoption-resume')).toBe(at('steam-library-mirror') + 1)
    expect(at('steam-adoption-resume')).toBeGreaterThan(at('rpc-server'))
  })

  it('the source has no configure gate, configure or wrap-restore channel and no token store slot', () => {
    const src = bootstrapSource()
    expect(src).not.toMatch(/steamCmConfigGate|createSteamCmConfigGate/)
    expect(src).not.toMatch(/RUST_STEAMCM_CONFIGURE|configureSteamCm/)
    expect(src).not.toMatch(
      /RUST_STEAMCM_WRAP_RESTORE_IF_OWED|restoreOwedMacSteamOnlineAtBoot/
    )
    expect(src).not.toMatch(
      /createTokenStoreSlot|clearOrphanedElectronToken|SidecarKeyringTokenStore|DevVaultTokenStore/
    )
  })

  it('the host-services step passes the transport straight through', () => {
    const src = bootstrapSource()
    expect(src).toMatch(/requestRustInvoke: rpc\.requestRustInvoke/)
    expect(src).not.toMatch(/gate\.requestRustInvoke/)
  })
})
