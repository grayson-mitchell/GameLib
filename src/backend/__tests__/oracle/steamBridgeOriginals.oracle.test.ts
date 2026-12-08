/**
 * The Steam bridge shim-originals oracle (Phase 95-05, D-14): the golden/originals family the Rust
 * `gamelib-steambridge` placement is held to for the `.gamelib-orig` backup and its fingerprints.
 *
 * Drives the real `shimOriginals.ts` on trees seeded in a per-game bridge bottle in a fake HOME, and
 * records each call with the tree manifest of the game folder after it (relative paths, sizes and the
 * sha1 of every `steam_api*.dll` and `*.gamelib-orig`), so the on-disk effect is pinned as well as the
 * answer:
 *  - `backupOriginalBeforeOverwrite`: a fresh original, a GameLib shim at the target (no backup), an
 *    identical, a differing and a shim-bytes backup already there (the copy overwrites them; only a
 *    symlink or a non-file backup, a backup path outside the bottle and an unreadable target refuse);
 *  - `collectOriginalFingerprints` and `backupFingerprintChanged` (unchanged, size, sha1, a new backup);
 *  - `isByteIdentical`, `isGameLibShimBytes` (each of the two marker signals, neither);
 *  - `probeOriginalBackup` and `restoreOriginalIfBackedUp` (restorable, missing, a symlink backup, a
 *    backup carrying shim bytes refused, a path outside the bottle refused; a restore keeps the backup);
 *  - `readVersionsOrEmpty` (strings present, none, an unreadable file).
 *
 * An error is recorded by its kind where the text carries the OS's own words (an unreadable target):
 * the Rust owner cannot reproduce a Node error message. The seed (`seed.config.tree`) carries the tree
 * spec, so the Rust replay rebuilds the same tree. `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from
 * the TS (write mode exists here, never from Rust); the default run recomputes and compares byte for
 * byte. Every case runs on a fresh fake HOME.
 */
import { join } from 'path'
import {
  backupFingerprintChanged,
  backupOriginalBeforeOverwrite,
  collectOriginalFingerprints,
  isByteIdentical,
  isGameLibShimBytes,
  probeOriginalBackup,
  readVersionsOrEmpty,
  restoreOriginalIfBackedUp
} from 'backend/storeManagers/steam/bridge/shimOriginals'
import {
  seedBridgeBottle,
  treeManifest
} from 'backend/testUtils/steamBridgeOracle/fixtureTrees'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  seedFiles,
  steamBridgeGoldenMode,
  syncManifest,
  withSteamBridgeOracleProfile,
  writeOrCompareGolden,
  type GoldenStep,
  type SteamBridgeOracleProfile
} from 'backend/testUtils/steamBridgeOracle/harness'
import {
  buildTree,
  type TreeEntry
} from 'backend/testUtils/steamBridgeOracle/treeSpec'

const FAMILY = 'originals'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor.
 */
const ORIGINALS_FLOOR = 36

/** A synthetic app id and folder name, never a real title. */
const APP_ID = '1000000'
const INSTALLDIR = 'SyntheticGame'

const ORIGINAL = 'MZ the game original steam_api64.dll bytes'
const OTHER_ORIGINAL = 'MZ a different game original, same family of file'
const SHIM = 'MZ\0\0GameLibSteamBridgeShim/2 fake shim bytes\0'

const API64 = 'steam_api64.dll'
const API = 'steam_api.dll'
const BACKUP64 = `${API64}.gamelib-orig`
const BACKUP = `${API}.gamelib-orig`

interface Ctx {
  p: SteamBridgeOracleProfile
  bottleDir: string
  gameDir: string
  abs(rel: string): string
  /** Records a step with the game folder's tree manifest after it. */
  step(op: string, input: unknown, result: unknown): void
}

interface OriginalsCase {
  id: string
  tree: TreeEntry[]
  run(ctx: Ctx): Promise<void> | void
}

const text = (path: string, content: string): TreeEntry => ({
  path,
  text: content
})

const outside = (path: string, content: string): TreeEntry => ({
  base: 'home',
  path,
  text: content
})

/** The result of a backup call, reduced to its kind where the error text is the OS's. */
const backupAnswer = (
  r: ReturnType<typeof backupOriginalBeforeOverwrite>
): unknown =>
  r.ok
    ? r
    : { ok: false, errorKind: r.error.includes('ENOENT') ? 'ENOENT' : r.error }

const CASES: OriginalsCase[] = [
  // ----- backupOriginalBeforeOverwrite -------------------------------------------------------
  {
    id: 'originals--backup-fresh-original',
    tree: [text(API64, ORIGINAL)],
    run: (c) => {
      const target = c.abs(API64)
      c.step(
        'backupOriginalBeforeOverwrite',
        { target },
        backupOriginalBeforeOverwrite(c.bottleDir, target, APP_ID)
      )
    }
  },
  {
    id: 'originals--backup-target-is-a-shim-keeps-no-backup',
    tree: [text(API64, SHIM)],
    run: (c) => {
      const target = c.abs(API64)
      c.step(
        'backupOriginalBeforeOverwrite',
        { target },
        backupOriginalBeforeOverwrite(c.bottleDir, target, APP_ID)
      )
    }
  },
  {
    id: 'originals--backup-existing-identical-backup',
    tree: [text(API64, ORIGINAL), text(BACKUP64, ORIGINAL)],
    run: (c) => {
      const target = c.abs(API64)
      c.step(
        'backupOriginalBeforeOverwrite',
        { target },
        backupOriginalBeforeOverwrite(c.bottleDir, target, APP_ID)
      )
    }
  },
  {
    id: 'originals--backup-existing-differing-backup-overwritten',
    tree: [text(API64, ORIGINAL), text(BACKUP64, OTHER_ORIGINAL)],
    run: (c) => {
      const target = c.abs(API64)
      c.step(
        'backupOriginalBeforeOverwrite',
        { target },
        backupOriginalBeforeOverwrite(c.bottleDir, target, APP_ID)
      )
    }
  },
  {
    id: 'originals--backup-existing-shim-bytes-backup-overwritten',
    tree: [text(API64, ORIGINAL), text(BACKUP64, SHIM)],
    run: (c) => {
      // The backup call does not look at the old backup's bytes: a non-shim target is copied over it.
      // (The probe and the restore are what refuse a backup carrying shim bytes, below.)
      const target = c.abs(API64)
      c.step(
        'backupOriginalBeforeOverwrite',
        { target },
        backupOriginalBeforeOverwrite(c.bottleDir, target, APP_ID)
      )
    }
  },
  {
    id: 'originals--backup-existing-symlink-backup-refused',
    tree: [
      text(API64, ORIGINAL),
      text('keep/real.bin', OTHER_ORIGINAL),
      { path: BACKUP64, symlink: 'keep/real.bin' }
    ],
    run: (c) => {
      const target = c.abs(API64)
      c.step(
        'backupOriginalBeforeOverwrite',
        { target },
        backupOriginalBeforeOverwrite(c.bottleDir, target, APP_ID)
      )
    }
  },
  {
    id: 'originals--backup-existing-folder-backup-refused',
    tree: [text(API64, ORIGINAL), { path: BACKUP64, dir: true }],
    run: (c) => {
      const target = c.abs(API64)
      c.step(
        'backupOriginalBeforeOverwrite',
        { target },
        backupOriginalBeforeOverwrite(c.bottleDir, target, APP_ID)
      )
    }
  },
  {
    id: 'originals--backup-path-outside-the-bottle-refused',
    tree: [outside(`outside/${API64}`, ORIGINAL)],
    run: (c) => {
      const target = join(c.p.home, 'outside', API64)
      c.step(
        'backupOriginalBeforeOverwrite',
        { target },
        backupOriginalBeforeOverwrite(c.bottleDir, target, APP_ID)
      )
    }
  },
  {
    id: 'originals--backup-unreadable-target-refused',
    tree: [],
    run: (c) => {
      const target = c.abs(API64)
      c.step(
        'backupOriginalBeforeOverwrite',
        { target },
        backupAnswer(backupOriginalBeforeOverwrite(c.bottleDir, target, APP_ID))
      )
    }
  },

  // ----- collectOriginalFingerprints ---------------------------------------------------------
  {
    id: 'originals--fingerprints-original-targets',
    tree: [text(API64, ORIGINAL), text(`bin/${API}`, OTHER_ORIGINAL)],
    run: (c) => {
      const targets = [c.abs(API64), c.abs(`bin/${API}`)]
      c.step(
        'collectOriginalFingerprints',
        { targets },
        collectOriginalFingerprints(c.bottleDir, targets)
      )
    }
  },
  {
    id: 'originals--fingerprints-shim-with-restorable-backup',
    tree: [text(API64, SHIM), text(BACKUP64, ORIGINAL)],
    run: (c) => {
      const targets = [c.abs(API64)]
      c.step(
        'collectOriginalFingerprints',
        { targets },
        collectOriginalFingerprints(c.bottleDir, targets)
      )
    }
  },
  {
    id: 'originals--fingerprints-shim-without-backup-omitted',
    tree: [text(API64, SHIM), text(`bin/${API}`, ORIGINAL)],
    run: (c) => {
      const targets = [c.abs(API64), c.abs(`bin/${API}`)]
      c.step(
        'collectOriginalFingerprints',
        { targets },
        collectOriginalFingerprints(c.bottleDir, targets)
      )
    }
  },
  {
    id: 'originals--fingerprints-shim-with-shim-bytes-backup-omitted',
    tree: [text(API64, SHIM), text(BACKUP64, SHIM)],
    run: (c) => {
      const targets = [c.abs(API64)]
      c.step(
        'collectOriginalFingerprints',
        { targets },
        collectOriginalFingerprints(c.bottleDir, targets)
      )
    }
  },
  {
    id: 'originals--fingerprints-nothing-readable',
    tree: [],
    run: (c) => {
      const targets = [c.abs(API64), c.abs(`bin/${API}`)]
      c.step(
        'collectOriginalFingerprints',
        { targets },
        collectOriginalFingerprints(c.bottleDir, targets)
      )
      c.step(
        'collectOriginalFingerprints',
        { targets: [] },
        collectOriginalFingerprints(c.bottleDir, [])
      )
    }
  },
  {
    id: 'originals--fingerprints-outside-the-bottle-omitted',
    tree: [outside(`outside/${API64}`, ORIGINAL), text(API64, ORIGINAL)],
    run: (c) => {
      const targets = [join(c.p.home, 'outside', API64), c.abs(API64)]
      c.step(
        'collectOriginalFingerprints',
        { targets },
        collectOriginalFingerprints(c.bottleDir, targets)
      )
    }
  },

  // ----- backupFingerprintChanged ------------------------------------------------------------
  {
    id: 'originals--fingerprint-changed-unchanged',
    tree: [text(API64, SHIM), text(BACKUP64, ORIGINAL)],
    run: (c) => {
      const shimPaths = [c.abs(API64)]
      const persisted = collectOriginalFingerprints(c.bottleDir, shimPaths)
      c.step(
        'backupFingerprintChanged',
        { shimPaths, persisted },
        backupFingerprintChanged(APP_ID, c.bottleDir, shimPaths, persisted)
      )
    }
  },
  {
    id: 'originals--fingerprint-changed-size',
    tree: [text(API64, SHIM), text(BACKUP64, ORIGINAL)],
    run: (c) => {
      const shimPaths = [c.abs(API64)]
      const persisted = collectOriginalFingerprints(c.bottleDir, shimPaths)
      const key = Object.keys(persisted ?? {})[0] ?? ''
      const stale = { [key]: { ...persisted?.[key], size: 1 } } as NonNullable<
        typeof persisted
      >
      c.step(
        'backupFingerprintChanged',
        { shimPaths, persisted: stale },
        backupFingerprintChanged(APP_ID, c.bottleDir, shimPaths, stale)
      )
    }
  },
  {
    id: 'originals--fingerprint-changed-sha1-same-size',
    tree: [text(API64, SHIM), text(BACKUP64, ORIGINAL)],
    run: (c) => {
      const shimPaths = [c.abs(API64)]
      const persisted = collectOriginalFingerprints(c.bottleDir, shimPaths)
      const key = Object.keys(persisted ?? {})[0] ?? ''
      const stale = {
        [key]: { ...persisted?.[key], sha1: '0'.repeat(40) }
      } as NonNullable<typeof persisted>
      c.step(
        'backupFingerprintChanged',
        { shimPaths, persisted: stale },
        backupFingerprintChanged(APP_ID, c.bottleDir, shimPaths, stale)
      )
    }
  },
  {
    id: 'originals--fingerprint-changed-new-backup',
    tree: [text(API64, SHIM), text(BACKUP64, ORIGINAL)],
    run: (c) => {
      const shimPaths = [c.abs(API64)]
      c.step(
        'backupFingerprintChanged',
        { shimPaths, persisted: null },
        backupFingerprintChanged(APP_ID, c.bottleDir, shimPaths, undefined)
      )
      c.step(
        'backupFingerprintChanged',
        { shimPaths, persisted: {} },
        backupFingerprintChanged(APP_ID, c.bottleDir, shimPaths, {})
      )
    }
  },
  {
    id: 'originals--fingerprint-changed-no-restorable-backup',
    tree: [
      text(API64, SHIM),
      text(`bin/${API}`, ORIGINAL),
      text(`bin/${BACKUP}`, SHIM)
    ],
    run: (c) => {
      // No `.gamelib-orig`, and one carrying shim bytes: neither is restorable, so neither is compared.
      const shimPaths = [c.abs(API64), c.abs(`bin/${API}`)]
      c.step(
        'backupFingerprintChanged',
        { shimPaths, persisted: null },
        backupFingerprintChanged(APP_ID, c.bottleDir, shimPaths, undefined)
      )
    }
  },
  {
    id: 'originals--fingerprint-changed-second-target',
    tree: [
      text(API64, SHIM),
      text(BACKUP64, ORIGINAL),
      text(`bin/${API}`, SHIM),
      text(`bin/${BACKUP}`, OTHER_ORIGINAL)
    ],
    run: (c) => {
      const shimPaths = [c.abs(API64), c.abs(`bin/${API}`)]
      const persisted = collectOriginalFingerprints(c.bottleDir, shimPaths)
      const stale = Object.fromEntries(
        Object.entries(persisted ?? {}).map(([k, v]) => [
          k,
          k.endsWith(`bin/${API}`) ? { ...v, sha1: '1'.repeat(40) } : v
        ])
      ) as NonNullable<typeof persisted>
      c.step(
        'backupFingerprintChanged',
        { shimPaths, persisted: stale },
        backupFingerprintChanged(APP_ID, c.bottleDir, shimPaths, stale)
      )
    }
  },

  // ----- isByteIdentical ---------------------------------------------------------------------
  {
    id: 'originals--byte-identity',
    tree: [
      text('a.bin', ORIGINAL),
      text('b.bin', ORIGINAL),
      text('c.bin', OTHER_ORIGINAL),
      text('d.bin', `${ORIGINAL.slice(0, -1)}X`),
      text('empty-1.bin', ''),
      text('empty-2.bin', '')
    ],
    run: (c) => {
      for (const [name, a, b] of [
        ['same bytes', 'a.bin', 'b.bin'],
        ['a file with itself', 'a.bin', 'a.bin'],
        ['different size', 'a.bin', 'c.bin'],
        ['same size, one byte apart', 'a.bin', 'd.bin'],
        ['two empty files', 'empty-1.bin', 'empty-2.bin'],
        ['the second is missing', 'a.bin', 'missing.bin'],
        ['both missing', 'missing.bin', 'also-missing.bin']
      ] as const) {
        c.step(
          'isByteIdentical',
          { name, a, b },
          isByteIdentical(c.abs(a), c.abs(b))
        )
      }
    }
  },

  // ----- isGameLibShimBytes ------------------------------------------------------------------
  {
    id: 'originals--shim-bytes-marker-signals',
    tree: [],
    run: (c) => {
      for (const [name, latin1] of [
        ['the marker string', 'MZ GameLibSteamBridgeShim'],
        ['the marker with a version suffix', 'MZ GameLibSteamBridgeShim/2'],
        ['the loopback address only', 'MZ connect 127.0.0.1 port'],
        ['both signals', 'GameLibSteamBridgeShim 127.0.0.1'],
        ['neither signal', 'MZ a game original with no marker'],
        ['a near miss of the loopback address', 'MZ 127.0.0.2 and 127,0,0,1'],
        ['a near miss of the marker', 'MZ gamelibsteambridgeshim'],
        ['the marker as UTF-16 only', '\0G\0a\0m\0e\0L\0i\0b\0S\0t\0e\0a\0m'],
        ['empty bytes', '']
      ] as const) {
        c.step(
          'isGameLibShimBytes',
          { name, latin1 },
          isGameLibShimBytes(Buffer.from(latin1, 'latin1'))
        )
      }
    }
  },

  // ----- probeOriginalBackup -----------------------------------------------------------------
  {
    id: 'originals--probe-restorable',
    tree: [text(API64, SHIM), text(BACKUP64, ORIGINAL)],
    run: (c) => {
      const target = c.abs(API64)
      c.step(
        'probeOriginalBackup',
        { target },
        probeOriginalBackup(c.bottleDir, target)
      )
    }
  },
  {
    id: 'originals--probe-no-backup',
    tree: [text(API64, SHIM)],
    run: (c) => {
      const target = c.abs(API64)
      c.step(
        'probeOriginalBackup',
        { target },
        probeOriginalBackup(c.bottleDir, target)
      )
    }
  },
  {
    id: 'originals--probe-shim-bytes-backup-refused',
    tree: [text(API64, SHIM), text(BACKUP64, SHIM)],
    run: (c) => {
      const target = c.abs(API64)
      c.step(
        'probeOriginalBackup',
        { target },
        probeOriginalBackup(c.bottleDir, target)
      )
    }
  },
  {
    id: 'originals--probe-symlink-backup-is-no-backup',
    tree: [
      text(API64, SHIM),
      text('keep/real.bin', ORIGINAL),
      { path: BACKUP64, symlink: 'keep/real.bin' }
    ],
    run: (c) => {
      const target = c.abs(API64)
      c.step(
        'probeOriginalBackup',
        { target },
        probeOriginalBackup(c.bottleDir, target)
      )
    }
  },
  {
    id: 'originals--probe-outside-the-bottle-refused',
    tree: [
      outside(`outside/${API64}`, SHIM),
      outside(`outside/${BACKUP64}`, ORIGINAL)
    ],
    run: (c) => {
      const target = join(c.p.home, 'outside', API64)
      c.step(
        'probeOriginalBackup',
        { target },
        probeOriginalBackup(c.bottleDir, target)
      )
    }
  },

  // ----- restoreOriginalIfBackedUp -----------------------------------------------------------
  {
    id: 'originals--restore-restores-and-keeps-the-backup',
    tree: [text(API64, SHIM), text(BACKUP64, ORIGINAL)],
    run: (c) => {
      const target = c.abs(API64)
      c.step(
        'restoreOriginalIfBackedUp',
        { target },
        restoreOriginalIfBackedUp(c.bottleDir, target, APP_ID)
      )
    }
  },
  {
    id: 'originals--restore-no-backup-is-a-no-op',
    tree: [text(API64, SHIM)],
    run: (c) => {
      const target = c.abs(API64)
      c.step(
        'restoreOriginalIfBackedUp',
        { target },
        restoreOriginalIfBackedUp(c.bottleDir, target, APP_ID)
      )
    }
  },
  {
    id: 'originals--restore-shim-bytes-backup-refused',
    tree: [text(API64, SHIM), text(BACKUP64, SHIM)],
    run: (c) => {
      const target = c.abs(API64)
      c.step(
        'restoreOriginalIfBackedUp',
        { target },
        restoreOriginalIfBackedUp(c.bottleDir, target, APP_ID)
      )
    }
  },
  {
    id: 'originals--restore-symlink-backup-is-no-backup',
    tree: [
      text(API64, SHIM),
      text('keep/real.bin', ORIGINAL),
      { path: BACKUP64, symlink: 'keep/real.bin' }
    ],
    run: (c) => {
      const target = c.abs(API64)
      c.step(
        'restoreOriginalIfBackedUp',
        { target },
        restoreOriginalIfBackedUp(c.bottleDir, target, APP_ID)
      )
    }
  },
  {
    id: 'originals--restore-outside-the-bottle-refused',
    tree: [
      outside(`outside/${API64}`, SHIM),
      outside(`outside/${BACKUP64}`, ORIGINAL)
    ],
    run: (c) => {
      const target = join(c.p.home, 'outside', API64)
      c.step(
        'restoreOriginalIfBackedUp',
        { target },
        restoreOriginalIfBackedUp(c.bottleDir, target, APP_ID)
      )
    }
  },

  // ----- readVersionsOrEmpty -----------------------------------------------------------------
  {
    id: 'originals--versions-original-present',
    tree: [
      text(
        API64,
        'MZ\0SteamUser016\0STEAMAPPS_INTERFACE_VERSION004\0SteamFriends011\0SteamUser016\0'
      )
    ],
    run: async (c) => {
      const path = c.abs(API64)
      c.step(
        'readVersionsOrEmpty',
        { path },
        await readVersionsOrEmpty(path, APP_ID)
      )
    }
  },
  {
    id: 'originals--versions-none-in-the-file',
    tree: [text(API64, 'MZ no interface version strings here')],
    run: async (c) => {
      const path = c.abs(API64)
      c.step(
        'readVersionsOrEmpty',
        { path },
        await readVersionsOrEmpty(path, APP_ID)
      )
    }
  },
  {
    id: 'originals--versions-unreadable-file',
    tree: [],
    run: async (c) => {
      const path = c.abs(API64)
      c.step(
        'readVersionsOrEmpty',
        { path },
        await readVersionsOrEmpty(path, APP_ID)
      )
    }
  }
]

const CASE_IDS = CASES.map((c) => c.id)

// ---------------------------------------------------------------------------------------------
// The runner
// ---------------------------------------------------------------------------------------------

async function runCase(def: OriginalsCase): Promise<void> {
  await withSteamBridgeOracleProfile(async (p) => {
    const bottle = seedBridgeBottle(p.home, APP_ID, { installdir: INSTALLDIR })
    buildTree(p.home, bottle.gameDir, def.tree)
    // The seeded tree is the baseline the first step's `files.created` diffs against.
    seedFiles(p, {})

    const steps: GoldenStep[] = []
    const ctx: Ctx = {
      p,
      bottleDir: bottle.bottleDir,
      gameDir: bottle.gameDir,
      abs: (rel) => join(bottle.gameDir, ...rel.split('/')),
      step: (op, input, result) => {
        steps.push({
          ...recordStep(p, op, input, result),
          tree: treeManifest(bottle.gameDir)
        })
      }
    }
    await def.run(ctx)

    writeOrCompareGolden(
      FAMILY,
      def.id,
      goldenCase(p, {
        family: FAMILY,
        case: def.id,
        tag: 'none',
        seed: {
          config: { appId: APP_ID, installdir: INSTALLDIR, tree: def.tree }
        },
        steps
      }),
      MODE
    )
  })
}

describe('steam bridge oracle: originals', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await runCase(def)
  })

  it('records the case where a backup carrying shim bytes is refused', () => {
    for (const id of [
      'originals--probe-shim-bytes-backup-refused',
      'originals--restore-shim-bytes-backup-refused'
    ]) {
      expect(CASE_IDS).toContain(id)
    }
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, ORIGINALS_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, ORIGINALS_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, ORIGINALS_FLOOR)
  })
})
