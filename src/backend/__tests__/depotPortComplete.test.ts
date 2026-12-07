/**
 * Phase 73 D-15 deletion gate: Steam depot downloads run only in Rust
 * (crates/gamelib-depot, driven by gamelib-steaminstall since 90.1; depotRust/ is deleted). Fails if a deleted TS
 * pipeline module, the decompress worker, the lzma-native packaging or the
 * retired GAMELIB_DEPOT_PIPELINE flag comes back -- and, just as loudly, if the
 * two codec packages steam-user still requires at import go missing.
 */
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync } from 'fs'
import { tmpdir } from 'os'
import { join, relative } from 'path'

const ROOT = join(__dirname, '..', '..', '..')
const STEAM = 'src/backend/storeManagers/steam'

const DELETED = [
  // 73-20: the TS depot pipeline and its decompress worker.
  `${STEAM}/depot/chunkDecode.ts`,
  `${STEAM}/depot/crypto.ts`,
  `${STEAM}/depot/decompress.ts`,
  `${STEAM}/depot/decompressPool.ts`,
  `${STEAM}/depot/decompressPoolSelfTest.ts`,
  `${STEAM}/depot/decompressWorker.ts`,
  `${STEAM}/depot/download.ts`,
  `${STEAM}/depot/downloadFiles.ts`,
  `${STEAM}/depot/fileAttributes.ts`,
  // finalize.ts and manifest.ts survived as finalizeAcf.ts / appManifest.ts;
  // both were deleted in Phase 75 (plan 33).
  `${STEAM}/depot/finalize.ts`,
  `${STEAM}/depot/manifest.ts`,
  `${STEAM}/depot/finalizeAcf.ts`,
  `${STEAM}/depot/appManifest.ts`,
  `${STEAM}/__tests__/manifest.test.ts`,
  `${STEAM}/depot/flagsCensus.ts`,
  `${STEAM}/depot/hostHealth.ts`,
  `${STEAM}/depot/inflightLimiter.ts`,
  `${STEAM}/depot/machO.ts`,
  `${STEAM}/depot/pathCollisions.ts`,
  `${STEAM}/depot/reconcile.ts`,
  `${STEAM}/depot/stallTracker.ts`,
  `${STEAM}/depot/lzmaLoader.ts`,
  `${STEAM}/depot/lzmaLoaderCore.ts`,
  `${STEAM}/depot/lzmaNativeBinding.ts`,
  `${STEAM}/__tests__/decompressPool.test.ts`,
  `${STEAM}/__tests__/decompressWorkerRealBuild.test.ts`,
  `${STEAM}/__tests__/depotPrimitives.test.ts`,
  `${STEAM}/__tests__/fileAttributes.test.ts`,
  `${STEAM}/__tests__/fixtures/decompressWorkerRealBuildChild.js`,
  `${STEAM}/__tests__/fixtures/poolTestWorker.js`,
  `${STEAM}/__tests__/flagsCensus.test.ts`,
  `${STEAM}/__tests__/hostHealth.test.ts`,
  `${STEAM}/__tests__/inflightLimiter.test.ts`,
  `${STEAM}/__tests__/pathCollisions.test.ts`,
  `${STEAM}/__tests__/reconcile.test.ts`,
  `${STEAM}/__tests__/lzmaNativeBinding.test.ts`,
  `${STEAM}/__tests__/lzmaNativeSeaRealBuild.test.ts`,
  'meta/buildDecompressWorkerDev.ts',
  // 73-19: the env-only pipeline flag and the TS golden oracle.
  `${STEAM}/depotRust/pipelineFlag.ts`,
  `${STEAM}/depotRust/__tests__/depotPipelineFlag.test.ts`,
  `${STEAM}/__tests__/depotGoldenOracle.ts`,
  `${STEAM}/__tests__/depotGolden.test.ts`,
  // 73-21: lzma-native's typedef, its build-time helper test and the
  // generated resolved-paths file.
  'src/common/typedefs/lzma-native.d.ts',
  'meta/__tests__/esbuildWorkerBundleShared.test.ts',
  `${STEAM}/depot/lzmaNativeResolvedPaths.generated.cjs`,
  // 90.1-26 (D-08): the rest of the TS depot orchestration; selection, appinfo ordering,
  // content-server discovery and the job driver are Rust's (gamelib-steaminstall).
  `${STEAM}/depot`,
  `${STEAM}/depotRust`,
  // 2026-12-04 (Phase 90.1, 90.1-26/27): the three files this gate KEPT until 90.1 are named here
  // too, moved from KEPT: selection, appinfo ordering and content-server discovery run in
  // gamelib-steaminstall, and steamInstallPortComplete.test.ts pins the rest of 90.1's deletions.
  `${STEAM}/depot/select.ts`,
  `${STEAM}/depot/appinfoOrder.ts`,
  `${STEAM}/depot/contentServers.ts`
]

const FORBIDDEN = [
  'lzma-native',
  'GAMELIB_DECOMPRESS_POOL_SIZE',
  'NATIVE_LZMA_REQUIRED_TRIPLES',
  'runDecompressPoolSelfTest',
  'GAMELIB_DEPOT_PIPELINE',
  'loadContentManifestParser',
  'getRawManifest'
]

// What must stay. The TS selection, appinfo ordering and content-server discovery were kept here
// until 90.1-26 deleted `depot/` whole (they moved to DELETED above).
const KEPT = ['src-tauri/crates/gamelib-depot/tests/fixtures/expected.json']

// This file names every forbidden symbol by design.
const SELF = join(__dirname, 'depotPortComplete.test.ts')

/** Floor on files scanned (D-05): the original `>= 500`. Never lower. */
const SCANNED_FILES_FLOOR = 500

function walk(dir: string, out: string[]): void {
  for (const e of readdirSync(dir, { withFileTypes: true })) {
    if (e.name === 'node_modules' || e.name === '__tests__') continue
    const full = join(dir, e.name)
    if (e.isDirectory()) walk(full, out)
    else if (/\.(ts|tsx|cjs|js)$/.test(e.name)) out.push(full)
  }
}

const stripComments = (src: string): string =>
  src
    .replace(/\/\*[\s\S]*?\*\//g, '')
    .split('\n')
    .filter((l) => !/^\s*\/\//.test(l))
    .join('\n')

interface PackageJson {
  dependencies?: Record<string, string>
  devDependencies?: Record<string, string>
}

describe('depot port complete (Phase 73 D-15)', () => {
  const files: string[] = []
  walk(join(ROOT, 'src'), files)
  walk(join(ROOT, 'meta'), files)
  const scanned = files.filter((f) => f !== SELF)

  it.each(DELETED)('%s stays deleted', (p) => {
    expect(existsSync(join(ROOT, p))).toBe(false)
  })

  it('no forbidden depot-pipeline or lzma-native symbol remains (comments stripped)', () => {
    const hits: string[] = []
    for (const f of scanned) {
      const src = stripComments(readFileSync(f, 'utf8'))
      for (const needle of FORBIDDEN) {
        if (src.includes(needle)) hits.push(`${relative(ROOT, f)}: ${needle}`)
      }
    }
    expect(hits).toEqual([])
  })

  it('the scan can fail: a forbidden symbol in code is caught, the same symbol in a comment is not', () => {
    const code = "const x = require('lzma-native')"
    const comment = '// lzma-native was removed in 73-21\n/* lzma-native */'
    expect(stripComments(code).includes('lzma-native')).toBe(true)
    expect(stripComments(comment).includes('lzma-native')).toBe(false)
  })

  it.each(KEPT)('%s is kept', (p) => {
    expect(existsSync(join(ROOT, p))).toBe(true)
  })

  it('package.json drops lzma, zstddec and lzma-native, and the patches are gone', () => {
    const pkg = JSON.parse(
      readFileSync(join(ROOT, 'package.json'), 'utf8')
    ) as PackageJson
    const deps = { ...pkg.dependencies, ...pkg.devDependencies }
    for (const name of ['lzma', 'zstddec', 'lzma-native']) {
      expect(deps).not.toHaveProperty(name)
    }
    const workspace = readFileSync(join(ROOT, 'pnpm-workspace.yaml'), 'utf8')
    expect(workspace).not.toMatch(/lzma|steam-user/)
    expect(existsSync(join(ROOT, 'patches/lzma.patch'))).toBe(false)
    expect(existsSync(join(ROOT, 'patches/steam-user.patch'))).toBe(false)
  })

  it('anti-vacuity: the walk scanned a real tree', () => {
    assertAtOrAboveFloor(
      'depotPortComplete files',
      scanned.length,
      SCANNED_FILES_FLOOR
    )
    expect(scanned.length).toBeGreaterThanOrEqual(500)
  })

  it('empty-input (D-05): an empty directory walks no files and fails the scan floor', () => {
    const dir = mkdtempSync(join(tmpdir(), 'port-complete-'))
    try {
      const found: string[] = []
      walk(dir, found)
      expect(found).toHaveLength(0)
      expect(() =>
        assertAtOrAboveFloor(
          'depotPortComplete files',
          found.length,
          SCANNED_FILES_FLOOR
        )
      ).toThrow(/depotPortComplete files/)
    } finally {
      rmSync(dir, { recursive: true, force: true })
    }
  })
})
