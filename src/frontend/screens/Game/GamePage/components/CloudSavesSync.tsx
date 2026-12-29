import { useContext, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Menu, MenuItem } from '@mui/material'
import { hasCapability, isStore } from 'common/storeCapabilities'
import type { GameInfo, SyncDirection } from 'common/types'
import InfoIcon from 'frontend/components/UI/InfoIcon'
import useSetting from 'frontend/hooks/useSetting'
import { syncSaves } from 'frontend/helpers'
import useUiState from 'frontend/state/uiState'
import GameContext from '../../GameContext'
import {
  cloudSavesValue,
  executeCloudSync,
  needsForceConfirm,
  useCloudSavePaths
} from '../actions/cloudSync'
import type {
  InstallActionGate,
  InstallActionId
} from '../actions/installActionGates'
import { useRowAction } from '../actions/rowAction'
import { FactAction, FactRow } from './InstallTab/FactRow'
import { gateReasonText } from './InstallTab/gateReasonText'

interface Props {
  gameInfo: GameInfo
  gates: Record<InstallActionId, InstallActionGate>
}

/**
 * Phase 100 (D-03, D-21): the Cloud saves fact. Its value reads the state that
 * exists today (Syncing…, Auto-sync on, Manual or Unsupported), [Sync now ▾]
 * opens the four sync commands on click only, and [Open saves folder] opens the
 * folder. Force download and force upload keep their overwrite confirmation
 * (T-100-14). A sync the renderer sees reject shows fixed text under the row
 * with Retry instead of an error dialog (D-12, D-18); the raw error reaches
 * only the log.
 *
 * A saves folder nobody has worked out is looked up on click (G-100-8), and
 * [Open saves folder] reads busy while it looks (WR-13). A lookup that found
 * nothing says so in the row; one that errored says the lookup failed, in the
 * row that asked, and greys nothing out (WR-14). Retry repeats what was asked.
 * "Syncing saves failed" means a sync ran, and its Retry repeats that sync under
 * the same gate as Sync now (D-11), whatever the row was asked for since.
 */
const CloudSavesSync = ({ gameInfo, gates }: Props) => {
  const { t } = useTranslation('gamelib')
  const { t: tCommon } = useTranslation()
  const { t: tGamepage } = useTranslation('gamepage')
  const { gameSettings, is } = useContext(GameContext)
  const showDialogModal = useUiState((s) => s.showDialogModal)
  const syncRow = useRowAction('syncSaves', gameInfo.app_name)
  const openRow = useRowAction('openSavesFolder', gameInfo.app_name)

  const [autoSyncSaves] = useSetting('autoSyncSaves', false)
  const paths = useCloudSavePaths(gameInfo.app_name, gameInfo.runner)

  const [anchorEl, setAnchorEl] = useState<null | HTMLElement>(null)
  // What this row last asked for without finding a folder. 'lookup' is a Retry
  // of a miss another row reported.
  const [lastAttempt, setLastAttempt] = useState<
    SyncDirection | 'open' | 'lookup' | null
  >(null)
  // The last sync asked for, which is what a failed sync's Retry repeats.
  const [lastSync, setLastSync] = useState<SyncDirection | null>(null)

  if (!gameSettings) return null
  if (!gameInfo.is_installed) return null
  if (!hasCapability(gameInfo.runner, 'hasStoreCatalog')) return null
  if (!gameInfo.cloud_save_enabled) return null

  const { runner } = gameInfo
  const label = t('gamelib:gamepage.installTab.cloudSaves.label', 'Cloud saves')
  const supported = !is.linuxNative

  if (!supported) {
    return (
      <FactRow label={label} className="fact--withHelp">
        {tGamepage('cloud_save_unsupported', 'Unsupported')}
        <InfoIcon
          text={tGamepage(
            'help.cloud_save_unsupported',
            'This game does not support cloud saves. This information is provided by the game developers. Some games do implement their own cloud save system'
          )}
        />
      </FactRow>
    )
  }

  const isSyncing = syncRow.phase === 'busy' || is.syncing
  const value = cloudSavesValue({
    supported,
    isSyncing,
    autoSync: autoSyncSaves
  })
  const valueText = {
    unsupported: tGamepage('cloud_save_unsupported', 'Unsupported'),
    syncing: t('gamelib:gamepage.installTab.cloudSaves.syncing', 'Syncing…'),
    auto: t('gamelib:gamepage.installTab.cloudSaves.auto', 'Auto-sync on'),
    manual: t('gamelib:gamepage.installTab.cloudSaves.manual', 'Manual')
  }[value]

  const pathMissing = paths.missing

  const reasonFor = (gate: InstallActionGate) =>
    gate.reason ? gateReasonText(gate.reason, t) : undefined

  const closeMenu = () => setAnchorEl(null)

  const runSync = (syncType: SyncDirection) => {
    setLastAttempt(syncType)
    setLastSync(syncType)
    return syncRow.run(async () => {
      const found = await paths.ensure()
      // No sync ran, so this is the folder's failure and not the sync's.
      if (!found.found) return
      setLastAttempt(null)
      await executeCloudSync({
        appName: gameInfo.app_name,
        runner,
        syncType,
        savesPath: found.savesPath,
        gogSaves: found.gogSaves,
        syncSaves
      })
    })
  }

  const handleSync = (syncType: SyncDirection) => {
    closeMenu()
    if (needsForceConfirm(syncType)) {
      showDialogModal({
        title: tGamepage('box.warning.title', 'Warning'),
        message:
          syncType === '--force-upload'
            ? tGamepage(
                'box.sync.force_upload_warning',
                'Cloud saves will be overwritten. Do you want to proceed?'
              )
            : tGamepage(
                'box.sync.force_download_warning',
                'Local saves will be erased. Do you want to proceed?'
              ),
        buttons: [
          {
            text: tGamepage('box.yes'),
            onClick: () => runSync(syncType)
          },
          {
            text: tGamepage('box.no'),
            onClick: () => null // Close handled by dialog
          }
        ]
      })
      return
    }
    return runSync(syncType)
  }

  const handleOpenFolder = () => {
    setLastAttempt('open')
    return openRow.run(async () => {
      const found = await paths.ensure()
      if (!found.found) return
      // A later miss from the Auto-sync row is not this row's to report.
      setLastAttempt(null)
      if (isStore(runner, 'gog')) {
        found.gogSaves.forEach((save) => {
          window.api.openFolder(save.location)
        })
      } else {
        window.api.openFolder(found.savesPath)
      }
    })
  }

  const lookUpAlone = () => {
    setLastAttempt('lookup')
    return openRow.run(async () => {
      if ((await paths.ensure()).found) setLastAttempt(null)
    })
  }

  const retryLabel = t('gamelib:gamepage.installTab.retry', 'Retry')
  // Retry follows the gate of a sync it would repeat (D-11).
  const retriesSync =
    lastAttempt !== null && lastAttempt !== 'open' && lastAttempt !== 'lookup'
  const retryFolder = () => {
    if (lastAttempt === 'open') void handleOpenFolder()
    else if (retriesSync) void handleSync(lastAttempt)
    else void lookUpAlone()
  }

  // Nothing found shows whoever asked; an errored lookup only where it was asked.
  const folderMiss =
    paths.miss === 'none' || lastAttempt !== null ? paths.miss : undefined

  // Hidden while an attempt runs, so Retry cannot start a second one.
  const folderFailure =
    folderMiss && syncRow.phase !== 'busy' && openRow.phase !== 'busy'
      ? {
          message:
            folderMiss === 'none'
              ? t(
                  'gamelib:gamepage.installTab.cloudSaves.noFolder',
                  "GameLib couldn't find this game's saves folder. Set one in ⚙ → Cloud Saves Sync."
                )
              : t(
                  'gamelib:gamepage.installTab.cloudSaves.lookupFailed',
                  "Looking for this game's saves folder failed. Details are in the log."
                ),
          retryLabel,
          onRetry: retryFolder,
          retryDisabled: retriesSync && gates.syncNow.disabled,
          retryDisabledReason: reasonFor(gates.syncNow)
        }
      : undefined
  // Stays while the folder opens: only another sync replaces it.
  const syncFailure =
    syncRow.phase === 'failed'
      ? {
          message: t(
            'gamelib:gamepage.installTab.cloudSaves.failed',
            'Syncing saves failed. Details are in the log.'
          ),
          retryLabel,
          onRetry: () => {
            if (!lastSync) return
            void handleSync(lastSync)
          },
          retryDisabled: gates.syncNow.disabled,
          retryDisabledReason: reasonFor(gates.syncNow)
        }
      : undefined

  const syncCommands: { name: string; value: SyncDirection }[] = [
    { name: tCommon('setting.manualsync.download'), value: '--skip-upload' },
    { name: tCommon('setting.manualsync.upload'), value: '--skip-download' },
    {
      name: tCommon('setting.manualsync.forcedownload'),
      value: '--force-download'
    },
    { name: tCommon('setting.manualsync.forceupload'), value: '--force-upload' }
  ]

  return (
    <>
      <FactRow
        label={label}
        failure={folderFailure ?? syncFailure}
        actions={
          <>
            {gates.syncNow.show && (
              <FactAction
                label={t(
                  'gamelib:gamepage.installTab.cloudSaves.syncNow',
                  'Sync now ▾'
                )}
                busy={isSyncing}
                busyLabel={t(
                  'gamelib:gamepage.installTab.cloudSaves.syncing',
                  'Syncing…'
                )}
                disabled={gates.syncNow.disabled || pathMissing}
                disabledReason={
                  reasonFor(gates.syncNow) ??
                  (pathMissing
                    ? t(
                        'gamelib:gamepage.installTab.cloudSaves.needsFolder',
                        'Set a saves folder in ⚙ → Cloud Saves Sync first.'
                      )
                    : undefined)
                }
                onClick={(event) => setAnchorEl(event.currentTarget)}
              />
            )}
            {gates.openSaves.show && (
              <FactAction
                label={t(
                  'gamelib:gamepage.installTab.cloudSaves.openFolder',
                  'Open saves folder'
                )}
                busy={openRow.phase === 'busy'}
                busyLabel={t(
                  'gamelib:gamepage.installTab.autoSync.finding',
                  'Finding saves folder…'
                )}
                disabled={gates.openSaves.disabled || pathMissing}
                disabledReason={
                  pathMissing
                    ? t(
                        'gamelib:gamepage.installTab.cloudSaves.needsFolder',
                        'Set a saves folder in ⚙ → Cloud Saves Sync first.'
                      )
                    : reasonFor(gates.openSaves)
                }
                onClick={handleOpenFolder}
              />
            )}
          </>
        }
      >
        {valueText}
      </FactRow>
      <Menu
        id="cloudSavesSyncMenu"
        anchorEl={anchorEl}
        open={Boolean(anchorEl)}
        onClose={closeMenu}
        anchorOrigin={{ vertical: 'bottom', horizontal: 'left' }}
        transformOrigin={{ vertical: 'top', horizontal: 'left' }}
      >
        {syncCommands.map((command) => (
          <MenuItem
            key={command.value}
            divider={command.value === '--skip-download'}
            onClick={() => handleSync(command.value)}
            disabled={pathMissing || isSyncing}
          >
            {command.name}
          </MenuItem>
        ))}
      </Menu>
    </>
  )
}

export default CloudSavesSync
