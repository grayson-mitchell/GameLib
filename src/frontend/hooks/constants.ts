import { GameInfo, Runner, Status } from 'common/types'
import { TFunction } from 'i18next'
import { engineDownloadLabel } from './engineDownloadLabel'
import { hasCapability } from 'common/storeCapabilities'

type StatusArgs = {
  status: Status
  t: TFunction<'gamepage', undefined>
  runner: Runner
  statusContext?: string
  percent?: number
  size?: string
}

export function getStatusLabel({
  status,
  statusContext,
  t,
  runner,
  size,
  percent
}: StatusArgs): string {
  const statusMap: Partial<Record<Status, string>> = {
    notSupportedGame: t('gamepage:status.notSupportedGame', 'Not Supported'),
    notAvailable: t('gamepage:status.gameNotAvailable', 'Game not available'),
    playing: t('gamepage:status.playing', 'Playing'),
    queued: `${t('gamepage:status.queued', 'Queued')}`,
    uninstalling: t('gamepage:status.uninstalling', 'Uninstalling'),
    // Phase 74 D-10: a bridge update names its plan/hash and commit stages instead of a percent.
    updating:
      statusContext === 'steam-update-planning'
        ? t('gamelib:gamepage.steamUpdatePlanning', 'Planning update…')
        : statusContext === 'steam-update-committing'
          ? t('gamelib:gamepage.steamUpdateCommitting', 'Applying update…')
          : `${t('gamepage:status.updating')} ${Math.ceil(percent || 0)}%`,
    // Steam installs carry a percentage only when a progress source feeds it
    // (the native depot installer, or the ACF poller for a steam://install hand-off).
    // D-UAT-04 (21-16): while GameLib's written 1026 manifest awaits Steam's
    // next full restart to adopt it, show a passive "restart to finish" hint
    // instead of an indefinite spinner. GameLib never auto-drives Steam.
    // T-AOG (quick/260719-aog): a frozen-bytes download surfaces a "Paused"
    // hint instead of a silently stalled bar — restart-hint precedence is
    // preserved (checked first, matching the backend's own precedence).
    installing: hasCapability(runner, 'installManagedExternally')
      ? statusContext === 'steam-bridge-finishing'
        ? t('gamepage:status.steamFinishing', 'Finishing install…')
        : statusContext === 'steam-waiting-for-restart'
          ? t('gamepage:status.steamWaitingRestart', 'Restart Steam to finish')
          : statusContext === 'steam-paused'
            ? t('gamepage:status.steamPaused', 'Paused')
            : percent && percent > 0
              ? // debug/steam-dl-missing-in-downloads: the poller's percent
                // is real (ACF byte counts), so show it once it arrives.
                t(
                  'gamelib:gamepage.steamInstallingPercent',
                  'Installing… {{percent}}%',
                  { percent: Math.min(100, Math.floor(percent)) }
                )
              : t('gamepage:status.steamInstalling', 'Installing…')
      : `${t('gamepage:status.downloading', 'Downloading')} ${Math.ceil(
          percent || 0
        )}%`,
    extracting: t('gamepage:status.extracting', 'Extracting'),
    'syncing-saves': t('gamepage:status.syncingSaves', 'Syncing Saves'),
    moving: t('gamepage:gamecard.moving', 'Moving'),
    repairing: t('gamepage:gamecard.repairing', 'Repairing'),
    installed: `${t('gamepage:status.installed')} ${
      hasCapability(runner, 'hasStoreCatalog') ? size : ''
    }`,
    // D-UAT-09 (21-17): an incomplete steam install (same-session cancel or
    // a startup-surfaced interrupted download, threaded via statusContext —
    // see hasStatus.ts's notInstalled branch) reads as a resumable install,
    // never the generic not-installed copy.
    // quick-260819-ch5: GameLib resumes this itself via
    // resumeInterruptedSteamInstall — the label no longer sends the user to
    // Steam. `gamelib:` prefix is required to cross into the fork-owned
    // namespace from this `TFunction<'gamepage'>`-typed call site.
    notInstalled:
      hasCapability(runner, 'installManagedExternally') &&
      statusContext === 'steam-incomplete'
        ? t('gamelib:steam.status.resumeInstall', 'Resume Install')
        : t('gamepage:status.notinstalled'),
    launching: t('gamepage:status.launching', 'Launching'),
    winetricks: t('gamepage:status.winetricks', 'Applying Winetricks fixes'),
    redist: t(
      'gamepage:status.redist',
      'Installing Redistributables ({{redist}})',
      { redist: statusContext || '' }
    ),
    'drm-setup': t(
      'gamepage:status.drmSetup',
      'Preparing Steam DRM support ({{step}})',
      { step: statusContext || '' }
    ),
    // Phase 59 (D-05): built-in engine download, context carries the percent
    'engine-download': engineDownloadLabel(statusContext, t),
    // quick 261029-ji2: Play is quitting and relaunching Mac Steam so it adopts
    // the install at startup
    'steam-starting': t('gamepage:status.steamStarting', 'Starting Steam')
  }

  return statusMap[status] || t('gamepage:status.notinstalled')
}

const storage = window.localStorage
const nonAvailbleGames = storage.getItem('nonAvailableGames') || '[]'
const nonAvailbleGamesArray = JSON.parse(nonAvailbleGames)

/**
 * The ONE place that mutates `nonAvailbleGamesArray` and persists the
 * result. Removes `appName` if present. Returns `true` if it was present
 * (and thus removed), `false` if there was nothing to do. Extracted from
 * `handleNonAvailableGames`'s `else` branch (quick task 260822-b05) so
 * `reconcileNonAvailableGames`'s not-installed heal branch below can drop an
 * entry without an `isGameAvailable` IPC round-trip.
 */
function dropFromNonAvailableGames(appName: string): boolean {
  const index = nonAvailbleGamesArray.indexOf(appName)
  if (index === -1) return false
  nonAvailbleGamesArray.splice(index, 1)
  storage.setItem('nonAvailableGames', JSON.stringify(nonAvailbleGamesArray))
  return true
}

export async function handleNonAvailableGames(appName: string, runner: Runner) {
  // A nameless entry (the backend's miss stub) is nothing to check: the native channel refuses an empty `appName`, and listing ''
  // would hide nothing real. debug/epic-at-boot: hasStatus reached here with '' for one render after a card adopted such a stub.
  if (!appName) return true

  let gameAvailable: boolean
  try {
    gameAvailable = await window.api.isGameAvailable({
      appName,
      runner
    })
  } catch (error) {
    // A check that could not run says nothing about the files. Failing closed would put an installed game on the hidden list, so the
    // verdict is "available" and the list is left as it was; the rejection is logged, never left unhandled.
    window.api.logError(
      `isGameAvailable failed for ${runner} ${appName}: ${String(error)}`
    )
    return true
  }

  if (!gameAvailable) {
    // Quick 261029-nag: an uninstall deletes the files before the card's
    // is_installed flips, and isGameAvailable is false for a game that is not
    // installed at all. Only list a game the backend still has as installed;
    // otherwise it is mid-uninstall, not missing.
    let stillInstalled = true
    try {
      const fresh = await window.api.getGameInfo(appName, runner)
      stillInstalled = !!fresh?.is_installed
    } catch {
      // Keep the old verdict when the lookup itself fails.
    }
    if (!stillInstalled) {
      dropFromNonAvailableGames(appName)
      return true
    }
    if (!nonAvailbleGamesArray.includes(appName)) {
      nonAvailbleGamesArray.push(appName)
      storage.setItem(
        'nonAvailableGames',
        JSON.stringify(nonAvailbleGamesArray)
      )
    }
  } else {
    dropFromNonAvailableGames(appName)
  }
  return gameAvailable
}

/**
 * Debug session steam-library-22-games-missing (2026-08-21), defect #2 of 2.
 *
 * `handleNonAvailableGames` above is the ONLY writer/remover for the
 * `nonAvailableGames` localStorage list, and its ONLY call site is inside
 * `hasStatus.ts`'s per-GameCard status effect (installed branch). That means
 * an appName pushed onto the list is re-checked (and self-healed, via the
 * `else` branch above) exactly when that game's own GameCard mounts and
 * re-runs the effect — but a game already ON the list is excluded from
 * `libraryToShow` by `filterEngine.isNonAvailableGame` (default
 * `showNonAvailable: 'off'`), so its GameCard never mounts again. Once an
 * entry lands on the list from a false-negative `isGameAvailable()` verdict
 * (defect #1, backend hydration race — see `SteamGame.getGameInfo()`'s
 * persisted-cache fallback in `steam/games.ts`), nothing in the app ever
 * calls `handleNonAvailableGames` for that appName again. The entry is stuck
 * forever, even after the backend race resolves and a real, non-stale
 * `isGameAvailable()` call would now return true.
 *
 * This function is the reconciliation loop that removes that "stuck
 * forever" property. Callers (`Library/index.tsx`) run it against the
 * unfiltered `libraryUnion` on every change -- i.e. from a component that
 * renders regardless of whether any given game is currently excluded, not
 * from the excluded card itself. For every appName currently on the
 * `nonAvailableGames` list that is ALSO present in the union (so we have a
 * `runner` to check it with) there are now TWO independent heal paths (quick
 * task 260822-b05):
 *
 * 1. If the game is now NOT INSTALLED, its list entry is meaningless by
 *    construction -- the list only ever means "an INSTALLED game whose
 *    install_path went missing" (see `handleNonAvailableGames`'s
 *    `!gameAvailable` branch, which is the only writer), and a not-installed
 *    game can never return `true` from `isGameAvailable()` in ANY of the
 *    four runners. Without this branch such an entry was trapped forever:
 *    excluded from the grid, so its GameCard (the only other caller of
 *    `handleNonAvailableGames`) never mounts to re-check it. This branch
 *    drops it via `dropFromNonAvailableGames` directly, skipping the
 *    `isGameAvailable` IPC round-trip entirely -- there is nothing for it to
 *    tell us here. Post-REQ-37-02/D-15, `filterEngine.isNonAvailableGame`
 *    (`filterEngine.ts:241-249`) is just `deps.nonAvailableAppNames.includes(
 *    game.app_name)` -- the list membership test alone, no delisted OR
 *    clause -- so dropping a delisted game's entry here DOES make it
 *    visible again, which is the intended behaviour.
 * 2. Otherwise (still installed), it re-runs the exact same
 *    `handleNonAvailableGames` check GameCard would have run. If the game is
 *    available now, the self-heal branch inside `handleNonAvailableGames`
 *    removes it from the list on this call (via `dropFromNonAvailableGames`,
 *    the same single mutator/persister both heal paths share), same as it
 *    always has for a freshly-mounted card.
 *
 * Deliberately narrow: only re-checks appNames already on the list (usually
 * a handful, never the whole library), so this cannot become a per-render
 * flood of isGameAvailable() IPC calls -- the list only shrinks from here,
 * never grows (the only add path is `handleNonAvailableGames`'s own
 * `!gameAvailable` branch), so repeated invocations converge to a no-op once
 * the race clears.
 *
 * Returns the appNames actually healed (removed from the list) by this
 * call, or `[]` if none. This is NOT just informational: the caller's
 * `engineDeps`/`libraryToShow` derivation re-reads `nonAvailableGames` from
 * localStorage fresh on every `libraryUnion` change (`buildEngineDeps` in
 * `engineWiring.ts`), but THIS render's `engineDeps` was already built from
 * the pre-heal snapshot before this async call resolves -- healing
 * localStorage alone does not, by itself, force a re-render that would
 * pick the correction up. A non-empty return tells the caller a real
 * exclusion changed, so it can force exactly one additional render (see
 * `Library/index.tsx`'s reconciliation effect) rather than waiting on an
 * unrelated future state change to surface the fix.
 */
export async function reconcileNonAvailableGames(
  libraryUnion: GameInfo[]
): Promise<string[]> {
  if (nonAvailbleGamesArray.length === 0) return []

  // Snapshot before the loop -- handleNonAvailableGames mutates
  // nonAvailbleGamesArray in place (splice) as entries self-heal.
  const candidates: string[] = [...nonAvailbleGamesArray]

  const healed = await Promise.all(
    candidates.map(async (appName: string) => {
      const game = libraryUnion.find((g) => g.app_name === appName)
      // Not (yet) in the union -- nothing to reconcile against here; leave
      // it for the next pass rather than guessing a runner.
      if (!game) return null
      // A not-installed game's entry is meaningless by construction (the
      // list only ever means "installed but install_path went missing") and
      // can never self-heal via isGameAvailable -- see the doc comment
      // above. Drop it directly, skipping the IPC round-trip.
      if (!game.is_installed) {
        return dropFromNonAvailableGames(appName) ? appName : null
      }
      const gameAvailable = await handleNonAvailableGames(appName, game.runner)
      return gameAvailable ? appName : null
    })
  )

  return healed.filter((appName): appName is string => appName !== null)
}
