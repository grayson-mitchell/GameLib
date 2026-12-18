/**
 * The game oracle (98-10, 98-11, 98-12): the frozen list of the goldens the Rust port replays. `GAMELIB_WRITE_GAME_GOLDEN=1` recorded them from the
 * real TypeScript dispatch over the five production library managers; every channel has been ported since, so the TypeScript is deleted and every
 * channel is FROZEN here: the goldens stay, byte for byte, under `golden/game/<channel>`, and `gamelib-app/tests/golden_game.rs` (and the shell's
 * `game_native` tests for the Steam `isNative` cases) replays each one through the Rust shaping.
 */
import {
  assertGameManifest,
  GAME_CHANNELS,
  productionLibrary,
  syncGameManifest,
  type GameChannel
} from '../harness'
import { GogRouterLibrary } from 'backend/storeManagers/gog/router/gogRouterLibrary'
import { LegendaryRouterLibrary } from 'backend/storeManagers/legendary/router/legendaryRouterLibrary'
import { NileRouterLibrary } from 'backend/storeManagers/nile/router/nileRouterLibrary'
import { SideloadRouterLibrary } from 'backend/storeManagers/sideload/router/sideloadRouterLibrary'
import SteamLibraryManager from 'backend/storeManagers/steam/library'

/** The fewest cases the family may hold: lowering the manifest's floor alone cannot weaken this. */
const CASE_FLOOR = 130

// ── Every channel is FROZEN ────────────────────────────────────────────────────────────────────────────────────────────────────────
// The goldens recorded from the TypeScript stay under `golden/game/<channel>`. This table is the frozen list of their ids: the manifest check still
// counts them, and a golden cannot be added, dropped or renamed without this list changing.
const FROZEN_IDS: Partial<Record<GameChannel, readonly string[]>> = {
  getGameInfo: [
    'gog-absent-reads-the-miss-stub',
    'gog-present-attach-fails',
    'gog-present-attach-ok',
    'legendary-in-account-not-loaded',
    'legendary-not-in-account',
    'legendary-present-attach-answers-null',
    'legendary-present-attach-fails',
    'legendary-present-attach-ok',
    'nile-absent-reads-the-miss-stub',
    'nile-present-attach-ok',
    'sideload-absent-is-empty',
    'sideload-present-attach-fails',
    'sideload-present-attach-ok',
    'steam-absent-is-empty',
    'steam-delisted-starts-no-enrichment',
    'steam-enrichment-rejects-never-blocks',
    'steam-no-art-starts-enrichment',
    'steam-platforms-never-captured-starts-enrichment',
    'steam-present-attach-fails',
    'steam-present-complete',
    'steam-residue-metadata-starts-enrichment'
  ],
  // Phase 98 (98-11): `getExtraInfo` is served by Rust and its TypeScript (`gamedetails/dispatch.ts getExtraInfo`, the registration, the
  // zod entry) is deleted. Its goldens stay under `golden/game/getExtraInfo`; `golden_game.rs` replays every one.
  getExtraInfo: [
    'gog-answer-without-reqs-rejects',
    'gog-present',
    'legendary-answer-without-reqs-rejects',
    'legendary-not-in-account',
    'legendary-present',
    'legendary-rust-rejects',
    'nile-absent',
    'nile-present-with-description',
    'nile-present-without-description',
    'sideload-absent',
    'sideload-present',
    'steam-absent',
    'steam-no-art-starts-enrichment',
    'steam-present-with-extra',
    'steam-present-without-extra'
  ],
  // Phase 98 (98-11): `getInstallInfo` is served by Rust and its TypeScript (`gamedetails/dispatch.ts getInstallInfo`, the registration, the
  // zod entry) is deleted. Its goldens stay under `golden/game/getInstallInfo`; `golden_game.rs` replays every one.
  getInstallInfo: [
    'gog-null-answer-is-null',
    'gog-rust-rejects',
    'gog-value',
    'gog-with-build-and-branch',
    'legendary-ignores-build-and-branch',
    'legendary-rust-rejects',
    'legendary-value',
    'nile-rust-rejects',
    'nile-value',
    'sideload-not-implemented',
    'steam-not-implemented'
  ],
  getLaunchOptions: [
    'gog-empty',
    'gog-with-basic-default',
    'gog-without-default',
    'legendary-answer-not-a-list-rejects',
    'legendary-default-of-another-type',
    'legendary-default-with-parameters',
    'legendary-default-without-type',
    'legendary-empty',
    'legendary-with-basic-default',
    'legendary-without-default',
    'nile-empty',
    'sideload-empty',
    'steam-empty'
  ],
  // Phase 98 (98-12): `isNative` is served by Rust and its TypeScript (the `settingsFlowRegistration.ts` handler, the zod entry) is deleted.
  // Its goldens stay under `golden/game/isNative`; `golden_game.rs` replays the thirty-two store cases and `game_native.rs` the seven Steam ones.
  isNative: [
    'gog-absent-darwin',
    'gog-absent-linux',
    'gog-absent-win32',
    'gog-darwin-osx',
    'gog-darwin-windows',
    'gog-linux-linux',
    'gog-linux-osx',
    'gog-win32-windows',
    'legendary-darwin-absent',
    'legendary-darwin-mac',
    'legendary-darwin-not-installed',
    'legendary-darwin-windows',
    'legendary-linux-mac',
    'legendary-linux-windows',
    'legendary-win32-mac',
    'legendary-win32-windows',
    'nile-darwin',
    'nile-linux',
    'nile-win32',
    'sideload-absent',
    'sideload-browser-darwin',
    'sideload-browser-linux',
    'sideload-browser-win32',
    'sideload-darwin-Mac',
    'sideload-darwin-Windows',
    'sideload-linux-Mac',
    'sideload-linux-Windows',
    'sideload-linux-linux',
    'sideload-linux-linux-capitalised',
    'sideload-no-platform',
    'sideload-win32-Windows',
    'sideload-win32-linux',
    'steam-darwin-forced-windows',
    'steam-darwin-mac-arch-32',
    'steam-darwin-mac-build',
    'steam-darwin-no-metadata',
    'steam-darwin-windows-only',
    'steam-linux-windows-only',
    'steam-win32-mac-arch-32'
  ],
  isGameAvailable: [
    'gog-absent',
    'gog-install-path-exists',
    'gog-install-path-missing',
    'gog-installed-without-install-path',
    'gog-not-installed',
    'legendary-absent',
    'legendary-install-path-exists',
    'legendary-install-path-missing',
    'legendary-installed-without-install-path',
    'legendary-not-installed',
    'nile-absent',
    'nile-install-path-exists',
    'nile-install-path-missing',
    'nile-installed-without-install-path',
    'nile-not-installed',
    'sideload-browser-without-executable',
    'sideload-executable-exists',
    'sideload-executable-missing',
    'sideload-no-executable',
    'sideload-no-install',
    'steam-absent',
    'steam-install-path-exists',
    'steam-install-path-missing',
    'steam-installed-without-install-path',
    'steam-no-art-starts-enrichment',
    'steam-not-installed'
  ],
  changeInstallPath: [
    'gog-not-routed',
    'legendary-ok',
    'legendary-rust-rejects',
    'nile-ok',
    'nile-rust-rejects',
    'sideload-not-implemented',
    'steam-no-op'
  ],
  changeGameVersionPinnedStatus: [
    'gog-pin',
    'gog-rust-rejects',
    'gog-unpin',
    'legendary-not-implemented',
    'nile-pin',
    'nile-rust-rejects',
    'sideload-not-implemented',
    'steam-no-op'
  ]
}

const idsByChannel = Object.fromEntries(
  GAME_CHANNELS.map((channel) => [channel, FROZEN_IDS[channel] ?? []])
) as Record<GameChannel, string[]>

describe('the game oracle (98-12)', () => {
  it('holds one case per golden, above the floor', () => {
    syncGameManifest(idsByChannel, CASE_FLOOR)
    assertGameManifest(idsByChannel, CASE_FLOOR)
  })

  it('freezes every channel, so no TypeScript recorder is left', () => {
    for (const channel of GAME_CHANNELS) {
      expect(FROZEN_IDS[channel]?.length ?? 0).toBeGreaterThan(0)
    }
  })

  it('runs over the five production library managers, never a scripted manager', () => {
    const library = productionLibrary()
    expect(Object.keys(library).sort()).toEqual([
      'gog',
      'legendary',
      'nile',
      'sideload',
      'steam'
    ])
    expect(library.gog).toBeInstanceOf(GogRouterLibrary)
    expect(library.legendary).toBeInstanceOf(LegendaryRouterLibrary)
    expect(library.nile).toBeInstanceOf(NileRouterLibrary)
    expect(library.sideload).toBeInstanceOf(SideloadRouterLibrary)
    expect(library.steam).toBeInstanceOf(SteamLibraryManager)
  })
})
