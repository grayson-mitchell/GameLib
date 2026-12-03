/**
 * The interim uninstall route shell (Phase 90.1, 90.1-24, user ruling 1 on SC4 versus D-05). Scheduled:
 * `deletedBy: 90.2`. A mechanical lift of `uninstall()` out of `gameUninstall.ts` (the 62-06 precedent: no behaviour
 * change), with the adoption-dependent native branch `uninstallUnadoptedNativeDirectly`. It is a new scheduled file,
 * not a renamed `games.ts` (D-08).
 *
 * The routing stays TS until 90.2: the bridge bottle found, the bottle-eligible but unprovisioned bottle, and
 * `resolveInstallRoot`'s bottle, native or null, plus the pending-adoption read that picks the native terminal. The
 * bridge half is `uninstallBridge.ts` (95) and the bottle half `uninstallBottle.ts` (96). The native terminals are
 * Rust (`uninstall.rs`), through `steaminstallUninstallNative`. The substitutions, and nothing else:
 *  - setting ON calls mode `gamelib` (was `uninstallNativeInGameLib` over `nativeDelete.ts`);
 *  - the unadopted branch keeps its adoption read and calls mode `direct` for the removal leg (was
 *    `removeNativeInstallDirectly`);
 *  - the hand-off calls mode `delegate` (was the `steam://uninstall` open and `startUninstallPolling`);
 *  - each reply is narrowed by `parseExecReply`, a rejection included. Where the reply carries `clearPendingAdoption`
 *    (Rust cleared it where the TS called `clearAndUnwatchPendingAdoption`), the shell deletes the record and pushes
 *    the page status; Rust already stopped the adoption watch, so the shell does not unwatch again (90.1-13).
 *
 * The removal inputs Rust cannot read itself (D-17) travel in the args: the poll roots, whether the bridge copy
 * decides `is_installed`, every other store's installs with their titles (`null` when one could not be read, which
 * Rust refuses as unknown) and the protected roots.
 *
 * Exit contract: no timers, no handles, no work at import, no module-level mutable state.
 */
import { join, resolve } from 'node:path'
import { ExecResult } from 'common/types'
import { RemoveArgs } from 'common/types/game_manager'
import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import {
  collectKnownInstalls,
  titleForKnownKey
} from 'backend/safety/knownInstalls'
import { protectedRootsFor } from 'backend/safety/protectedRoots'
import { readAcfState } from './library/acfState'
import {
  isBridgeAuthoritativeForInstallState,
  resolveInstallRoot
} from './library/installRoot'
import {
  clearPendingAdoption,
  decidePlayAdoption,
  pendingAdoptionStoreFrom,
  probeSteamPid,
  readAcfSnapshot,
  readPendingAdoption
} from './macSteamAdoption'
import { readSteamAdoption } from './adoptionWatch'
import { pushSteamAdoptionStatus } from './adoptionStatus'
import { hostPlatform } from './playAdoption'
import { findBridgeInstallBottle } from './bridgeBottle'
import { isSteamNativeDeleteEnabled } from './nativeInstallSetting'
import { buildSteamProtocolUrl } from './gameProtocolUrl'
import { pollRootsFor } from './pollRust/rustSteamPoll'
import { steaminstallUninstallNative } from './session/installShims'
import { parseExecReply } from './session/installReplies'
import type SteamGame from './games'
import { ensurePlatformsCaptured, isBottleEligible } from './gameEligibility'
import { uninstallBridgeGame } from './uninstallBridge'
import { uninstallBottleGameDirectly } from './uninstallBottle'

export async function uninstall(
  steamGame: SteamGame,
  _args: RemoveArgs
): Promise<ExecResult> {
  await ensurePlatformsCaptured(steamGame)

  // Phase 51 Plan 09 (D-51-09): LOCATION, not eligibility — see launch()'s
  // identical comment above. uninstall() must act on wherever this
  // install's bits actually live, never on where a NEW install would
  // route (unaffected by the install_path routing fix below — see this
  // method's own JSDoc).
  if (findBridgeInstallBottle(steamGame.deps.paths, steamGame.appId) !== null) {
    return uninstallBridgeGame(steamGame)
  }

  // D-10/D-11: a bottle-eligible title whose CrossOver bottle was never
  // provisioned has nothing installed there for install_path to resolve
  // against — request guided setup instead of a generic refuse. Unaffected
  // by the routing fix (orthogonal to WHERE install_path resolves).
  if (
    isBottleEligible(steamGame) &&
    !steamGame.deps.steamBottle.isBottleReady()
  ) {
    logInfo(
      `SteamGame: appId ${steamGame.appId} is bottle-eligible but the bottle is not yet provisioned — requesting guided setup instead of uninstalling`,
      LogPrefix.Steam
    )
    steamGame.deps.sendFrontendMessage('steamBottleSetupRequired', {
      appName: steamGame.appId
    })
    return { stdout: '', stderr: '', refused: true }
  }

  // Reads the raw `library` Map entry directly rather than
  // getGameInfo() — getGameInfo() has a fire-and-forget lazy
  // metadata-fetch side effect (art_cover/platform capture) that an
  // internal routing read must never trigger (D-01/D-02: uninstall() must
  // not have side effects beyond the uninstall itself).
  //
  // 260907-e7a: this bypass forfeits MORE than the metadata fetch. (Historical: it also forfeited
  // getGameInfo()'s `steamLibraryStore` fallback and its Map self-heal. Since 89-20 neither exists: the library is
  // the owner's read-only mirror, so a bare read sees exactly what getGameInfo() sees. The audit below stands as the
  // record of why the bypass was safe.)
  // So a bare Map read here would see nothing in the one state getGameInfo()
  // recovers from: Map miss + store hit. Audited and found UNREACHABLE — do
  // not re-open this without new evidence. The killing fact is ordering, not
  // timing: `uninstaller.ts:118` is the SOLE caller of `game.uninstall(...)`
  // in the backend (sole IPC registration: installFlowRegistration.ts:216),
  // and five lines earlier `uninstaller.ts:113` calls
  // `resolveGameTitle(libraryManagers, runner, appName)` ->
  // `utils/gameTitle.ts:58`'s `getGameInfo()` for THIS SAME appId. That call
  // already performed the store fallback and already wrote the entry back
  // into the Map. There is no `await` between those two calls, so nothing can
  // interleave and undo it. Corroborating (not load-bearing): SteamLibrary
  // `refresh()`'s clear->rebuild->persist span is one uninterrupted
  // synchronous block — `library.clear()` in library.ts's refresh(), the
  // plain (non-`for await`) rebuild loop after it, and the closing
  // the persist of the library (the owner's, since 89),
  // with ZERO await/.then/yield/return/throw in between — so no IPC handler
  // can observe a cleared Map, and the store is written FROM the Map and can
  // never hold an entry a completed refresh dropped.
  const installPath = steamGame.deps.steamSession.libraryState.library.get(
    steamGame.appId
  )?.install?.install_path
  const root = await resolveInstallRoot(steamGame.deps, installPath)

  if (root === 'bottle') {
    // debug/steam-bottle-uninstall-reverts (FINAL): direct deletion,
    // mechanism LIVE-CONFIRMED correct — see uninstallBottleGameDirectly()'s
    // own JSDoc. No install-provenance/ownership check remains here; that
    // distinction no longer changes routing (34.13 review A-19 removed the
    // `nativeBottleInstall` field that used to record it).
    return uninstallBottleGameDirectly(steamGame)
  }

  if (root === 'native') {
    const url = buildSteamProtocolUrl('uninstall', steamGame.appId)
    if (!url) {
      return {
        stdout: '',
        stderr: `Invalid appId: ${steamGame.appId}`,
        refused: true
      }
    }

    // quick 261106-s3n: "Delete Steam games directly in GameLib" ON. OFF
    // falls through to everything below, unchanged.
    if (isSteamNativeDeleteEnabled(steamGame.deps.config))
      return uninstallNative(steamGame, { mode: 'gamelib' })

    // quick 261029-l9w / Phase 81 D-14: a running Steam that never adopted a GameLib install
    // ignores steam://uninstall (every OS), so remove that one state directly.
    const direct = await uninstallUnadoptedNativeDirectly(steamGame)
    if (direct) return direct

    // Rust opens steam://uninstall/<id> and starts the uninstall poll, so the badge flips to
    // not-installed when Steam removes the appmanifest (D-07). State is never optimistically
    // flipped here (D-02). quick 261029-ji2: a removed install has nothing left to adopt (the
    // reply's clearPendingAdoption).
    return uninstallNative(steamGame, { mode: 'delegate' })
  }

  // root === null: install_path resolves inside NEITHER the CrossOver
  // bottle nor any registered native Steam library — refuse rather than
  // guessing. This is the branch that closes the wrong-root data-loss
  // defect: a stale/empty/unresolvable install_path must never fall
  // through to deleting anything.
  logWarning(
    `SteamGame: uninstall() refused for appId ${steamGame.appId} — install_path "${installPath}" does not resolve inside any known root (bottle or native library)`,
    LogPrefix.Steam
  )
  return {
    stdout: '',
    stderr: `Refused to uninstall: install_path does not resolve inside any known root for appId ${steamGame.appId}`,
    refused: true
  }
}

/**
 * quick 261029-l9w: direct removal of a GameLib native install the running
 * Steam never adopted (every OS since Phase 81 D-14). Returns null to mean "delegate as before".
 *
 * Live evidence (2026-10-29, WazHack 264160): a Steam that still holds the
 * app as Uninstalled ignores steam://uninstall (three dispatches, files
 * untouched, same steam_osx PID), so the pill sat on "Uninstalling" until
 * the poller's ~60 s grace expired.
 *
 * Gate: ji2's own decidePlayAdoption(...) is 'restart' or 'open-steam'
 * (record present, Steam running and not adopted it; a signed-out Steam is no
 * more able to act on the URL). Steam not running, adopted (the Rust reading,
 * or on macOS a different PID or a rewritten ACF) all delegate: Steam then
 * owns the app and handles the URL (a not-running Steam adopts at startup
 * before processing it). A non-
 * 'installed' ACF (fail-closed 1026 handoff) also delegates, unchanged.
 *
 * The removal leg is Rust's mode `direct` (`removeNativeInstallDirectly`'s
 * port): removeSteamInstallCopy's guards, then pollUninstallOnce, which
 * flips is_installed, pushes, sends done and fires the toast.
 */
async function uninstallUnadoptedNativeDirectly(
  steamGame: SteamGame
): Promise<ExecResult | null> {
  const record = readPendingAdoption(
    steamGame.appId,
    pendingAdoptionStoreFrom(steamGame.deps)
  )
  if (!record) return null

  const platform = hostPlatform()
  const currentPid = await probeSteamPid(
    { runner: steamGame.deps.runner },
    platform
  ).catch(() => null)
  const reading = await readSteamAdoption(
    steamGame.deps,
    steamGame.appId,
    record
  )
  const decision = decidePlayAdoption({
    record,
    platform,
    reading,
    currentPid,
    currentAcf: reading
      ? null
      : await readAcfSnapshot(steamGame.deps, record.manifestPath)
  })
  // 'open-steam': a signed-out Steam cannot act on steam://uninstall either.
  if (decision !== 'restart' && decision !== 'open-steam') return null

  const acf = await readAcfState(steamGame.deps, steamGame.appId, 'native')
  if (acf.state !== 'installed' || !acf.installPath) return null

  // The ACF the decision was made about must be the one that gets deleted.
  const expectedManifest = join(
    resolve(acf.installPath, '..', '..'),
    `appmanifest_${steamGame.appId}.acf`
  )
  if (resolve(record.manifestPath) !== expectedManifest) {
    logWarning(
      `SteamGame: pending-adoption manifest "${record.manifestPath}" is not the native manifest "${expectedManifest}" for appId ${steamGame.appId} — delegating uninstall`,
      LogPrefix.Steam
    )
    return null
  }

  logInfo(
    `SteamGame: running Steam (pid ${currentPid}) never adopted the GameLib install of appId ${steamGame.appId} — removing it directly instead of steam://uninstall`,
    LogPrefix.Steam
  )

  return uninstallNative(steamGame, { mode: 'direct' })
}

/** One native terminal's mode, as `steaminstall_uninstall_native` takes it. */
type NativeUninstallMode = 'gamelib' | 'direct' | 'delegate'

/**
 * The removal inputs only the TS holds (90.1-13): the native poll roots, whether the bridge copy decides
 * `is_installed`, every other store's installs with their titles (`null` when a manager could not be read) and the
 * protected roots from settings and app paths.
 */
function nativeRemovalInputs(steamGame: SteamGame) {
  const { deps, appId } = steamGame
  const known = collectKnownInstalls(deps, { runner: 'steam', appName: appId })
  return {
    roots: pollRootsFor(deps, appId, 'native'),
    bridgeAuthoritative: isBridgeAuthoritativeForInstallState(deps, appId),
    knownInstalls:
      known?.map((install) => ({
        ...install,
        title: titleForKnownKey(deps, install.key) ?? null
      })) ?? null,
    protectedRoots: protectedRootsFor(deps)
  }
}

/**
 * The native terminal in `mode`, in Rust. The reply is narrowed by `parseExecReply`, a rejection included (an unknown
 * outcome is `failed`, so the uninstall callback keeps the settings). `clearPendingAdoption` is the shell's half of
 * what `clearAndUnwatchPendingAdoption` did: Rust already stopped the watch, so the record is deleted and the page
 * status pushed here, and nothing is unwatched again.
 */
async function uninstallNative(
  steamGame: SteamGame,
  { mode }: { mode: NativeUninstallMode }
): Promise<ExecResult> {
  const { deps, appId } = steamGame
  const reply = await steaminstallUninstallNative(deps, {
    appId,
    mode,
    ...nativeRemovalInputs(steamGame)
  }).then(parseExecReply, parseExecReply)
  const { clearPendingAdoption: clearRecord, ...result } = reply
  if (clearRecord === true) {
    clearPendingAdoption(appId, pendingAdoptionStoreFrom(deps))
    deps.steamInstallRuntime.adoption.signedIn.delete(appId)
    pushSteamAdoptionStatus(deps, appId)
  }
  return result
}
