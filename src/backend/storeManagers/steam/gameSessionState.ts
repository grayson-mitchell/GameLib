import { InstallResult } from 'common/types/game_manager'
import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import type { SteamStoresDeps } from './library/installRoot'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import { createBottleSettles, type BottleSettles } from './bridgeBottleSettle'
import type { LaunchReactions } from './bridge/bridgeSessionReactions'
import type { SteamLibraryStateDeps } from 'backend/services/types'
import { RUST_STEAMLIB_SESSION_NATIVE } from 'common/types/sidecarTransport'
import {
  steamlibBridgeFailed,
  steamlibBridgeRunningClear,
  steamlibBridgeRunningSet,
  steamlibSessionNative,
  type SessionNativeOp
} from './mirror/sessionShims'

/**
 * A single tracked native depot-download run for one appId — the value type
 * for nativeInstallsInFlight below. `promise` is the in-flight
 * installDepotDownload() run's own settlement (joined by a second concurrent
 * caller for the same appId, T-23-12); `aborted` is flipped true by stop()
 * alongside callAbortController() so a subsequent installDepotDownload() call
 * can distinguish a genuinely LIVE run (join it) from one that is merely
 * TEARING DOWN after a pause/cancel (await its settlement first, then start a
 * fresh run — T-23-15, no stacking). aborthandler.ts itself exposes no
 * external "is this id's controller aborted" query, so this flag is games.ts's
 * own bookkeeping layer on top of createAbortController/deleteAbortController's
 * create-call-delete lifecycle.
 */
interface NativeInstallEntry {
  promise: Promise<InstallResult>
  aborted: boolean
}

export interface SteamGameSessionState {
  /**
   * appIds with an in-flight native depot download (SNI-07/D-02) -- the single
   * source of truth stop() consults to decide whether to abort a real download
   * or stay the historic no-op, AND (T-23-12) the single-flight guard
   * installDepotDownload() consults on entry so a second concurrent call for the
   * same appId never starts a second downloadSteamDepots. Populated for the
   * duration of a native depot-download run only; released in a fail-safe
   * `finally` on success, error, or cancel (T-23-13) so a crashed/aborted run
   * can never permanently block a later re-install of that appId.
   */
  nativeInstallsInFlight: TokenedInFlightMap
  /**
   * G26: a second Play during bridge pre-flight joined nothing and ran a
   * concurrent engine switch in the same bottle (UAT 38: DXVK removal failed,
   * marker dxvk:"failed"). One launch per appId at a time, released when it
   * settles. Also feeds the Steam restart guards (runningBridgedAppId, quick
   * 261119-se9).
   */
  bridgeLaunchesInFlight: Map<string, Promise<boolean>>
  /**
   * quick 261024-urq: appId -> the bridge bottle a live bridge launch was fired
   * into. The single source `SteamGame.stop()` consults to detect the bridge
   * route: the process monitor alone is insufficient (none starts when the
   * install root is unresolved, and it does not carry the bottle name). The
   * value is an object so a late settlement of an earlier launch can tell its
   * own record from a superseding relaunch's (identity compare). Cleared when
   * the game ends on its own, when the launch fails, and by stop(). Also feeds
   * the Steam restart guards (runningBridgedAppId, quick 261119-se9).
   */
  bridgeLaunchBottles: Map<string, { bottle: string }>
  /**
   * The exit settles of bridged games' per-game bottles (debug orphan-winedevice-stale-claim): a self-exit schedules
   * one, the next launch of the same appId cancels it. See `bridgeBottleSettle.ts`.
   */
  bottleSettles: BottleSettles
  /**
   * 96.2-14 (D-06, Phase 97 residue): appId -> the session-time reactions of the live launch's DRM, overlay and without-Steam
   * arms, driven by Rust's `steamBridgeSessionEvent` frames. A later launch of the same app replaces its entry. See
   * `bridge/bridgeSessionReactions.ts`.
   */
  bridgeSessionReactions: Map<string, LaunchReactions>
  /**
   * 90.2-07 (ruling 5): the tail of the {@link syncBridgeRunning} chain. Each sync waits for the one before it, so the
   * owner receives this boot's set and clear calls in the order the tables changed: the shell runs every rustInvoke
   * on its own worker thread, so two calls in flight at once could land in either order and leave a stale `set`.
   * Never rejects.
   */
  bridgeRunningSync: Promise<void>
  /**
   * Quick task 260905-luf (D-01): appIds for which `getGameInfo()`'s double
   * cache miss (the library mirror missed; the persisted store fallback it once had is gone, 89-20) has already been
   * logged THIS PROCESS.
   * `getGameInfo()` runs on every library render, so an ungated warning would
   * flood `gamelib.log` on a cold boot with a large, not-yet-hydrated library
   * (T-luf-02). Session-scoped only, per appId -- a later miss for a DIFFERENT
   * appId still warns.
   */
  loggedEmptyGameInfoMisses: Set<string>
  /**
   * T-23-14 read seam: true if a native depot download is currently tracked
   * (live OR tearing down) for this appId. Exposes a minimal boolean over
   * nativeInstallsInFlight so library.ts's startup-resume loop can skip an
   * appId already owned by a live in-process install, so a stale on-disk
   * StateFlags=1026 manifest can never spawn a phantom concurrent install
   * racing it.
   */
  isNativeInstallInFlight(appId: string): boolean
}

/**
 * The native in-flight join table (D-26). The promises stay here (a promise cannot cross the process boundary, and the
 * single-flight check-then-register must stay synchronous, RESEARCH Pitfall 1); the FLAG is Rust's. Each new entry gets
 * a per-boot run token, and `set` sends a Begin, `delete` and `clear` an End with the entry's token, and `markAborted`
 * an Aborted: `steamlib_session_native`, fire and forget, after the synchronous register and never awaited. The owner
 * keeps a max register per op, so the shell answering each invoke on its own worker thread cannot leave an app marked
 * in flight (80-REVIEW C-WR-06 moved from the sender to the receiver, 89-10). A failure is logged once per boot.
 *
 * A rejected End is sent once more with the token of the run it closes, because a lost End would leave the owner holding
 * the app in flight until a later run of that app ends (quick 261203-chz, golden/session delta). The owner's max
 * registers make a repeated or late End harmless to a newer run. There is no delay: the rejection that loses a message is
 * the transport's 60 s timeout, and the refusals that come back at once are permanent. The owner does not time a flag
 * out, because a native download has no install poll behind it. A Begin and an Aborted are still sent once, and an End
 * that is lost twice is logged.
 *
 * The read API is a plain Map's, so the set and delete call sites keep their shape.
 */
class TokenedInFlightMap extends Map<string, NativeInstallEntry> {
  private nextToken = 1
  /** The run token each app's current entry carries, kept beside the entries so no caller-owned object is edited. */
  private readonly tokens = new Map<string, number>()
  private failureLogged = false

  constructor(private readonly rust?: Partial<RustInvokeDeps>) {
    super()
  }

  /**
   * One push, and for an End one more if the first is rejected. The push object is built once and sent again as it is:
   * by the time the first answer comes back the app may hold a newer run's token, and an End with that token would
   * clear a live download. A second rejection propagates to the caller's warning.
   */
  private async deliver(
    requestRustInvoke: RustInvokeDeps['requestRustInvoke'],
    push: { appId: string; token: number; op: SessionNativeOp }
  ): Promise<void> {
    try {
      await steamlibSessionNative({ requestRustInvoke }, push)
    } catch (error) {
      if (push.op !== 'end') throw error
      await steamlibSessionNative({ requestRustInvoke }, push)
    }
  }

  private send(appId: string, token: number, op: SessionNativeOp): void {
    const requestRustInvoke = this.rust?.requestRustInvoke
    if (!requestRustInvoke) return
    void this.deliver(requestRustInvoke, { appId, token, op }).catch(
      (error: unknown) => {
        if (this.failureLogged) return
        this.failureLogged = true
        logWarning(
          [
            `steamlib native in-flight push failed (${RUST_STEAMLIB_SESSION_NATIVE}, ${op}, appId ${appId}); further failures are not logged:`,
            error
          ],
          LogPrefix.Steam
        )
      }
    )
  }

  override set(appId: string, entry: NativeInstallEntry): this {
    super.set(appId, entry)
    // A replacement of a live entry is the same run: it keeps the token its Begin carried.
    if (this.tokens.has(appId)) return this
    const token = this.nextToken++
    this.tokens.set(appId, token)
    this.send(appId, token, 'begin')
    return this
  }

  override delete(appId: string): boolean {
    const had = super.delete(appId)
    const token = this.tokens.get(appId)
    this.tokens.delete(appId)
    if (had && token !== undefined) this.send(appId, token, 'end')
    return had
  }

  // A plain Map.clear() would skip the End and leave Rust's flag stale (80-REVIEW C-WR-06).
  override clear(): void {
    const held = [...this.tokens]
    super.clear()
    this.tokens.clear()
    for (const [appId, token] of held) this.send(appId, token, 'end')
  }

  /** stop() tears the run down: flips the entry's `aborted` and tells the owner (T-23-15). */
  markAborted(appId: string): void {
    const held = this.get(appId)
    if (!held) return
    held.aborted = true
    const token = this.tokens.get(appId)
    if (token !== undefined) this.send(appId, token, 'aborted')
  }
}

/**
 * The bridge-failed op as the callers want it: awaited, so a later read sees it, but never throwing. Every caller of
 * {@link markBridgeFailedThisSession} is a terminal failure branch that goes on to tell the user (the setup-required
 * message or the error result), and the old Set could not fail, so an owner that cannot be reached is logged and the
 * branch carries on. The flag is then not set and the bridge is retried, which is the safe direction.
 */
async function settleBridgeFailed(
  deps: RustInvokeDeps & SteamLibraryStateDeps,
  appId: string,
  op: 'mark' | 'clear'
): Promise<void> {
  try {
    await steamlibBridgeFailed(deps, appId, op)
  } catch (error) {
    logWarning(
      [
        `steamlib bridge-failed ${op} for appId ${appId} did not reach the owner; the flag is unchanged:`,
        error
      ],
      LogPrefix.Steam
    )
  }
}

/**
 * Marks `appId` bridge-failed for the remainder of this GameLib process (Phase 24 Plan 08, R7, review finding #3 --
 * fallback-bypass): bridge-bottle provisioning failure, depot/shim placement failure, or an unreachable/not-inited
 * helper at launch. `isBridgeEligible()` reads it through the mirror so a user's D-05 fallback re-invocation of
 * install()/launch() routes to the bottled-Steam branch instead of looping back into the SAME failing bridge
 * (T-24-17). Rust owns the set now (89-18, D-26, D-02): the call is awaited and the owner's answer is applied to the
 * mirror before it resolves, so the next read sees the mark. Called from every terminal bridge-failure branch in
 * install()/launch(); never reset except by process restart or {@link clearBridgeFailedThisSession}.
 */
export async function markBridgeFailedThisSession(
  deps: RustInvokeDeps & SteamLibraryStateDeps,
  appId: string
): Promise<void> {
  await settleBridgeFailed(deps, appId, 'mark')
}

/**
 * D-UAT-24-03 cascade (a) -- un-poisons the session for appId after a successful bridge (re)install. Called from
 * installBridgeGame's success path only; a FAILED install still calls {@link markBridgeFailedThisSession} and must NOT
 * call this.
 */
export async function clearBridgeFailedThisSession(
  deps: RustInvokeDeps & SteamLibraryStateDeps,
  appId: string
): Promise<void> {
  await settleBridgeFailed(deps, appId, 'clear')
}

/**
 * The appId of a bridged session GameLib launched that is still active, or 0 (quick
 * 261119-se9). Counts every appId in `bridgeLaunchesInFlight` (Play through pre-flight, until the
 * wine spawn settles) and `bridgeLaunchBottles` (spawned, not yet seen to end), and returns the
 * lowest positive one so the answer is deterministic. The Mac Steam restart guards treat it as a
 * game running in Steam: quitting Mac Steam mid-session breaks the bridge's connection to it.
 *
 * It is launch bookkeeping, not a process scan, because a bridged game's processes are wine
 * binaries that no path scan can map to an appId, and no helper, HELLO marker, engine ledger or
 * monitor phase covers the whole session (a no-steam-api launch spawns no helper; HELLO arrives
 * after pre-flight; the monitor also covers bottled Steam). The bookkeeping lives for one boot, so
 * a session left over from a previous GameLib process is not counted.
 */
export function runningBridgedAppId(
  session: Pick<
    SteamGameSessionState,
    'bridgeLaunchBottles' | 'bridgeLaunchesInFlight'
  >
): number {
  let lowest = 0
  for (const key of [
    ...session.bridgeLaunchBottles.keys(),
    ...session.bridgeLaunchesInFlight.keys()
  ]) {
    const id = Number(key)
    if (!Number.isSafeInteger(id) || id <= 0) continue
    if (lowest === 0 || id < lowest) lowest = id
  }
  return lowest
}

/**
 * Tells the owner whether a bridged launch of `appId` is still active (90.2-07, ruling 5, D-17): `set` when the appId
 * is in `bridgeLaunchesInFlight` or `bridgeLaunchBottles`, `clear` when it is in neither. Call it right after every
 * `set` or `delete` on either table, so the owner's bridge-running set is their union and the Rust Mac Steam restart
 * check reads it without asking the TS (Rust never calls TS).
 *
 * Fire and forget: it returns at once and never throws, so it never holds up a launch or a stop. The call joins the
 * session's sync chain ({@link SteamGameSessionState.bridgeRunningSync}) with the answer the tables give now, and goes
 * out after every call before it, so the owner's last op for an appId is the one made after the last table change. A
 * rejection from Rust is logged and the chain goes on: the owner keeps what it had, and the shell empties the set when
 * the sidecar's stdout ends. A session that cannot be read (a partial test double) is logged and sends nothing.
 */
export function syncBridgeRunning(
  deps: RustInvokeDeps & {
    steamSession: {
      gameSession: Pick<
        SteamGameSessionState,
        'bridgeLaunchesInFlight' | 'bridgeLaunchBottles' | 'bridgeRunningSync'
      >
    }
  },
  appId: string
): void {
  try {
    const session = deps.steamSession.gameSession
    const running =
      session.bridgeLaunchesInFlight.has(appId) ||
      session.bridgeLaunchBottles.has(appId)
    const send = async (): Promise<void> => {
      try {
        if (running) await steamlibBridgeRunningSet(deps, appId)
        else await steamlibBridgeRunningClear(deps, appId)
      } catch (error) {
        logWarning(
          [
            `steamlib bridge-running ${running ? 'set' : 'clear'} for appId ${appId} did not reach the owner; the owner keeps its previous answer:`,
            error
          ],
          LogPrefix.Steam
        )
      }
    }
    session.bridgeRunningSync = session.bridgeRunningSync.then(send)
  } catch (error) {
    logWarning(
      [
        `steamlib bridge-running sync for appId ${appId} could not read the bridge tables; nothing was sent:`,
        error
      ],
      LogPrefix.Steam
    )
  }
}

/** One instance per boot (D-05, D-66.3-13): every map and set is per-instance, so two boots never share a session. */
export function createSteamGameSessionState(
  rust?: Partial<RustInvokeDeps>
): SteamGameSessionState {
  const nativeInstallsInFlight = new TokenedInFlightMap(rust)
  return {
    nativeInstallsInFlight,
    bridgeLaunchesInFlight: new Map<string, Promise<boolean>>(),
    bridgeLaunchBottles: new Map<string, { bottle: string }>(),
    bottleSettles: createBottleSettles(),
    bridgeSessionReactions: new Map<string, LaunchReactions>(),
    bridgeRunningSync: Promise.resolve(),
    loggedEmptyGameInfoMisses: new Set<string>(),
    isNativeInstallInFlight: (appId) => nativeInstallsInFlight.has(appId)
  }
}

/**
 * D-17 (34.13-14) durability writer pair — the write and the erase of
 * `steamMetadataStore`'s `forcedWindowsViaBottle` field, kept next to each
 * other so they read as one contract. Both use a read-modify-write spread
 * (the GAP-B idiom, games.ts's `is_delisted` branch above) rather than a
 * bare `steamMetadataStore.set` with a fresh object literal: `.set()`
 * REPLACES the whole entry (T-18-02-04), so a bare write here would wipe the
 * game's art/extra/platformsCaptured/mac_arch in one call.
 *
 * Called ONLY from install()'s bottle-committing terminal, on a proven
 * success — never on a deferral, a rejected dispatch, or a failed depot
 * download (see install()'s own JSDoc for the exact call site).
 *
 * 34.13 review A-09 / A-14: the fabrication fallback
 * `?? { art_cover: '', art_square: '', extra: { reqs: [] } }` is REMOVED and
 * replaced by an early return. It was unreachable — the only caller is
 * install()'s bottle terminal, reached through
 * `routeThroughBottle = forceWindowsViaBottle || steamGame.isBottleEligible()`,
 * every arm of which requires a `steamMetadataStore` entry to already exist —
 * and it was also WRONG: the entry it fabricated would carry no
 * `platformsCaptured`, i.e. a strictly worse state than the missing read it
 * was compensating for, which `getGameInfo`'s self-heal would then have to
 * undo. Refusing loudly is the correct behaviour for a precondition that
 * cannot legitimately fail.
 */
export function markForcedWindowsViaBottle(
  deps: SteamStoresDeps,
  appId: string
): void {
  const { steamMetadataStore } = deps.stores.steam
  const existing = steamMetadataStore.get(appId)
  if (!existing) {
    logWarning(
      `SteamGame: appId ${appId} — refusing to fabricate a metadata entry to record the forced Windows-via-bottle verdict (no entry exists; this call site cannot be reached without one)`,
      LogPrefix.Steam
    )
    return
  }
  steamMetadataStore.set(appId, {
    ...existing,
    forcedWindowsViaBottle: true
  })
  logInfo(
    `SteamGame: appId ${appId} — persisted forced Windows-via-bottle verdict after a committed install`,
    LogPrefix.Steam
  )
}
