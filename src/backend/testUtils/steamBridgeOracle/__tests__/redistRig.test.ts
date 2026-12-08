/**
 * Pins the Phase 95.1 redist rig (95.1-01): a wine call records the bound the TS armed (never a typed
 * number), a hang records only after the clock passes the bound, the ledger gate channels are answered
 * and never recorded, and an unscripted wine call fails the case loudly. Each test drives the real
 * `createSharedRedistInstaller` through the rig on a fake HOME profile.
 */
import { existsSync, mkdirSync, readdirSync, writeFileSync } from 'fs'
import { dirname, join } from 'path'
import {
  RUST_ENGINE_BOTTLE_REAP_SURVIVORS,
  RUST_ENGINE_CX_RESOLVE_BIN_DIR,
  RUST_STEAMINSTALL_SHARED_REDIST
} from 'common/types/sidecarTransport'
import {
  createSharedRedistInstaller,
  REDIST_PROCESS_TIMEOUT_MS
} from 'backend/storeManagers/steam/bridge/sharedRedistInstall'
import {
  withSteamBridgeOracleProfile,
  type SteamBridgeOracleProfile
} from '../harness'
import {
  createRedistRig,
  EXIT_OK,
  HANGS,
  REG_ABSENT,
  WINE_RUN_COMMAND,
  type RedistRig,
  type RedistRigOptions
} from '../redistRig'

const APP_ID = '1000000'

/** One vcredist depot with one applicable entry, written out here (the recorder reads the fixture). */
const DEPOT = {
  depotId: '228983',
  gid: 'gid-228983',
  kind: 'vcredist',
  label: 'vcredist 2010',
  installDirHost: '/cache/steamapps/common/Steamworks Shared',
  entries: [
    {
      name: 'x86',
      hasRunKey:
        'HKEY_LOCAL_MACHINE\\Software\\Valve\\Steam\\Apps\\CommonRedist\\vcredist\\2010',
      minimumHasRunValue: 1,
      processes: [
        {
          process:
            '%INSTALLDIR%\\_CommonRedist\\vcredist\\2010\\vcredist_x86.exe',
          command: '/quiet /norestart'
        }
      ],
      requirementOs: null
    }
  ]
}

function scriptSessionEnds(p: SteamBridgeOracleProfile, times: number): void {
  p.scriptRust(RUST_ENGINE_CX_RESOLVE_BIN_DIR, '/cx/bin')
  p.scriptRust(RUST_ENGINE_BOTTLE_REAP_SURVIVORS, {
    found: [],
    terminated: 0,
    killed: 0,
    kept: []
  })
  for (let i = 0; i < times; i++) {
    p.scriptSpawn({ code: 0, stdout: '', stderr: '' })
  }
}

async function withRig(
  fn: (p: SteamBridgeOracleProfile, rig: RedistRig) => Promise<void>,
  options: RedistRigOptions = {}
): Promise<void> {
  await withSteamBridgeOracleProfile(async (p) => {
    const rig = createRedistRig(p, options)
    try {
      rig.seedBottle(APP_ID)
      await fn(p, rig)
    } finally {
      rig.dispose()
    }
  })
}

const wineBounds = (p: SteamBridgeOracleProfile): number[] =>
  p
    .takeRecorded()
    .rust.filter((r) => r.channel === WINE_RUN_COMMAND)
    .map((r) => (r.args[0] as { timeoutMs: number }).timeoutMs)

describe('redist rig', () => {
  it('records the bound the TS armed on every wine call: 300000 for the installer, 15000 for registry steps', async () => {
    await withRig(async (p, rig) => {
      p.scriptRust(RUST_STEAMINSTALL_SHARED_REDIST, {
        status: 'ok',
        depots: [DEPOT],
        failed: [],
        skipped: []
      })
      scriptSessionEnds(p, 2)
      rig.scriptWine(
        REG_ABSENT,
        REG_ABSENT,
        EXIT_OK,
        EXIT_OK,
        EXIT_OK,
        EXIT_OK,
        REG_ABSENT
      )
      await createSharedRedistInstaller().installSteamBridgeSharedRedists(
        rig.deps,
        APP_ID,
        rig.bottleSettings(APP_ID)
      )
      rig.finish()
      const bounds = wineBounds(p)
      expect(bounds).toEqual([
        15000,
        15000,
        15000,
        REDIST_PROCESS_TIMEOUT_MS,
        15000,
        15000,
        15000
      ])
      expect(REDIST_PROCESS_TIMEOUT_MS).toBe(300000)
    })
  })

  it('records a hang as { hangs: true } only after the clock passes the bound', async () => {
    await withRig(async (p, rig) => {
      p.scriptRust(RUST_STEAMINSTALL_SHARED_REDIST, {
        status: 'ok',
        depots: [DEPOT],
        failed: [],
        skipped: []
      })
      scriptSessionEnds(p, 2)
      // HasRunKey query, Graphics query, Graphics add, the installer hangs, then the restore:
      // Graphics delete and its verify query.
      rig.scriptWine(
        REG_ABSENT,
        REG_ABSENT,
        EXIT_OK,
        HANGS,
        EXIT_OK,
        REG_ABSENT
      )
      let settled = false
      const run = createSharedRedistInstaller()
        .installSteamBridgeSharedRedists(
          rig.deps,
          APP_ID,
          rig.bottleSettings(APP_ID)
        )
        .then(() => {
          settled = true
        })
      await rig.untilHung()
      // Nothing has passed the bound: the call is pending, the clock has not moved, no reply exists.
      expect(settled).toBe(false)
      expect(p.atMs()).toBe(0)
      rig.expireHung()
      expect(p.atMs()).toBe(REDIST_PROCESS_TIMEOUT_MS)
      await run
      rig.finish()
      const wine = p
        .takeRecorded()
        .rust.filter((r) => r.channel === WINE_RUN_COMMAND)
      const hung = wine.find(
        (r) => r.reply !== undefined && 'hangs' in (r.reply as object)
      )
      expect(hung?.reply).toEqual({ hangs: true })
      expect((hung?.args[0] as { timeoutMs: number }).timeoutMs).toBe(
        REDIST_PROCESS_TIMEOUT_MS
      )
      expect(wine.filter((r) => r.reply === undefined)).toEqual([])
    })
  })

  it('answers the ledger gate channels from the real file and never records them', async () => {
    await withRig(async (p, rig) => {
      // An unreadable ledger: the gate says so, the backup copy lands in files, neither is recorded.
      const ledger = join(p.home, ...rig.ledgerRel(APP_ID).split('/'))
      writeFileSync(ledger, 'not json at all')
      p.scriptRust(RUST_STEAMINSTALL_SHARED_REDIST, {
        status: 'none',
        depots: [],
        failed: [],
        skipped: []
      })
      await createSharedRedistInstaller().installSteamBridgeSharedRedists(
        rig.deps,
        APP_ID,
        rig.bottleSettings(APP_ID)
      )
      rig.finish()
      const rust = p.takeRecorded().rust
      expect(rust.map((r) => r.channel)).toEqual([
        RUST_STEAMINSTALL_SHARED_REDIST
      ])
      const backups = readdirSync(dirname(ledger)).filter((f) =>
        f.endsWith('.bak.json')
      )
      expect(backups).toHaveLength(1)
      expect(existsSync(ledger)).toBe(true)
      expect(rig.readLedgerBytes(APP_ID)).toContain('"settled"')
    })
  })

  it('fails the case loudly on an unscripted wine call', async () => {
    await withRig(async (p, rig) => {
      p.scriptRust(RUST_STEAMINSTALL_SHARED_REDIST, {
        status: 'ok',
        depots: [DEPOT],
        failed: [],
        skipped: []
      })
      // Nothing scripted: the TS swallows the rejection of its first wine call, the rig does not.
      await createSharedRedistInstaller().installSteamBridgeSharedRedists(
        rig.deps,
        APP_ID,
        rig.bottleSettings(APP_ID)
      )
      expect(() => rig.finish()).toThrow(/unscripted wine call: reg query/)
      const first = p
        .takeRecorded()
        .rust.find((r) => r.channel === WINE_RUN_COMMAND)
      expect(first?.reject).toMatch(/unscripted wine call/)
    })
  })

  it('fails the case on a scripted reply the TS never asked for', async () => {
    await withRig(async (p, rig) => {
      p.scriptRust(RUST_STEAMINSTALL_SHARED_REDIST, {
        status: 'none',
        depots: [],
        failed: [],
        skipped: []
      })
      rig.scriptWine(EXIT_OK)
      await createSharedRedistInstaller().installSteamBridgeSharedRedists(
        rig.deps,
        APP_ID,
        rig.bottleSettings(APP_ID)
      )
      expect(() => rig.finish()).toThrow(/never used/)
    })
  })

  it('seeds the known-fix opt-in as a real profile file the production reader finds', async () => {
    await withRig(async (p, rig) => {
      const seeded = rig.seedKnownFix(APP_ID, {
        steamSharedRedists: ['228990']
      })
      expect(Object.keys(seeded)).toEqual([
        `Library/Application Support/GameLib/fixes/local/${APP_ID}-steam.profile.json`
      ])
      p.scriptRust(RUST_STEAMINSTALL_SHARED_REDIST, {
        status: 'none',
        depots: [],
        failed: [],
        skipped: []
      })
      await createSharedRedistInstaller().installSteamBridgeSharedRedists(
        rig.deps,
        APP_ID,
        rig.bottleSettings(APP_ID)
      )
      rig.finish()
      const download = p
        .takeRecorded()
        .rust.find((r) => r.channel === RUST_STEAMINSTALL_SHARED_REDIST)
      expect(
        (download?.args[0] as { optInDepotIds: string[] }).optInDepotIds
      ).toEqual(['228990'])
    })
  })
  it('answers every wine call the queue has run out of from the default, recording each reply', async () => {
    await withRig(async (p, rig) => {
      p.scriptRust(RUST_STEAMINSTALL_SHARED_REDIST, {
        status: 'ok',
        depots: [DEPOT],
        failed: [],
        skipped: []
      })
      scriptSessionEnds(p, 2)
      // The first call is queued; every later one follows the rule.
      rig.scriptWine({ code: 1, stdout: 'queued' })
      rig.scriptWineDefault((command) =>
        command.commandParts?.[0] === 'reg' &&
        command.commandParts[1] === 'query'
          ? REG_ABSENT
          : EXIT_OK
      )
      await createSharedRedistInstaller().installSteamBridgeSharedRedists(
        rig.deps,
        APP_ID,
        rig.bottleSettings(APP_ID)
      )
      rig.finish()
      const wine = p
        .takeRecorded()
        .rust.filter((r) => r.channel === WINE_RUN_COMMAND)
      expect(wine).toHaveLength(7)
      expect(wine[0]?.reply).toEqual({ code: 1, stdout: 'queued' })
      expect(wine.slice(1).every((r) => r.reply !== undefined)).toBe(true)
    })
  })

  it('answers the ledger gate as a case asks (newer for every path), still unrecorded', async () => {
    await withRig(
      async (p, rig) => {
        p.scriptRust(RUST_STEAMINSTALL_SHARED_REDIST, {
          status: 'ok',
          depots: [DEPOT],
          failed: [],
          skipped: []
        })
        await createSharedRedistInstaller().installSteamBridgeSharedRedists(
          rig.deps,
          APP_ID,
          rig.bottleSettings(APP_ID)
        )
        rig.finish()
        // `newer` skips the whole pass: no download, no wine, no ledger.
        expect(p.takeRecorded().rust).toEqual([])
        expect(rig.readLedgerBytes(APP_ID)).toBeNull()
      },
      { gate: { answer: 'newer' } }
    )
  })

  it('reads the ledger of the bottle a case names, not only the per-game one', async () => {
    await withRig((p, rig) => {
      expect(rig.ledgerRel(APP_ID, 'GameLibSteamBridge')).toBe(
        'Library/Application Support/CrossOver/Bottles/GameLibSteamBridge/gamelib-shared-redists.json'
      )
      expect(rig.ledgerRel(APP_ID)).toContain(`GameLibSteamBridge-${APP_ID}/`)
      expect(rig.readLedgerBytes(APP_ID, 'GameLibSteamBridge')).toBeNull()
      const other = join(p.home, ...rig.ledgerRel(APP_ID, 'Other').split('/'))
      mkdirSync(dirname(other), { recursive: true })
      writeFileSync(other, '{}')
      expect(rig.readLedgerBytes(APP_ID, 'Other')).toBe('{}')
      expect(rig.readLedgerBytes(APP_ID)).toBeNull()
      return Promise.resolve()
    })
  })
})
