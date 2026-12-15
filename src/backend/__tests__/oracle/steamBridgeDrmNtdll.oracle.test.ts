/**
 * The DRM mode's ntdll patch oracle (Phase 97.1-01, D-07, D-08): the `drm_ntdll` golden family the Rust
 * `clone::ntdll_patch::apply_ntdll_patch` and `clone::patch_table::find_ntdll_patch_row` are held to (record before port,
 * 95 D-03). It drives the real `applyNtdllPatch` (`bridge/drm/ntdllPatch.ts`) over a synthetic x64 PE image and the real
 * `findNtdllPatchRow` / `supportedCrossoverBuilds` (`bridge/drm/ntdllPatchTable.ts`).
 *
 * Pure bytes in, bytes out: no rig, no spawn, no wine, no CrossOver (T-97.1-02). The installed CrossOver's own ntdll is
 * never an input here: the Rust `tests/real_crossover.rs` is the one read-only arm that opens it.
 *
 * A step records `{ op, input, result }`:
 * - `apply_ntdll_patch`: `input` is `{ clean, payload, row }`, the two buffers as base64 and the row under its TypeScript
 *   field names; `result` is `{ ok: true, sha256, bytes }` (bytes as base64) or `{ ok: false, reason }`, exactly what
 *   `applyNtdllPatch` answered;
 * - `find_ntdll_patch_row`: `input` is `{ build, cleanSha256 }`, `result` is the row or `null`;
 * - `supported_crossover_builds`: `input` is `{}`, `result` is the sorted list.
 *
 * Every row the patch cases carry is derived in this file from the synthetic image (its size and hashes), never typed
 * by hand; the allowlist cases read the pinned row from `NTDLL_PATCH_ROWS`.
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TypeScript (write mode exists here, never from Rust); the
 * default run recomputes and compares byte for byte.
 */
import { createHash } from 'crypto'
import { applyNtdllPatch } from 'backend/storeManagers/steam/bridge/drm/ntdllPatch'
import {
  findNtdllPatchRow,
  NTDLL_PATCH_ROWS,
  supportedCrossoverBuilds,
  type NtdllPatchRow
} from 'backend/storeManagers/steam/bridge/drm/ntdllPatchTable'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  steamBridgeGoldenMode,
  syncManifest,
  withSteamBridgeOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type GoldenStep,
  type SteamBridgeOracleProfile
} from 'backend/testUtils/steamBridgeOracle/harness'

const FAMILY = 'drm_ntdll'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is the
 * floor.
 */
const DRM_NTDLL_FLOOR = 24

const ID = (name: string): string => `${FAMILY}--${name}`

const sha = (b: Buffer): string => createHash('sha256').update(b).digest('hex')
const b64 = (b: Buffer): string => b.toString('base64')

// The synthetic PE: the layout `ntdllPatch.test.ts` builds. 0x600 + 0x37 bytes, deliberately not 0x200-aligned.
const HOOK_RVA = 0x1010
const HOOK_OFF = 0x410
const STOLEN = '4883bc24f000000000'
const PE = 0x80
const OPT = PE + 24
const TBL = OPT + 0xf0
const NSECT = 11

function makePe(): Buffer {
  const b = Buffer.alloc(0x637)
  b.write('MZ', 0)
  b.writeUInt32LE(PE, 0x3c)
  b.writeUInt32LE(0x4550, PE)
  b.writeUInt16LE(NSECT, PE + 6)
  b.writeUInt16LE(0xf0, PE + 20)
  b.writeUInt16LE(0x20b, OPT)
  b.writeUInt32LE(0x200, OPT + 36)
  b.writeUInt32LE(0xae000, OPT + 56)
  b.writeUInt32LE(0x400, OPT + 60)
  b.writeUInt32LE(0xa95b4, OPT + 64)
  // section 0 covers the hook RVA with raw data; the rest are bss-like
  const s0 = TBL
  b.write('.text', s0)
  b.writeUInt32LE(0x1000, s0 + 8)
  b.writeUInt32LE(0x1000, s0 + 12)
  b.writeUInt32LE(0x200, s0 + 16)
  b.writeUInt32LE(0x400, s0 + 20)
  for (let i = 1; i < NSECT; i++) {
    const en = TBL + i * 40
    b.write('.s' + i, en)
    b.writeUInt32LE(0x1000, en + 8)
    b.writeUInt32LE(0x1000 + i * 0x1000, en + 12)
  }
  Buffer.from(STOLEN, 'hex').copy(b, HOOK_OFF)
  return b
}

const PAYLOAD = Buffer.from('synthetic-detour-payload')

/** A row for `clean`: its size and hash are the image's own, the patched hash is whatever the case names. */
function makeRow(clean: Buffer, patchedSha256: string): NtdllPatchRow {
  return {
    crossoverBuild: '0.0.0',
    cleanSize: clean.length,
    cleanSha256: sha(clean),
    hookRva: HOOK_RVA,
    stolenBytes: STOLEN,
    sectionName: '.npdet',
    sectionRva: 0xae000,
    sectionVirtualSize: 0x1000,
    sectionRawSize: 0x1000,
    sectionCharacteristics: 0x60000020,
    payloadSha256: sha(PAYLOAD),
    patchedSha256
  }
}

/**
 * The sha256 of the patched synthetic image, pinned from a first run of the applier over `makePe()` and `PAYLOAD` (the
 * same constant `ntdllPatch.test.ts` carries, `SYNTH_PATCHED_SHA`). The recorded `apply_ntdll_patch` result proves it
 * still holds: if the applier changed, the case would record a refusal on the patched hash instead.
 */
const SYNTH_PATCHED_SHA =
  'fb011347bf0b9d75385623a540fdb598a35bfd2c7f09512652612676370a34ad'

interface Ctx {
  /** Records one `apply_ntdll_patch` step: the real applier's answer over the three inputs. */
  patch(clean: Buffer, payload: Buffer, row: NtdllPatchRow): void
  find(build: string, cleanSha256: string): void
  supported(): void
}

interface NtdllCase {
  id: string
  run(ctx: Ctx): void
}

/** The pinned row the allowlist cases read, from the table itself (never typed here). */
const PINNED = NTDLL_PATCH_ROWS['26.3.0.39832']
if (PINNED === undefined) throw new Error('the pinned ntdll row is missing')

/** A refusal case: the synthetic image after `mutate`, a row for the mutated image, then `tweak` on the row. */
function refusal(
  name: string,
  mutate: (b: Buffer) => Buffer,
  tweak: (row: NtdllPatchRow) => NtdllPatchRow = (row) => row
): NtdllCase {
  return {
    id: ID(name),
    run: (c) => {
      const clean = mutate(makePe())
      c.patch(clean, PAYLOAD, tweak(makeRow(clean, SYNTH_PATCHED_SHA)))
    }
  }
}

const same = (b: Buffer): Buffer => b

const CASES: NtdllCase[] = [
  {
    id: ID('synthetic-patch-applies'),
    run: (c) => {
      const clean = makePe()
      c.patch(clean, PAYLOAD, makeRow(clean, SYNTH_PATCHED_SHA))
    }
  },

  // ----- applyNtdllPatch refusals, in the applier's own check order ----------------------------
  refusal('refuse-clean-size-differs', same, (row) => ({
    ...row,
    cleanSize: row.cleanSize + 1
  })),
  refusal('refuse-clean-sha-differs', same, (row) => ({
    ...row,
    cleanSha256: 'aa'.repeat(32)
  })),
  {
    id: ID('refuse-payload-sha-differs'),
    run: (c) => {
      const clean = makePe()
      c.patch(clean, Buffer.from('other'), makeRow(clean, SYNTH_PATCHED_SHA))
    }
  },
  {
    id: ID('refuse-payload-longer-than-the-section'),
    run: (c) => {
      const clean = makePe()
      const big = Buffer.alloc(0x1001, 1)
      c.patch(clean, big, {
        ...makeRow(clean, SYNTH_PATCHED_SHA),
        payloadSha256: sha(big)
      })
    }
  },
  refusal('refuse-too-short-for-a-dos-header', () => Buffer.alloc(0x20)),
  refusal('refuse-e-lfanew-past-the-end', (b) => {
    b.writeUInt32LE(0x7fffffff, 0x3c)
    return b
  }),
  refusal('refuse-missing-pe-signature', (b) => {
    b.writeUInt32LE(0x4551, PE)
    return b
  }),
  refusal('refuse-headers-extend-past-the-end', (b) => {
    b.writeUInt16LE(0xffff, PE + 6)
    return b
  }),
  refusal('refuse-file-alignment-is-zero', (b) => {
    b.writeUInt32LE(0, OPT + 36)
    return b
  }),
  refusal('refuse-no-room-below-size-of-headers', (b) => {
    b.writeUInt32LE(TBL + NSECT * 40 + 39, OPT + 60)
    return b
  }),
  refusal('refuse-section-header-slot-is-not-zero', (b) => {
    b[TBL + NSECT * 40 + 3] = 1
    return b
  }),
  refusal('refuse-hook-rva-maps-into-no-section', same, (row) => ({
    ...row,
    hookRva: 0x90000
  })),
  refusal('refuse-hook-site-runs-past-the-end-of-the-file', same, (row) => ({
    ...row,
    // Section 0 maps RVA 0x1000 to file offset 0x400: this RVA maps to the file's end (0x637), so nine bytes do not fit.
    hookRva: 0x1237
  })),
  refusal('refuse-stolen-bytes-differ', same, (row) => ({
    ...row,
    stolenBytes: '00' + STOLEN.slice(2)
  })),
  {
    id: ID('refuse-patched-sha-differs'),
    run: (c) => {
      const clean = makePe()
      c.patch(clean, PAYLOAD, makeRow(clean, 'bb'.repeat(32)))
    }
  },

  // ----- findNtdllPatchRow: the CrossOver allowlist (D-08) -------------------------------------
  {
    id: ID('find-pinned-build-and-sha-answers-the-row'),
    run: (c) => c.find(PINNED.crossoverBuild, PINNED.cleanSha256)
  },
  {
    id: ID('find-pinned-build-with-another-sha-is-none'),
    run: (c) => c.find(PINNED.crossoverBuild, 'ab'.repeat(32))
  },
  {
    id: ID('find-unknown-build-is-none'),
    run: (c) => c.find('26.4.0.1', PINNED.cleanSha256)
  },
  {
    id: ID('find-empty-build-is-none'),
    run: (c) => c.find('', PINNED.cleanSha256)
  },
  {
    id: ID('find-malformed-build-is-none'),
    run: (c) => {
      c.find('26.3', PINNED.cleanSha256)
      c.find('26.3.0.39832.1', PINNED.cleanSha256)
      c.find('not a build', PINNED.cleanSha256)
    }
  },
  {
    id: ID('find-prototype-key-is-none'),
    run: (c) => c.find('constructor', PINNED.cleanSha256)
  },
  {
    id: ID('find-build-and-sha-are-compared-exactly'),
    run: (c) => {
      c.find(` ${PINNED.crossoverBuild}`, PINNED.cleanSha256)
      c.find(`${PINNED.crossoverBuild}\n`, PINNED.cleanSha256)
      c.find(PINNED.crossoverBuild, PINNED.cleanSha256.toUpperCase())
      c.find(PINNED.crossoverBuild, '')
    }
  },
  {
    id: ID('supported-builds-lists-exactly-the-pinned-build'),
    run: (c) => c.supported()
  }
]

const CASE_IDS = CASES.map((c) => c.id)

function runCase(p: SteamBridgeOracleProfile, def: NtdllCase): GoldenStep[] {
  const steps: GoldenStep[] = []
  def.run({
    patch: (clean, payload, row) => {
      const before = [sha(clean), sha(payload)]
      const r = applyNtdllPatch(clean, payload, row)
      // The applier never writes its inputs.
      expect([sha(clean), sha(payload)]).toEqual(before)
      steps.push(
        recordStep(
          p,
          'apply_ntdll_patch',
          { clean: b64(clean), payload: b64(payload), row },
          r.status === 'patched'
            ? { ok: true, sha256: sha(r.bytes), bytes: b64(r.bytes) }
            : { ok: false, reason: r.reason }
        )
      )
    },
    find: (build, cleanSha256) => {
      steps.push(
        recordStep(
          p,
          'find_ntdll_patch_row',
          { build, cleanSha256 },
          findNtdllPatchRow(build, cleanSha256)
        )
      )
    },
    supported: () => {
      steps.push(
        recordStep(
          p,
          'supported_crossover_builds',
          {},
          supportedCrossoverBuilds()
        )
      )
    }
  })
  return steps
}

const TAG: GateTag = 'none'

describe('steam bridge oracle: drm_ntdll', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await withSteamBridgeOracleProfile((p) => {
      const steps = runCase(p, def)
      const recorded = JSON.stringify(steps)
      expect(recorded).not.toContain('/Users/')
      expect(steps.length).toBeGreaterThan(0)
      writeOrCompareGolden(
        FAMILY,
        def.id,
        goldenCase(p, { family: FAMILY, case: def.id, tag: TAG, steps }),
        MODE
      )
      return Promise.resolve()
    })
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, DRM_NTDLL_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, DRM_NTDLL_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, DRM_NTDLL_FLOOR)
  })

  it('pins the allowlist table the golden reads', () => {
    expect(Object.keys(NTDLL_PATCH_ROWS)).toEqual(['26.3.0.39832'])
  })
})
