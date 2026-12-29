import useUiState from 'frontend/state/uiState'
import { faExclamationTriangle } from '@fortawesome/free-solid-svg-icons'
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome'
import { useContext, useEffect, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import {
  InfoBox,
  PathSelectionBox,
  SelectField,
  ToggleSwitch
} from 'frontend/components/UI'
import { syncSaves } from 'frontend/helpers'
import { SyncDirection } from 'common/types'
import { ProgressDialog } from 'frontend/components/UI/ProgressDialog'
import SettingsContext from '../../SettingsContext'
import TextWithProgress from 'frontend/components/UI/TextWithProgress'
import { MenuItem } from '@mui/material'
import { reportRowActionFailure } from 'frontend/screens/Game/GamePage/actions/rowAction'

interface Props {
  autoSyncSaves: boolean
  isProton?: boolean
  savesPath: string
  setAutoSyncSaves: (value: boolean) => void
  setSavesPath: (value: string) => void
  winePrefix?: string
  syncCommands: { name: string; value: string }[]
  featureSupported: boolean
}

export default function LegendarySyncSaves({
  savesPath,
  setSavesPath,
  autoSyncSaves,
  setAutoSyncSaves,
  isProton,
  winePrefix,
  syncCommands,
  featureSupported
}: Props) {
  const [isSyncing, setIsSyncing] = useState(false)
  const [isLoading, setLoading] = useState(false)
  const [syncType, setSyncType] = useState<SyncDirection>('--skip-upload')
  const [manuallyOutput, setManuallyOutput] = useState<string[]>([])
  const [manuallyOutputShow, setManuallyOutputShow] = useState<boolean>(false)
  // Every Retry adds one. The last one a lookup served is kept beside it, so
  // ending a Retry, answered or failed, never starts another lookup.
  const [attempt, setAttempt] = useState(0)
  const servedAttempt = useRef(0)
  const { t } = useTranslation()
  const platform = useUiState((s) => s.platform)
  const isWin = platform === 'win32'
  const { appName } = useContext(SettingsContext)

  useEffect(() => {
    const setDefaultSaveFolder = async () => {
      const retry = attempt !== servedAttempt.current
      servedAttempt.current = attempt
      if (savesPath.length && !retry) {
        return
      }
      setLoading(true)
      try {
        const newSavePath = (await window.api.getDefaultSavePath(
          appName,
          'legendary',
          []
        )) as string

        setSavesPath(newSavePath)
      } catch (error) {
        // The folder is only written by an answer.
        reportRowActionFailure({
          action: 'getDefaultSavePath',
          appName,
          error
        })
      }
      setLoading(false)
    }
    if (featureSupported) void setDefaultSaveFolder()
  }, [winePrefix, isProton, attempt])

  async function handleSync() {
    setIsSyncing(true)

    await syncSaves(savesPath, appName, 'legendary', syncType).then(
      (response: string) => {
        setManuallyOutput(response.split('\n'))
        setManuallyOutputShow(true)
      }
    )
    setIsSyncing(false)
  }

  if (!featureSupported) {
    return (
      <div className="defaults-hint">
        <FontAwesomeIcon icon={faExclamationTriangle} color={'yellow'} />
        {t(
          'settings.saves.not_supported',
          'This game does not support Cloud Saves.'
        )}
      </div>
    )
  }

  return (
    <>
      {manuallyOutputShow && (
        <ProgressDialog
          title={'Sync-Saves'}
          progress={manuallyOutput}
          showCloseButton={true}
          onClose={() => {
            setManuallyOutputShow(false)
          }}
          hideProgress
        />
      )}
      <div className="defaults-hint">
        <FontAwesomeIcon icon={faExclamationTriangle} color={'yellow'} />
        {t(
          'settings.saves.warning',
          'Cloud Saves feature is in Beta, please backup your saves before syncing (in case something goes wrong)'
        )}
      </div>
      {isLoading ? (
        <TextWithProgress
          text={t(
            'info.save-sync.searching',
            'Trying to detect the correct save folder (click to cancel)'
          )}
          onClick={() => setLoading(false)}
        />
      ) : (
        <>
          <PathSelectionBox
            htmlId="inputSavePath"
            type="directory"
            onPathChange={setSavesPath}
            path={savesPath}
            placeholder={t('setting.savefolder.placeholder')}
            pathDialogTitle={t('box.sync.title')}
            canEditPath={!isSyncing}
            afterInput={
              <span
                role={'button'}
                onClick={() => setAttempt((previous) => previous + 1)}
                className="smallMessage"
              >
                {savesPath
                  ? t(
                      'setting.savefolder.warning',
                      'Please check twice if the path is correct (click to retry)'
                    )
                  : t(
                      'setting.savefolder.not-found',
                      'Save folder not found, please select it manually (click to retry)'
                    )}
              </span>
            }
          />

          <SelectField
            label={t('setting.manualsync.title')}
            htmlId="selectSyncType"
            onChange={(event) =>
              setSyncType(event.target.value as SyncDirection)
            }
            value={syncType}
            disabled={!savesPath.length}
            extraClass="rightButtons"
            // style={{ marginRight: '12px' }}
            afterSelect={
              <button
                data-testid="setSync"
                onClick={async () => handleSync()}
                disabled={isSyncing || !savesPath.length}
                className={`button is-small ${
                  isSyncing ? 'is-primary' : 'settings'
                }`}
              >
                {`${
                  isSyncing
                    ? t('setting.manualsync.syncing')
                    : t('setting.manualsync.sync')
                }`}
              </button>
            }
          >
            {syncCommands.map((el, i) => (
              <MenuItem value={el.value} key={i}>
                {el.name}
              </MenuItem>
            ))}
          </SelectField>
          <ToggleSwitch
            htmlId="autosync"
            value={autoSyncSaves}
            disabled={!savesPath.length}
            handleChange={() => setAutoSyncSaves(!autoSyncSaves)}
            title={t('setting.autosync')}
          />
          <InfoBox text="infobox.help">
            <ul>
              <li>{t('help.sync.part1')}</li>
              {!isWin && <li>{t('help.sync.part2')}</li>}
              <li>{t('help.sync.part3')}</li>
              <li>{t('help.sync.part4')}</li>
            </ul>
          </InfoBox>
        </>
      )}
    </>
  )
}
