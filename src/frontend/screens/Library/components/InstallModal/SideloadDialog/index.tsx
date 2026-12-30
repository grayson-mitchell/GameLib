import { isStore } from 'common/storeCapabilities'
import './index.scss'
import short from 'short-uuid'
import { faSpinner, faSearch } from '@fortawesome/free-solid-svg-icons'
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome'
import { InstallPlatform, WineInstallation, GameInfo } from 'common/types'
import {
  CachedImage,
  TextInputField,
  PathSelectionBox,
  ToggleSwitch,
  InfoBox,
  SteamGridDBPicker,
  WarningMessage
} from 'frontend/components/UI'
import { DialogContent, DialogFooter } from 'frontend/components/UI/Dialog'
import {
  getGameInfo,
  getGameSettings,
  removeSpecialcharacters,
  writeConfig
} from 'frontend/helpers'
import React, { useEffect, useState } from 'react'
import { Trans, useTranslation } from 'react-i18next'
import { AvailablePlatforms } from '..'
import { engineInstallConfig } from '../WineSelector/engineInstallChoice'
import { settingsSaveFailedDialog } from '../settingsSaveFailed'
import fallbackImage from 'frontend/assets/gamelib_card.svg?url'
import useLibraryState from 'frontend/state/libraryState'
import useUiState from 'frontend/state/uiState'
import useOpenDialog from 'frontend/hooks/useOpenDialog'
import classNames from 'classnames'
import axios from 'axios'
import { NavLink, useNavigate } from 'react-router-dom'
import TextInputWithIconField from 'frontend/components/UI/TextInputWithIconField'
import Folder from '@mui/icons-material/Folder'
import { fileFilters, localImageFilters } from './filters'
import {
  callOrDeclare,
  STEAMGRIDDB_FEATURE,
  STEAMGRIDDB_CHANNEL_BY_MEMBER,
  DEFERRAL_D03
} from 'frontend/helpers/declaredUnavailable'

type Props = {
  availablePlatforms: AvailablePlatforms
  winePrefix: string
  wineVersion: WineInstallation | undefined
  children: React.ReactNode
  platformToInstall: InstallPlatform
  backdropClick: () => void
  appName?: string
  /** Phase 61 D-17: engine id chosen on macOS; replaces the Wine picker. */
  engineOverride?: string
  title: string
  setTitle: (title: string) => void
}

export default function SideloadDialog({
  availablePlatforms,
  backdropClick,
  winePrefix,
  wineVersion,
  platformToInstall,
  children,
  appName,
  engineOverride,
  title,
  setTitle
}: Props) {
  const { t, i18n } = useTranslation('gamepage')
  const { t: tGamelib } = useTranslation('gamelib')
  const [selectedExe, setSelectedExe] = useState('')
  const [gameUrl, setGameUrl] = useState('')
  const [customUserAgent, setCustomUserAgent] = useState('')
  const [launchFullScreen, setLaunchFullScreen] = useState(false)
  const [imageUrl, setImageUrl] = useState('')
  const [heroUrl, setHeroUrl] = useState('')
  const [searching, setSearching] = useState(false)
  const [imageLoading, setImageLoading] = useState(false)
  const [app_name, setApp_name] = useState(appName ?? '')
  const [runningSetup, setRunningSetup] = useState(false)
  const [gameInfo, setGameInfo] = useState<Partial<GameInfo>>({})
  const [addingApp, setAddingApp] = useState(false)
  const [sgdbTarget, setSgdbTarget] = useState<'cover' | 'square' | null>(null)
  const [hasSgdbKey, setHasSgdbKey] = useState(false)
  // True once the hasApiKey probe declines under Tauri -- the "has key" answer is then
  // UNKNOWN-AND-UNAVAILABLE rather than false, so neither the search affordance nor the "set an
  // API key" prompt render (both would be false claims about backend state).
  const [sgdbUnavailable, setSgdbUnavailable] = useState(false)
  const editMode = Boolean(appName)

  const refreshLibrary = useLibraryState((s) => s.refreshLibrary)
  const platform = useUiState((s) => s.platform)
  const showDialogModal = useUiState((s) => s.showDialogModal)
  const openDialog = useOpenDialog()
  const navigate = useNavigate()
  const goToAdvancedSettings = () => {
    backdropClick()
    navigate('/settings/advanced')
  }

  function handleTitle(value: string) {
    value = removeSpecialcharacters(value)
    setTitle(value)
  }

  const appPlatform = gameInfo.install?.platform || platformToInstall

  useEffect(() => {
    const checkSgdbKey = async () => {
      const result = await callOrDeclare({
        channel: STEAMGRIDDB_CHANNEL_BY_MEMBER.hasApiKey,
        feature: STEAMGRIDDB_FEATURE,
        deferral: DEFERRAL_D03,
        call: () => window.api.steamgriddb.hasApiKey()
      })
      if (!result.ok) {
        setSgdbUnavailable(true)
        return
      }
      setHasSgdbKey(result.value)
    }
    void checkSgdbKey()

    if (appName) {
      void getGameInfo(appName, 'sideload').then((info) => {
        if (!info || !isStore(info, 'sideload')) {
          return
        }
        setGameInfo(info)
        const {
          art_cover,
          art_square,
          install: { executable, platform },
          title,
          browserUrl,
          customUserAgent,
          launchFullScreen
        } = info

        if (executable && platform) {
          setSelectedExe(executable)
        }

        if (browserUrl) {
          setGameUrl(browserUrl)
        }

        if (customUserAgent) {
          setCustomUserAgent(customUserAgent)
        }

        console.log(launchFullScreen)
        if (launchFullScreen !== undefined) {
          setLaunchFullScreen(launchFullScreen)
        }

        setTitle(title)
        setImageUrl(art_square || '')
        setHeroUrl(art_cover && art_cover !== art_square ? art_cover : '')
      })
    } else {
      setApp_name(short.generate().toString())
    }
  }, [])

  async function searchImage() {
    if (hasSgdbKey) {
      setSgdbTarget('square')
      return
    }
    setSearching(true)

    try {
      const response = await axios.get(
        `https://steamgrid.usebottles.com/api/search/${title}`,
        { timeout: 3500 }
      )

      if (response.status === 200) {
        const steamGridImage = response.data as string

        if (steamGridImage && steamGridImage.startsWith('http')) {
          setImageUrl(steamGridImage)
        }
      } else {
        throw new Error('Fetch failed')
      }
    } catch (error) {
      window.api.logError(`${error}`)
    } finally {
      setSearching(false)
    }
  }

  async function handleSelectLocalImage(target: 'cover' | 'square') {
    const path = await openDialog({
      buttonLabel: t('box.select.button', 'Select'),
      properties: ['openFile'],
      title: t('box.select.image', 'Select Image'),
      filters: localImageFilters(tGamelib)
    })

    if (!path) return
    if (target === 'cover') setHeroUrl(`file://${path}`)
    else setImageUrl(`file://${path}`)
  }

  function reportSaveFailed(error: unknown) {
    window.api.logError(
      `Sideload: saving the settings failed: ${String(error)}`
    )
    showDialogModal(settingsSaveFailedDialog(title, tGamelib))
  }

  async function handleInstall(): Promise<void> {
    setAddingApp(true)
    window.api.addNewApp({
      runner: 'sideload',
      app_name,
      title,
      install: {
        executable: selectedExe,
        platform: gameInfo.install?.platform ?? platformToInstall
      },
      art_cover: heroUrl || imageUrl || fallbackImage,
      is_installed: true,
      art_square: imageUrl || heroUrl || fallbackImage,
      canRunOffline: true,
      browserUrl: gameUrl,
      customUserAgent,
      launchFullScreen
    })

    // No update check: it asks every store in turn (about 11 s) while the dialog waits here, and a
    // sideloaded game has no updates.
    await refreshLibrary({
      library: 'sideload',
      runInBackground: true,
      checkForUpdates: false,
      origin: 'sideload-add-app'
    })

    if (engineOverride) {
      try {
        await writeConfig({
          appName: app_name,
          config: await engineInstallConfig({
            runner: 'sideload',
            appName: app_name,
            engineOverride,
            getBottleName: (a) => window.api.getPerGameBottleName(a)
          })
        })
      } catch (error) {
        // The app is added; the dialog stays open so Finish can save again.
        reportSaveFailed(error)
        setAddingApp(false)
        return
      }
    }
    setAddingApp(false)
    return backdropClick()
  }

  const handleRunExe = async () => {
    let exeToRun = ''
    const path = await openDialog({
      buttonLabel: t('box.select.button', 'Select'),
      properties: ['openFile'],
      title: t('box.runexe.title', 'Select EXE to Run'),
      filters: fileFilters(appPlatform, tGamelib)
    })
    if (path) {
      exeToRun = path
      try {
        setRunningSetup(true)
        const engineConfig = engineOverride
          ? await engineInstallConfig({
              runner: 'sideload',
              appName: app_name,
              engineOverride,
              getBottleName: (a) => window.api.getPerGameBottleName(a)
            })
          : null
        try {
          await writeConfig({
            appName: app_name,
            config: engineConfig ?? { winePrefix, wineVersion }
          })
        } catch (error) {
          reportSaveFailed(error)
          return
        }
        if (engineConfig) {
          // CR-04: the backend resolves the game's own bottle (creating it) from the config just
          // written; the renderer must not build Wine settings for an engine choice.
          await window.api.runWineCommandForGame({
            appName: app_name,
            runner: 'sideload',
            commandParts: [exeToRun],
            wait: true,
            pendingInstall: true
          })
        } else {
          const gameSettings = await getGameSettings(app_name, 'sideload')
          if (!gameSettings) {
            return
          }
          await window.api.runWineCommand({
            commandParts: [exeToRun],
            wait: true,
            protonVerb: 'runinprefix',
            gameSettings: {
              ...gameSettings,
              winePrefix,
              wineVersion: wineVersion || gameSettings.wineVersion
            }
          })
        }
      } catch (error) {
        window.api.logError(
          `Sideload: running the installer failed: ${String(error)}`
        )
      } finally {
        // Also covers the missing-settings early return above, which used to
        // leave the button disabled.
        setRunningSetup(false)
      }
    }
    return
  }

  function handleGameUrl(url: string) {
    if (!url.startsWith('https://')) {
      return setGameUrl(`https://${url}`)
    }

    setGameUrl(url)
  }

  function platformIcon() {
    const platformIcon = availablePlatforms.find(
      (p) => p.name === appPlatform.replace('Mac', 'macOS')
    )?.icon

    if (!platformIcon) return null

    return (
      <FontAwesomeIcon
        className="InstallModal__platformIcon"
        icon={platformIcon}
      />
    )
  }

  const showSideloadExe = appPlatform !== 'Browser'

  const shouldShowRunExe =
    platform !== 'win32' &&
    appPlatform !== 'Mac' &&
    appPlatform !== 'linux' &&
    appPlatform !== 'Browser'

  return (
    <>
      <DialogContent>
        <div className="sideloadGrid">
          <div className="imageIcons">
            <div
              className={classNames('appImageContainer', {
                hasSgdbKey,
                searching,
                loading: imageLoading
              })}
              onClick={() => hasSgdbKey && setSgdbTarget('square')}
            >
              <CachedImage
                className={classNames('appImage', {
                  blackWhiteImage: searching
                })}
                src={imageUrl ? imageUrl : fallbackImage}
                onLoad={() => setImageLoading(false)}
                onError={() => setImageLoading(false)}
              />
              {(searching || imageLoading) && (
                <div className="imageLoadingOverlay">
                  <FontAwesomeIcon icon={faSpinner} spin size="3x" />
                </div>
              )}
              {hasSgdbKey && !searching && !imageLoading && (
                <div className="imageHoverOverlay">
                  <FontAwesomeIcon icon={faSearch} size="3x" />
                </div>
              )}
            </div>
            <div
              className={classNames('appImageContainer heroImageContainer', {
                hasSgdbKey
              })}
              onClick={() => hasSgdbKey && setSgdbTarget('cover')}
            >
              <CachedImage
                className="appImage heroImage"
                src={heroUrl || imageUrl || fallbackImage}
              />
              {hasSgdbKey && (
                <div className="imageHoverOverlay">
                  <FontAwesomeIcon icon={faSearch} size="3x" />
                </div>
              )}
            </div>
            <span className="titleIcon">
              {title}
              {platformIcon()}
            </span>
          </div>
          <div className="sideloadForm">
            {sgdbTarget ? (
              <SteamGridDBPicker
                initialTitle={title}
                mode={sgdbTarget === 'cover' ? 'heroes' : 'grids'}
                onClose={() => setSgdbTarget(null)}
                onSelect={(url: string) => {
                  if (sgdbTarget === 'cover') {
                    setHeroUrl(url)
                  } else if (url !== imageUrl) {
                    setImageLoading(true)
                    setImageUrl(url)
                  }
                  setSgdbTarget(null)
                }}
              />
            ) : (
              <>
                <InfoBox
                  text={t(
                    'sideload.import-hint.title',
                    'Important! Are you adding a game from Epic/GOG/Amazon? Click here!'
                  )}
                >
                  <div className="sideloadImportHint">
                    {/* `i18nKey` (NOT `key` -- React's reserved prop, invisible
                        to Trans) plus an explicit `ns`: this key lives in the
                        fork-owned `gamelib` namespace, while i18next's
                        defaultNS is `translation`. Both are required; either
                        alone renders the English children in every locale.
                        `doorLabel` is interpolated rather than written into all
                        49 catalogs so renaming the button cannot strand this
                        sentence again -- which is how it broke before.
                        `shouldUnescape`: the catalogue values quote the label
                        as `&quot;{{doorLabel}}&quot;`, and without it Trans
                        hands the entity to React as text -- users saw a
                        literal `&quot;` (importHintTrans.realI18next.test.ts). */}
                    <Trans
                      i18n={i18n}
                      i18nKey="sideload.import-hint.content"
                      ns="gamelib"
                      shouldUnescape
                      values={{
                        doorLabel: tGamelib('installFlows.importDoorLabel')
                      }}
                    >
                      Do NOT use this feature for that.
                      <br />
                      Instead, <NavLink to={'/login'}>log into</NavLink> the
                      store, look for the game in your library, open the
                      installation dialog, and click the &quot;Locate existing
                      installation…&quot; button
                    </Trans>
                  </div>
                </InfoBox>
                <TextInputField
                  label={t('sideload.info.title', 'Game/App Title')}
                  placeholder={t(
                    'sideload.placeholder.title',
                    'Add a title to your Game/App'
                  )}
                  onChange={(newValue) => handleTitle(newValue)}
                  onBlur={async () => searchImage()}
                  htmlId="sideload-title"
                  value={title}
                  maxLength={40}
                />
                <details className="advancedFields">
                  <summary>{t('sideload.images.summary', 'Images')}</summary>
                  <TextInputWithIconField
                    label={t(
                      'sideload.info.image-hint',
                      'Square Art (click on the image to search on SteamGridDB)'
                    )}
                    placeholder={t(
                      'sideload.placeholder.image',
                      'Paste an URL of an Image or select one from your computer'
                    )}
                    onChange={(newValue: string) => setImageUrl(newValue)}
                    htmlId="sideload-image"
                    value={imageUrl}
                    icon={<Folder />}
                    onIconClick={() => handleSelectLocalImage('square')}
                  />
                  <TextInputWithIconField
                    label={t(
                      'sideload.info.cover-hint',
                      'Cover/Hero Art (click on the image to search on SteamGridDB)'
                    )}
                    placeholder={t(
                      'sideload.placeholder.image',
                      'Paste an URL of an Image or select one from your computer'
                    )}
                    onChange={(newValue: string) => setHeroUrl(newValue)}
                    htmlId="sideload-cover"
                    value={heroUrl}
                    icon={<Folder />}
                    onIconClick={() => handleSelectLocalImage('cover')}
                  />
                </details>
                {!hasSgdbKey && !sgdbUnavailable && (
                  <WarningMessage>
                    {t(
                      'edit-game.sgdb.no-key-prefix',
                      'To search SteamGridDB for cover art, add an API key in'
                    )}{' '}
                    <a
                      role="button"
                      tabIndex={0}
                      onClick={goToAdvancedSettings}
                      className="sgdbWarningLink"
                    >
                      {t('edit-game.sgdb.no-key-link', 'Settings → Advanced')}
                    </a>
                    .
                  </WarningMessage>
                )}
                {sgdbUnavailable && (
                  <WarningMessage>
                    {tGamelib(
                      'edit-game.sgdb.unavailable',
                      'SteamGridDB artwork search is unavailable on this build.'
                    )}
                  </WarningMessage>
                )}
                {!editMode && children}
                {showSideloadExe && (
                  <PathSelectionBox
                    type="file"
                    onPathChange={setSelectedExe}
                    path={selectedExe}
                    placeholder={t('sideload.info.exe', 'Select Executable')}
                    pathDialogTitle={t('box.sideload.exe', 'Select Executable')}
                    pathDialogDefaultPath={winePrefix}
                    pathDialogFilters={fileFilters(platformToInstall, tGamelib)}
                    htmlId="sideload-exe"
                    label={t('sideload.info.exe', 'Select Executable')}
                    noDeleteButton
                  />
                )}
                {!showSideloadExe && (
                  <>
                    <TextInputField
                      label={t('sideload.info.broser', 'BrowserURL')}
                      placeholder={t(
                        'sideload.placeholder.url',
                        'Paste the Game URL here'
                      )}
                      onChange={(newValue: string) => handleGameUrl(newValue)}
                      htmlId="sideload-game-url"
                      value={gameUrl}
                    />
                    <TextInputField
                      label={t('sideload.info.useragent', 'Custom User Agent')}
                      placeholder={t(
                        'sideload.placeholder.useragent',
                        'Write a custom user agent here to be used on this browser app/game'
                      )}
                      onChange={(newValue: string) =>
                        setCustomUserAgent(newValue)
                      }
                      htmlId="sideload-user-agent"
                      value={customUserAgent}
                    />
                    <ToggleSwitch
                      htmlId="launch-fullscreen"
                      value={launchFullScreen}
                      handleChange={() =>
                        setLaunchFullScreen(!launchFullScreen)
                      }
                      title={t(
                        'sideload.info.fullscreen',
                        'Launch Fullscreen (F11 to exit)'
                      )}
                    />
                  </>
                )}
              </>
            )}
          </div>
        </div>
      </DialogContent>
      <DialogFooter>
        {shouldShowRunExe && (
          <button
            onClick={async () => handleRunExe()}
            className={`button is-secondary`}
            disabled={runningSetup || !title.length}
          >
            {runningSetup
              ? t('button.running-setup', 'Running Setup')
              : t('button.run-exe-first', 'Run Installer First')}
          </button>
        )}
        <button
          onClick={async () => handleInstall()}
          className={`button is-success`}
          disabled={(!selectedExe.length && !gameUrl) || addingApp || searching}
        >
          {addingApp && <FontAwesomeIcon icon={faSpinner} spin />}
          {!addingApp && t('button.finish', 'Finish')}
        </button>
      </DialogFooter>
    </>
  )
}
