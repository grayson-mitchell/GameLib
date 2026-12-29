import useUiState from 'frontend/state/uiState'
import { useContext, useEffect, useState } from 'react'
import type { SyncDirection } from 'common/types'
import { GOGCloudSavesLocation } from 'common/types/gog'
import {
  InfoBox,
  PathSelectionBox,
  SelectField,
  ToggleSwitch
} from 'frontend/components/UI'
import { useTranslation } from 'react-i18next'
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome'
import { faExclamationTriangle } from '@fortawesome/free-solid-svg-icons'
import { ProgressDialog } from 'frontend/components/UI/ProgressDialog'
import SettingsContext from '../../SettingsContext'
import TextWithProgress from 'frontend/components/UI/TextWithProgress'
import { MenuItem } from '@mui/material'
import { reportRowActionFailure } from 'frontend/screens/Game/GamePage/actions/rowAction'

interface Props {
  gogSaves: GOGCloudSavesLocation[]
  setGogSaves: (saves: GOGCloudSavesLocation[]) => void
  autoSyncSaves: boolean
  setAutoSyncSaves: (value: boolean) => void
  syncCommands: { name: string; value: string }[]
  featureSupported: boolean
  isLinuxNative: boolean
}

export default function GOGSyncSaves({
  gogSaves,
  setGogSaves,
  autoSyncSaves,
  setAutoSyncSaves,
  syncCommands,
  featureSupported,
  isLinuxNative
}: Props) {
  const [isLoading, setIsLoading] = useState(true)
  const [isSyncing, setIsSyncing] = useState(false)
  const [syncType, setSyncType] = useState<SyncDirection>('--skip-upload')
  const [manuallyOutput, setManuallyOutput] = useState<string[]>([])
  const [manuallyOutputShow, setManuallyOutputShow] = useState<boolean>(false)
  // 0 is the first look; every Retry adds one.
  const [attempt, setAttempt] = useState(0)

  const { t } = useTranslation()

  const platform = useUiState((s) => s.platform)
  const isWin = platform === 'win32'

  const { appName } = useContext(SettingsContext)

  useEffect(() => {
    const getLocations = async () => {
      setIsLoading(true)
      // For some reason, some games returns an empty array and this makes the input to not be shown.
      const blank: GOGCloudSavesLocation[] = [{ name: '', location: '' }]
      try {
        // The backend keeps a location that already has a path, so a Retry
        // passes none to look again. The setting is only written by an answer.
        const locations = (await window.api.getDefaultSavePath(
          appName,
          'gog',
          attempt === 0 ? gogSaves : []
        )) as GOGCloudSavesLocation[]

        setGogSaves(locations.length === 0 ? blank : locations)
      } catch (error) {
        reportRowActionFailure({
          action: 'getDefaultSavePath',
          appName,
          error
        })
        // Never write over a folder that is set. With none, the blank one
        // gives the user a field to pick it by hand.
        if (gogSaves.length === 0) setGogSaves(blank)
      }
      setIsSyncing(false)
      setIsLoading(false)
    }
    if (featureSupported && !isLinuxNative) void getLocations()
  }, [attempt])

  const handleRetry = () => setAttempt((previous) => previous + 1)

  const handleSync = async () => {
    setIsSyncing(true)

    await window.api
      .syncGOGSaves(gogSaves, appName, syncType)
      .then(async (stderr) => {
        setManuallyOutput(stderr.split('\n'))
        setManuallyOutputShow(true)
      })

    setIsSyncing(false)
  }

  if (isLinuxNative || !featureSupported) {
    return (
      <div style={{ color: 'red' }}>
        {isLinuxNative &&
          t(
            'settings.saves.gog_linux_native_warning',
            "Linux native games do not support GOG's Cloud Saves feature. Use the Windows version instead."
          )}
        <br />
        {!featureSupported &&
          t(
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
          onClick={() => setIsLoading(false)}
        />
      ) : (
        <>
          {gogSaves.map((value, index) => (
            <div key={`saves-${value.name}`} style={{ width: '100%' }}>
              <PathSelectionBox
                type="directory"
                htmlId="inputSavePath"
                placeholder={t('setting.savefolder.placeholder')}
                path={value.location}
                canEditPath={!isSyncing}
                onPathChange={(path) => {
                  const saves = [...gogSaves]
                  saves[index] = {
                    name: value.name,
                    location: path
                  }
                  setGogSaves(saves)
                }}
                pathDialogTitle={t('box.sync.title')}
                afterInput={
                  <span
                    role={'button'}
                    className="smallMessage"
                    onClick={() => handleRetry()}
                  >
                    {gogSaves.length >= 1 && value.location.length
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
            </div>
          ))}

          <SelectField
            label={t('setting.manualsync.title')}
            htmlId="selectSyncType"
            onChange={(event) =>
              setSyncType(event.target.value as SyncDirection)
            }
            value={syncType}
            disabled={!gogSaves.every((value) => value.location.length)}
            extraClass="rightButtons"
            // style={{ marginRight: '12px' }}
            afterSelect={
              <button
                data-testid="setSync"
                onClick={async () => handleSync()}
                disabled={
                  isSyncing || !gogSaves.every((value) => value.location.length)
                }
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
            disabled={!gogSaves.every((value) => value.name.length)}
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
