import { useContext, useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { hasCapability } from 'common/storeCapabilities'
import type { GameInfo } from 'common/types'
import useSetting from 'frontend/hooks/useSetting'
import GameContext from '../../../GameContext'
import { toggleShortcuts } from '../../actions/shortcutsToggle'
import { useCloudSavePaths } from '../../actions/cloudSync'
import { optimisticChecked } from '../../actions/rowAction'
import { useSteamShortcut } from '../../actions/useSteamShortcut'
import RunsForMeToggle from '../RunsForMeToggle'
import { SwitchRow } from './SwitchRow'

interface Props {
  gameInfo: GameInfo
  platform: string
}

/**
 * Phase 100 (D-01): the "Library & integration" group of the Install tab.
 * Shortcuts, Auto-sync saves and Show in Steam live here, with Runs for me first
 * on macOS. A game that is not installed shows Show in Steam alone; the group
 * renders only when a row applies.
 *
 * A switch moves at once and pulses inside the row while its call is pending,
 * then settles on the backend's answer (D-24). A failure or a contradicting
 * answer snaps it back and shows fixed text with a Retry link (D-12, D-18). The
 * raw error only reaches the log.
 *
 * Turning Auto-sync on moves the switch at once, then looks the saves folder up
 * if none is saved (G-100-8). A miss puts the switch back where it was before the
 * attempt, so launch never auto-syncs an empty folder list and a Retry never
 * turns off a setting that was already on. Only a lookup that finished and found
 * nothing greys the switch, and only while it is off, so it can always be
 * switched off (WR-14).
 */
const IntegrationRows = ({ gameInfo, platform }: Props) => {
  const { t } = useTranslation('gamelib')
  const { app_name: appName, runner } = gameInfo
  const isInstalled = Boolean(gameInfo.is_installed)
  const { is } = useContext(GameContext)

  const [autoSyncSaves, setAutoSyncSaves] = useSetting('autoSyncSaves', false)
  const paths = useCloudSavePaths(appName, runner)
  const [autoSyncBusy, setAutoSyncBusy] = useState(false)
  // Set when this switch's own lookup missed: the failure and its Retry belong
  // to the row that asked.
  const [autoSyncAsked, setAutoSyncAsked] = useState(false)

  const [hasShortcuts, setHasShortcuts] = useState(false)
  const [shortcutsBusy, setShortcutsBusy] = useState(false)
  const [shortcutsFailed, setShortcutsFailed] = useState(false)
  const [shortcutsPending, setShortcutsPending] = useState<boolean | null>(null)
  const [macDesktopShortcuts, setMacDesktopShortcuts] = useState(false)

  // Steam games are already in Steam; every other runner can be added as a
  // non-Steam shortcut, installed or not.
  const canShowInSteam = hasCapability(runner, 'canAddSteamShortcut')
  const {
    addedToSteam,
    steamChecked,
    steamRefresh,
    steamFailed,
    handleAddToSteam
  } = useSteamShortcut(appName, runner, canShowInSteam)

  useEffect(() => {
    if (!isInstalled) return
    let cancelled = false
    window.api
      .shortcutsExists(appName, runner)
      .then((exists) => {
        if (!cancelled) setHasShortcuts(exists)
      })
      .catch((error) => {
        window.api.logError(`shortcutsExists failed for ${appName}: ${error}`)
      })
    return () => {
      cancelled = true
    }
  }, [isInstalled, appName, runner])

  // Read once, for the macOS shortcut label alone.
  useEffect(() => {
    if (platform !== 'darwin') return
    let cancelled = false
    window.api
      .requestAppSettings()
      .then((settings) => {
        if (!cancelled) {
          setMacDesktopShortcuts(settings.addDesktopShortcuts === true)
        }
      })
      .catch((error) => {
        window.api.logError(
          `requestAppSettings failed for the shortcut label: ${error}`
        )
      })
    return () => {
      cancelled = true
    }
  }, [platform])

  if (!isInstalled && !canShowInSteam) return null

  const handleShortcuts = () =>
    toggleShortcuts({
      hasShortcuts,
      appName,
      runner,
      setHasShortcuts,
      setBusy: setShortcutsBusy,
      setFailed: setShortcutsFailed,
      setPending: setShortcutsPending
    })

  const enableAutoSync = async () => {
    const previous = autoSyncSaves
    setAutoSyncSaves(true)
    setAutoSyncAsked(false)
    setAutoSyncBusy(true)
    try {
      if (!(await paths.ensure()).found) {
        setAutoSyncSaves(previous)
        setAutoSyncAsked(true)
      }
    } finally {
      setAutoSyncBusy(false)
    }
  }

  const toggleAutoSync = async () => {
    if (autoSyncSaves) {
      setAutoSyncSaves(false)
      setAutoSyncAsked(false)
      return
    }
    await enableAutoSync()
  }

  // What `addShortcut(appName, runner, true)` writes per OS: one .app in
  // ~/Applications on macOS, plus a Desktop link when the user has "Add desktop
  // shortcuts automatically" on, and the label says so (G-100-11); a Desktop and
  // a Start Menu .lnk on Windows; a Desktop and an applications .desktop on Linux.
  const shortcutsLabel =
    platform === 'darwin'
      ? macDesktopShortcuts
        ? t(
            'gamepage.installTab.shortcuts.macDesktopLabel',
            'Applications & Desktop shortcut'
          )
        : t('gamepage.installTab.shortcuts.macLabel', 'Applications shortcut')
      : platform === 'win32'
        ? t(
            'gamepage.installTab.shortcuts.windowsLabel',
            'Desktop & Start menu shortcuts'
          )
        : t(
            'gamepage.installTab.shortcuts.linuxLabel',
            'Desktop & app menu shortcuts'
          )

  // D-03: Auto-sync is its own switch, not part of the Cloud saves row.
  const showAutoSync =
    hasCapability(runner, 'supportsCloudSaves') &&
    Boolean(gameInfo.cloud_save_enabled) &&
    !is.linuxNative
  const autoSyncNeedsFolder = paths.missing && !autoSyncSaves

  // From the confirmed value, not the shown one: the shown value is already the
  // target while the call runs, so it would read "Adding…" while turning off.
  const busyLabel = hasShortcuts
    ? t('gamepage.installTab.switch.removing', 'Removing…')
    : t('gamepage.installTab.switch.adding', 'Adding…')

  const steamBusyLabel = addedToSteam
    ? t('gamepage.installTab.switch.removing', 'Removing…')
    : t('gamepage.installTab.switch.adding', 'Adding…')

  const showInSteamRow = canShowInSteam && (
    <SwitchRow
      id="installTabShowInSteam"
      label={t('gamepage.installTab.showInSteam.label', 'Show in Steam')}
      description={t(
        'gamepage.installTab.showInSteam.description',
        'Adds a non-Steam shortcut, so the game appears in Big Picture and on Steam Deck.'
      )}
      checked={steamChecked}
      busy={steamRefresh}
      busyLabel={steamBusyLabel}
      failure={
        steamFailed && !steamRefresh
          ? {
              message: t(
                'gamepage.installTab.showInSteam.failed',
                "Couldn't update the Steam shortcut. Details are in the log."
              ),
              retryLabel: t('gamepage.installTab.retry', 'Retry'),
              onRetry: handleAddToSteam
            }
          : undefined
      }
      onToggle={handleAddToSteam}
    />
  )

  return (
    <section className="installGroup">
      <h3 className="installGroup__title">
        {t('gamepage.installTab.libraryGroup', 'Library & integration')}
      </h3>
      {isInstalled && <RunsForMeToggle gameInfo={gameInfo} />}
      {isInstalled && showAutoSync && (
        <SwitchRow
          id="installTabAutoSync"
          label={t('gamepage.installTab.autoSync.label', 'Auto-sync saves')}
          description={t(
            'gamepage.installTab.autoSync.description',
            'Downloads your saves before you play and uploads them when you quit.'
          )}
          checked={autoSyncSaves}
          busy={autoSyncBusy}
          busyLabel={t(
            'gamepage.installTab.autoSync.finding',
            'Finding saves folder…'
          )}
          disabled={autoSyncNeedsFolder}
          disabledReason={
            autoSyncNeedsFolder
              ? t(
                  'gamepage.installTab.autoSync.needsFolder',
                  'Set a saves folder in ⚙ → Cloud Saves Sync first.'
                )
              : undefined
          }
          failure={
            autoSyncAsked && paths.miss && !autoSyncBusy
              ? {
                  message:
                    paths.miss === 'none'
                      ? t(
                          'gamepage.installTab.cloudSaves.noFolder',
                          "GameLib couldn't find this game's saves folder. Set one in ⚙ → Cloud Saves Sync."
                        )
                      : t(
                          'gamepage.installTab.cloudSaves.lookupFailed',
                          "Looking for this game's saves folder failed. Details are in the log."
                        ),
                  retryLabel: t('gamepage.installTab.retry', 'Retry'),
                  onRetry: enableAutoSync
                }
              : undefined
          }
          onToggle={toggleAutoSync}
        />
      )}
      {isInstalled && (
        <SwitchRow
          id="installTabShortcuts"
          label={shortcutsLabel}
          description={t(
            'gamepage.installTab.shortcuts.description',
            'Opens the game without opening GameLib first.'
          )}
          checked={optimisticChecked(hasShortcuts, shortcutsPending)}
          busy={shortcutsBusy}
          busyLabel={busyLabel}
          failure={
            shortcutsFailed && !shortcutsBusy
              ? {
                  message: t(
                    'gamepage.installTab.shortcuts.failed',
                    "Couldn't update the shortcuts. Details are in the log."
                  ),
                  retryLabel: t('gamepage.installTab.retry', 'Retry'),
                  onRetry: handleShortcuts
                }
              : undefined
          }
          onToggle={handleShortcuts}
        />
      )}
      {showInSteamRow}
    </section>
  )
}

export default IntegrationRows
