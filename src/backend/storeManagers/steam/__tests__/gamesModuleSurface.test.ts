/**
 * Pins the export surface of steam/games.ts (62-05, D-05).
 *
 * The module-state, requirements and DRM helpers that used to live above the
 * class moved to gameSessionState.ts / gameRequirements.ts / gameDrmLaunch.ts
 * (and gameProtocolUrl.ts / gameConstants.ts). Every importer and jest.mock
 * targets the owning module, so games.ts must not re-export any of them. A
 * re-export would hide a stale import path and fork jest.mock targets.
 *
 * It also pins the sibling import order of the lifted modules: forward only,
 * except for the named cycle edges below (quick-261108-ca6). Those exist
 * because the SteamGame forwarding stubs that used to dodge them are gone; they
 * are safe because no module reads a cycle partner's export at top level.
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

// Changes only when a later phase-62 plan moves another symbol out of
// games.ts (the class method lifts in 62-06..62-08 leave this list alone).
const GAMES_TS_EXPORTS = ['SteamGame']

const MOVED_OWNERS = [
  'gameConstants.ts',
  'gameSessionState.ts',
  'gameRequirements.ts',
  'gameDrmLaunch.ts',
  'gameProtocolUrl.ts'
]

// Lifted method clusters (62-06..62-08): free functions taking `steamGame`.
// They may reference the class only via `import type SteamGame from './games'`.
const LIFTED_OWNERS = [
  'gameEligibility.ts',
  'bridgeInstallState.ts',
  // 90.1-22: gameInstall.ts and gameInstallDepot.ts are deleted; their survivors are the install route shell and the
  // in-flight join over the Rust install op.
  'installRouteShell.ts',
  'installFlight.ts',
  'gameInstallBridge.ts',
  // 90.2-19: the bottle-or-bridge branch of the install route shell (96).
  'bottleInstallRoute.ts',
  // 90.2-16: gameLaunchOverlay.ts moved to bridge/overlay/launchOverlay.ts.
  'gameBridgeLaunch.ts',
  'gameBridgeLaunchGate.ts',
  'gameBridgeWineLaunch.ts',
  'gameEngineDialogs.ts',
  'gameLaunch.ts',
  'gameMaintenance.ts',
  // 90.1-24: gameUninstall.ts is deleted; its survivors are the uninstall route shell (90.2), the bridge half (95)
  // and the bottle half (96). The native terminals are Rust's.
  'uninstallRouteShell.ts',
  'uninstallBridge.ts',
  'uninstallBottle.ts',
  'gameMetadata.ts'
]

describe('steam/games.ts module surface (D-05)', () => {
  const src = readFileSync(join(__dirname, '..', 'games.ts'), 'utf8')

  it('exports exactly the pinned names', () => {
    expect(exportedNames('games.ts').sort()).toEqual(
      [...GAMES_TS_EXPORTS].sort()
    )
  })

  it('re-exports nothing (no `export ... from`, no `export { ... }`)', () => {
    expect(src).not.toMatch(/^export\s*\{/m)
    expect(src).not.toMatch(/^export\s*\*/m)
    expect(src).not.toMatch(/^export\b[^\n]*\bfrom\s+'/m)
  })

  it('does not export any symbol owned by a moved module', () => {
    const gamesExports = new Set(exportedNames('games.ts'))
    for (const owner of MOVED_OWNERS) {
      const names = exportedNames(owner)
      expect(names.length).toBeGreaterThan(0)
      for (const name of names) {
        expect(gamesExports.has(name)).toBe(false)
      }
    }
  })

  it('no moved module imports games.ts (they stay leaves)', () => {
    for (const owner of MOVED_OWNERS) {
      const text = readFileSync(join(__dirname, '..', owner), 'utf8')
      expect(text).not.toMatch(/from\s+'\.\/games'/)
    }
  })

  it('lifted modules import games.ts type-only and re-export nothing', () => {
    for (const owner of LIFTED_OWNERS) {
      const text = readFileSync(join(__dirname, '..', owner), 'utf8')
      const imports = [...text.matchAll(/^import\b[^\n]*from\s+'\.\/games'/gm)]
      for (const m of imports) {
        expect(m[0]).toBe("import type SteamGame from './games'")
      }
      expect(text).not.toMatch(/^export\s*\{/m)
      expect(text).not.toMatch(/^export\b[^\n]*\bfrom\s+'/m)
    }
  })

  it('does not export any symbol owned by a lifted module', () => {
    const gamesExports = new Set(exportedNames('games.ts'))
    for (const owner of LIFTED_OWNERS) {
      const names = exportedNames(owner)
      expect(names.length).toBeGreaterThan(0)
      for (const name of names) {
        expect(gamesExports.has(name)).toBe(false)
      }
    }
  })

  it('lifted modules import siblings forward only, bar the named cycle edges', () => {
    // gameEligibility -> installRouteShell -> gameLaunch ->
    // gameBridgeLaunch; the uninstall route shell, its bridge and bottle
    // halves, and gameMaintenance sit beside them, and nothing game* imports
    // them (installRouteShell replaced gameInstall, 90.1-22;
    // uninstallRouteShell replaced gameUninstall, 90.1-24).
    // gameMetadata (65-13) is a leaf beneath gameEligibility, which calls it.
    // gameEngineDialogs (78-05) sits below gameLaunch and gameBridgeLaunch,
    // which both import it; it imports no game* sibling.
    const FORWARD: Record<string, number> = {
      gameMetadata: -1,
      gameEligibility: 0,
      bridgeInstallState: 0,
      installFlight: 0,
      installRouteShell: 1,
      gameInstallBridge: 2,
      bottleInstallRoute: 3,
      gameEngineDialogs: 1,
      gameLaunch: 2,
      gameBridgeLaunch: 3,
      gameBridgeLaunchGate: 3,
      gameBridgeWineLaunch: 4,
      uninstallRouteShell: 4,
      uninstallBridge: 4,
      uninstallBottle: 4,
      gameMaintenance: 4
    }
    // Edges that point against the order above. Every use is inside a function
    // body, so the CJS cycle resolves by call time (checked in quick-261108-ca6).
    const CYCLE_EDGES = new Set<string>([
      // 90.2-19: the install route shell's bridge install moved into bottleInstallRoute.ts, which imports
      // gameInstallBridge forward, so the installRouteShell->gameInstallBridge edge is retired.
      // 90.2-16: gameLaunch.ts's bridge half moved into bridge/ files, which retired the gameInstallBridge<->gameLaunch,
      // gameLaunch->gameBridgeLaunchGate and gameLaunch->gameBridgeWineLaunch edges.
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
