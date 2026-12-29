/**
 * One owner per renderer channel: the TypeScript half of the one-owner test (Phase 83 plan 05,
 * FND-03 criterion 1). The Rust half is the router-keys-equal-generated-sets test in
 * src-tauri/src/native_router.rs (plan 83-03).
 *
 * Every renderer channel is served by the Rust native router, listed in `nativeChannels.json`:
 *
 *   1. every manifest channel is a `RENDERER_CHANNELS` name (parsed from `src-tauri/src/ipc_contract.rs`, the
 *      list the Rust relay actually enforces);
 *   2. no manifest channel is an inbound `channelSchemas` or `collidingPushSchemas` key;
 *   3. every `RENDERER_CHANNELS` name is a manifest channel: none is left without an owner.
 *
 * 98.5-11 (2026-12-22): the sidecar is deleted, so the other owner this file guarded against (a TS
 * registration) no longer exists. The static registration scan over `src/backend`, its file floor and the
 * multi-registration ledger went with it; `meta/__tests__/sidecarBackendAbsent.test.ts` keeps it deleted.
 * No jest.mock: reads files only.
 */
import { readFileSync } from 'fs'
import { join } from 'path'

import { assertAtOrAboveFloor } from '../testUtils/censusFloor'
import { nativeChannelNames } from '../testUtils/ipcDomainParse'
import {
  channelSchemas,
  collidingPushSchemas
} from '../../src/common/types/ipc/channelSchemas'

const REPO_ROOT = join(__dirname, '..', '..')

const IPC_CONTRACT_RS = join(REPO_ROOT, 'src-tauri', 'src', 'ipc_contract.rs')
const GEN_IPC_CONTRACT_TS = join(REPO_ROOT, 'meta', 'genIpcContract.ts')

/**
 * Lowest renderer-channel count accepted (D-05). Equal to SNAPSHOT_CHANNELS_FLOOR in
 * meta/genIpcContract.ts (a test below pins the equality): measured 237 on 2026-11-20, minus 6, then
 * lowered by the 2 channels the debug/epic-at-boot cleanup deleted (`isLoggedIn`, `getEpicGamesStatus`),
 * then by the 2 link channels of Epic's code sign-in form (quick 261229-c3e).
 */
const RENDERER_CHANNELS_FLOOR = 227

/** The `RENDERER_CHANNELS` array of ipc_contract.rs: one `    "name",` line per channel. */
function parseRendererChannels(rustSource: string): string[] {
  const block = /RENDERER_CHANNELS: &\[&str\] = &\[\n([\s\S]*?)\n\];/.exec(
    rustSource
  )
  if (!block?.[1]) {
    throw new Error('RENDERER_CHANNELS block not found in ipc_contract.rs')
  }
  return [...block[1].matchAll(/^\s*"([^"]+)",\s*$/gm)].map((m) => m[1] ?? '')
}

function rendererChannels(): string[] {
  return parseRendererChannels(readFileSync(IPC_CONTRACT_RS, 'utf-8'))
}

/** RENDERER_CHANNELS names with no manifest owner. */
function zeroOwnerNames(
  renderer: readonly string[],
  native: ReadonlySet<string>
): string[] {
  return renderer.filter((n) => !native.has(n)).sort()
}

describe('native channel ownership (83-05, FND-03 criterion 1)', () => {
  const native = nativeChannelNames()
  const renderer = rendererChannels()

  it('floors: the renderer-channel list is not vacuous', () => {
    assertAtOrAboveFloor(
      'RENDERER_CHANNELS',
      renderer.length,
      RENDERER_CHANNELS_FLOOR
    )
  })

  it('the renderer floor equals the snapshot generator floor', () => {
    const m = /SNAPSHOT_CHANNELS_FLOOR = (\d+)/.exec(
      readFileSync(GEN_IPC_CONTRACT_TS, 'utf-8')
    )
    expect(Number(m?.[1])).toBe(RENDERER_CHANNELS_FLOOR)
  })

  it('truncated input: a RENDERER_CHANNELS list cut to 10 names is caught by the floor', () => {
    expect(() =>
      assertAtOrAboveFloor(
        'RENDERER_CHANNELS',
        renderer.slice(0, 10).length,
        RENDERER_CHANNELS_FLOOR
      )
    ).toThrow(/scanned 10, below the floor/)
  })

  it('the parser reads the Rust block and refuses a file without one', () => {
    expect(renderer).toContain('getHeroicVersion')
    expect(renderer).toEqual([...renderer].sort())
    expect(() => parseRendererChannels('// nothing here')).toThrow(
      /RENDERER_CHANNELS block not found/
    )
  })

  it('every manifest channel is a renderer channel the Rust relay allows', () => {
    expect([...native].filter((n) => !renderer.includes(n))).toEqual([])
  })

  it('(2) no manifest channel has an inbound channelSchemas entry or a collidingPushSchemas entry', () => {
    // 98-09 (2026-12-18): a `push` entry (backend -> renderer, typing only, never parsed) owns no inbound direction, so a manifest channel may
    // share its name: `connectivity-changed` is both the Rust-owned renderer send and the push the Rust owner makes. `meta/genIpcContract.ts`
    // `assertSingleOwner` makes the same exception; an inbound entry or a colliding push (a push sharing a name with an inbound sidecar
    // channel) still fails here.
    const doubled = [...native].filter(
      (n) =>
        (Object.prototype.hasOwnProperty.call(channelSchemas, n) &&
          channelSchemas[n]?.kind !== 'push') ||
        Object.prototype.hasOwnProperty.call(collidingPushSchemas, n)
    )
    expect(doubled).toEqual([])
  })

  it('(3) zero-owner: no renderer channel is left without a native owner', () => {
    expect(zeroOwnerNames(renderer, native)).toEqual([])
  })

  it('zero-owner near-miss: a channel in no owner set is reported; a native one is not', () => {
    const lonely = 'channelWithNoOwnerAnywhere'
    expect(zeroOwnerNames([lonely, 'a'], new Set(['a']))).toEqual([lonely])
  })
})
