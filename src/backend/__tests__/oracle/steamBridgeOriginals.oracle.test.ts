/**
 * The Steam bridge shim-originals oracle (Phase 95-05, D-14): the golden/originals family the Rust
 * `gamelib-steambridge` placement is held to for the `.gamelib-orig` backup and its fingerprints.
 *
 * Drives the real `shimOriginals.ts` on trees seeded in a per-game bridge bottle in a fake HOME, and
 * records each call with the tree manifest of the game folder after it (relative paths, sizes and the
 * sha1 of every `steam_api*.dll` and `*.gamelib-orig`), so the on-disk effect is pinned as well as the
 * answer. The two exports that survive in TypeScript are driven:
 *  - `isGameLibShimBytes` (each of the two marker signals, neither);
 *  - `probeOriginalBackup` (restorable, missing, a symlink backup, a backup carrying shim bytes
 *    refused, a path outside the bottle refused).
 *
 * RETIRED (95-14): the backup writer, the fingerprints, the byte identity, the restore and the
 * interface-version read (`backupOriginalBeforeOverwrite`, `collectOriginalFingerprints`,
 * `backupFingerprintChanged`, `isByteIdentical`, `restoreOriginalIfBackedUp`, `readVersionsOrEmpty`)
 * are `gamelib-steambridge`'s now, so the TS run of their 30 cases is retired through `retiredCases`.
 * Their goldens stay committed, counted in the manifest and replayed by the Rust originals tests.
 *
 * An error is recorded by its kind where the text carries the OS's own words (an unreadable target):
 * the Rust owner cannot reproduce a Node error message. The seed (`seed.config.tree`) carries the tree
 * spec, so the Rust replay rebuilds the same tree. `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from
 * the TS (write mode exists here, never from Rust); the default run recomputes and compares byte for
 * byte. Every case runs on a fresh fake HOME.
 */
import { join } from 'path'
import {
  isGameLibShimBytes,
  probeOriginalBackup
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
  retiredCases,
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
const SHIM = 'MZ\0\0GameLibSteamBridgeShim/2 fake shim bytes\0'

const API64 = 'steam_api64.dll'
const BACKUP64 = `${API64}.gamelib-orig`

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

const CASES: OriginalsCase[] = [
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
  }
]

/**
 * The cases whose TypeScript was deleted in 95-14: the backup writer, the fingerprints, the byte
 * identity, the restore and the interface-version read are Rust's now (`gamelib-steambridge`). The
 * goldens stay committed and counted; the Rust originals tests replay them. `retiredCases` asserts each
 * golden file is still there.
 */
const RETIRED_CASE_IDS = retiredCases(
  FAMILY,
  [
    'originals--backup-fresh-original',
    'originals--backup-target-is-a-shim-keeps-no-backup',
    'originals--backup-existing-identical-backup',
    'originals--backup-existing-differing-backup-overwritten',
    'originals--backup-existing-shim-bytes-backup-overwritten',
    'originals--backup-existing-symlink-backup-refused',
    'originals--backup-existing-folder-backup-refused',
    'originals--backup-path-outside-the-bottle-refused',
    'originals--backup-unreadable-target-refused',
    'originals--fingerprints-original-targets',
    'originals--fingerprints-shim-with-restorable-backup',
    'originals--fingerprints-shim-without-backup-omitted',
    'originals--fingerprints-shim-with-shim-bytes-backup-omitted',
    'originals--fingerprints-nothing-readable',
    'originals--fingerprints-outside-the-bottle-omitted',
    'originals--fingerprint-changed-unchanged',
    'originals--fingerprint-changed-size',
    'originals--fingerprint-changed-sha1-same-size',
    'originals--fingerprint-changed-new-backup',
    'originals--fingerprint-changed-no-restorable-backup',
    'originals--fingerprint-changed-second-target',
    'originals--byte-identity',
    'originals--restore-restores-and-keeps-the-backup',
    'originals--restore-no-backup-is-a-no-op',
    'originals--restore-shim-bytes-backup-refused',
    'originals--restore-symlink-backup-is-no-backup',
    'originals--restore-outside-the-bottle-refused',
    'originals--versions-original-present',
    'originals--versions-none-in-the-file',
    'originals--versions-unreadable-file'
  ],
  MODE
)

/** Every case the manifest counts: the ones still driven here and the retired ones. */
const CASE_IDS = [...CASES.map((c) => c.id), ...RETIRED_CASE_IDS].sort()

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
