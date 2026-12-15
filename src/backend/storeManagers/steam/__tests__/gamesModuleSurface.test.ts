/**
 * Pins the shape of the modules lifted out of steam/games.ts (62-05, D-05; quick-261108-ca6).
 *
 * 90.2-25 deleted games.ts: the Steam Game is the router (`router/steamRouter.ts`, 90.2-24), so the games.ts surface
 * pins (its one export, its re-exports, its overlap with the moved and lifted modules) went with it. What survives is
 * the lifted modules' own shape: none re-exports anything, none imports the deleted `./games`, and siblings import
 * each other forward only, except for the named cycle edges below. Those are safe because no module reads a cycle
 * partner's export at top level.
 */
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { defined } from './fixtures/indexed'

const DECL =
  /^export\s+(?:default\s+)?(?:async\s+)?(?:function|const|let|class|type|interface)\s+(\w+)/gm

const exportedNames = (file: string): string[] => {
  const src = readFileSync(join(__dirname, '..', file), 'utf8')
  return [...src.matchAll(DECL)].map((m) => defined(m[1], 'export name'))
}

// The leaves the 62 split moved the module state, requirements and DRM helpers into. 90.2-25: gameProtocolUrl.ts is
// deleted (the protocol URL is Rust's launch).
const MOVED_OWNERS = [
  'gameConstants.ts',
  'gameSessionState.ts',
  'gameRequirements.ts',
  'gameDrmLaunch.ts'
]

// Lifted method clusters (62-06..62-08): free functions taking the Steam game handle. 90.2-25 deleted gameEligibility.ts,
// installRouteShell.ts, gameLaunch.ts, uninstallRouteShell.ts and gameMetadata.ts (the router's members call Rust).
const LIFTED_OWNERS = [
  'bridgeInstallState.ts',
  'installFlight.ts',
  'bridgeInstallDriver.ts',
  // 90.2-19: the bottle-or-bridge branch of the install route (96).
  'bottleInstallRoute.ts',
  // 90.2-16: gameLaunchOverlay.ts moved to bridge/overlay/launchOverlay.ts.
  'gameBridgeLaunch.ts',
  'gameBridgeLaunchGate.ts',
  'gameBridgeWineLaunch.ts',
  'gameEngineDialogs.ts',
  'gameMaintenance.ts',
  // 90.1-24: the bridge half (95) and the bottle half (96) of the uninstall. The native terminals are Rust's.
  // 95.3-15: the bridge half is bridgeMaintenanceDriver.ts (the uninstall, verify and update drivers over the Rust ops).
  // 96.3-17: uninstallBottle.ts (the bottle half) is deleted; the bottled uninstall is Rust's.
  'bridgeMaintenanceDriver.ts'
]

describe('the modules lifted out of steam/games.ts (D-05)', () => {
  it('every moved and lifted module still exports something (the lists are live)', () => {
    for (const owner of [...MOVED_OWNERS, ...LIFTED_OWNERS]) {
      expect({ owner, n: exportedNames(owner).length > 0 }).toEqual({
        owner,
        n: true
      })
    }
  })

  it('no moved or lifted module imports the deleted ./games, and none re-exports anything', () => {
    for (const owner of [...MOVED_OWNERS, ...LIFTED_OWNERS]) {
      const text = readFileSync(join(__dirname, '..', owner), 'utf8')
      expect(text).not.toMatch(/'\.\/games'/)
      expect(text).not.toMatch(/^export\s*\{/m)
      expect(text).not.toMatch(/^export\s*\*/m)
      expect(text).not.toMatch(/^export\b[^\n]*\bfrom\s+'/m)
    }
  })

  it('lifted modules import siblings forward only, bar the named cycle edges', () => {
    // installFlight and bridgeInstallState are leaves; bridgeInstallDriver (renamed in 95.2-14) sits above them and bottleInstallRoute above
    // it. gameEngineDialogs (78-05) sits below gameBridgeLaunch, which imports it. The uninstall halves and
    // gameMaintenance sit beside them, and nothing game* imports them.
    const FORWARD: Record<string, number> = {
      bridgeInstallState: 0,
      installFlight: 0,
      gameEngineDialogs: 1,
      bridgeInstallDriver: 2,
      bottleInstallRoute: 3,
      gameBridgeLaunch: 3,
      gameBridgeLaunchGate: 3,
      gameBridgeWineLaunch: 4,
      bridgeMaintenanceDriver: 4,
      gameMaintenance: 4
    }
    // Edges that point against the order above. Every use is inside a function
    // body, so the CJS cycle resolves by call time (checked in quick-261108-ca6).
    const CYCLE_EDGES = new Set<string>([
      'gameBridgeLaunch->gameBridgeWineLaunch',
      'gameBridgeLaunchGate->gameBridgeLaunch'
    ])
    for (const owner of LIFTED_OWNERS) {
      const ownerName = owner.replace(/\.ts$/, '')
      expect(FORWARD[ownerName]).toBeDefined()
      const text = readFileSync(join(__dirname, '..', owner), 'utf8')
      const targets = [...text.matchAll(/(?:from|import)\s+'\.\/(game\w+)'/g)]
        .map((m) => defined(m[1], 'import target'))
        .filter((name) => `${name}.ts` !== owner && name in FORWARD)
      for (const target of targets) {
        if (CYCLE_EDGES.has(`${ownerName}->${target}`)) continue
        expect(defined(FORWARD[target], target)).toBeLessThan(
          defined(FORWARD[ownerName], ownerName)
        )
      }
    }
  })
})
