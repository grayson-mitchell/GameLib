import './index.css'
import { asStoreGame } from 'common/gameInfoNarrowing'
import { hasCapability, isStore } from 'common/storeCapabilities'

import React, { useCallback, useEffect, useRef, useState } from 'react'

import {
  ArrowBackIosNew,
  Info,
  Star,
  Monitor,
  EmojiEvents
} from '@mui/icons-material'

import { Tab, Tabs } from '@mui/material'

import {
  getGameInfo,
  isInstallInfoFailure,
  readInstallInfo,
  launch,
  sendKill,
  updateGame
} from 'frontend/helpers'
import { Link, NavLink, useParams } from 'react-router-dom'
import { Trans, useTranslation } from 'react-i18next'
import { confirmSteamUpdate } from 'frontend/helpers/steamUpdateConfirm'
import GamePageGate from './GamePageGate'
import AdoptionNote from './components/AdoptionNote'
import SteamUpdateButton from './components/SteamUpdateButton'
import {
  useAmazonAccount,
  useEpicAccount,
  useGogAccount,
  useSteamAccount
} from 'frontend/state/accountHooks'
import useLibraryState from 'frontend/state/libraryState'
import {
  releasesPlayClicked,
  releasesPlayClickedForFrame
} from './playClickedLatch'
import {
  createStopClickLatch,
  releasesStopClicked,
  type StopClickLatch
} from './stopClickedLatch'
import { CachedImage, UpdateComponent, TabPanel } from 'frontend/components/UI'

import {
  ExtraInfo,
  GameInfo,
  GameSettings,
  Runner,
  WikiInfo,
  InstallInfo,
  InstallInfoFailure
} from 'common/types'
import type { GameAchievement } from 'common/types/gog'

import GamePicture from '../GamePicture'
import { usePlayTime } from './usePlayTime'
import EditDetailsButton from './components/LeftCard/EditDetailsButton'
import StoreBadgeLink from './components/LeftCard/StoreBadgeLink'

import { install } from 'frontend/helpers/library'
import { hasProgress } from 'frontend/hooks/hasProgress'
import ErrorComponent from 'frontend/components/UI/ErrorComponent'
import Anticheat from 'frontend/components/UI/Anticheat'

import { hasStatus } from 'frontend/hooks/hasStatus'
import GameContext from '../GameContext'
import { GameContextType } from 'frontend/types'
import {
  CompatibilityInfo,
  Description,
  Developer,
  GameStatus,
  HLTB,
  MacArchBadge,
  MainButton,
  ReportIssue,
  Requirements,
  Scores,
  SettingsButton,
  WikiInfoEmptyState
} from './components'
import AppleWikiInfo from './components/AppleWikiInfo'
import InstallTab from './components/InstallTab'
import ProtonDbLink from './components/ProtonDbLink'
import WhatsNewLink from './components/InstallTab/WhatsNewLink'
import FavouriteHeart from './components/LeftCard/FavouriteHeart'
import HiddenNotice from './components/LeftCard/HiddenNotice'
import LibraryRow from './components/LeftCard/LibraryRow'
import EngineBadge from './components/EngineBadge'
import EngineNotices from './components/EngineNotices'
import { engineStateKey, useEngineState } from 'frontend/state/EngineState'
import { hasAnticheatInfo } from 'frontend/hooks/hasAnticheatInfo'
import Genres from './components/Genres'
import ReleaseDate from './components/ReleaseDate'
import { hasKnownFixes } from 'frontend/hooks/hasKnownFixes'
import {
  openInstallGameModal,
  startSteamQuickInstall
} from 'frontend/state/InstallGameModal'
import useSettingsContext from 'frontend/hooks/useSettingsContext'
import SettingsContext from 'frontend/screens/Settings/SettingsContext'
import useUiState from 'frontend/state/uiState'
import Achievements from './components/Achievements'
import LaunchOptionSelector from 'frontend/screens/Settings/components/LaunchOptionSelector'
import {
  useSteamBottleSetup,
  isSteamBottleSetupActiveFor
} from 'frontend/state/SteamBottleSetup'

const GamePageContent = React.memo(function GamePageContent({
  initialGameInfo
}: {
  initialGameInfo: GameInfo
}): JSX.Element | null {
  const { appName, runner } = useParams() as { appName: string; runner: Runner }
  const { t, i18n } = useTranslation('gamepage')
  const { t: t2 } = useTranslation()
  const { t: tGamelib } = useTranslation('gamelib')

  const [wikiInfo, setWikiInfo] = useState<WikiInfo | null>(null)

  const epic = useEpicAccount()
  const gog = useGogAccount()
  const amazon = useAmazonAccount()
  const steam = useSteamAccount()
  const gameUpdates = useLibraryState((s) => s.gameUpdates)
  const platform = useUiState((s) => s.platform)
  const showDialogModal = useUiState((s) => s.showDialogModal)
  const connectivity = useUiState((s) => s.connectivity)

  const { settingsModalProps } = useUiState.keys('settingsModalProps')

  const [gameInfo, setGameInfo] = useState(initialGameInfo)
  const [gameSettings, setGameSettings] = useState<GameSettings | null>(null)

  const { status, folder, statusContext } = hasStatus(gameInfo)
  const gameAvailable = gameInfo.is_installed && status !== 'notAvailable'

  const [progress, previousProgress] = hasProgress(appName, runner)

  const [extraInfo, setExtraInfo] = useState<ExtraInfo | null>(
    gameInfo.extra || null
  )
  const [achievements, setAchievements] = useState<GameAchievement[]>([])
  const hasAchievements = achievements && achievements.length > 0
  const achievementPercentage = hasAchievements
    ? Math.round(
        (achievements.filter((x) => x.date_unlocked).length /
          achievements.length) *
          100
      )
    : 0

  const [notInstallable, setNotInstallable] = useState<boolean>(false)
  const playTime = usePlayTime(gameInfo, notInstallable)
  const storeUrl =
    extraInfo?.storeUrl ||
    ('store_url' in gameInfo && gameInfo.store_url !== undefined
      ? gameInfo.store_url
      : '')
  const [gameInstallInfo, setGameInstallInfo] = useState<InstallInfo | null>(
    null
  )

  const [hasError, setHasError] = useState<{
    error: boolean
    message: unknown
  }>({ error: false, message: '' })
  // A failed read of the install details is not the page's error: only what
  // needs those details says so, with Retry.
  const [installInfoFailed, setInstallInfoFailed] = useState(false)
  const [installInfoFailureCause, setInstallInfoFailureCause] =
    useState<InstallInfoFailure['failure']>()
  const [installInfoAttempt, setInstallInfoAttempt] = useState(0)
  const retryInstallInfo = useCallback(
    () => setInstallInfoAttempt((attempt) => attempt + 1),
    []
  )
  const [playClicked, setPlayClicked] = useState(false)
  const [stopClicked, setStopClicked] = useState(false)
  const stopLatchRef = useRef<StopClickLatch | null>(null)
  if (stopLatchRef.current === null) {
    stopLatchRef.current = createStopClickLatch(setStopClicked)
  }

  const anticheatInfo = hasAnticheatInfo(gameInfo)

  const knownFixes = hasKnownFixes(appName, runner)

  const isWin = platform === 'win32'
  const isLinux = platform === 'linux'
  const isMac = platform === 'darwin'
  const isSideloaded = !hasCapability(runner, 'hasStoreCatalog')

  // Phase 17 (17-11), GAP 3 gap-closure: single source of truth shared with
  // the guided bottle-setup toast (SteamBottleSetup.tsx) — see
  // isSteamBottleSetupActiveFor docstring in frontend/state/SteamBottleSetup.ts.
  const steamBottleSetup = useSteamBottleSetup()
  const settingUpBottle = isSteamBottleSetupActiveFor(
    steamBottleSetup,
    appName,
    runner
  )

  const isInstalling = status === 'installing'
  const isImporting = status === 'importing'
  const isPlaying = status === 'playing'
  const isUpdating = status === 'updating'
  const isQueued = status === 'queued'
  const isReparing = status === 'repairing'
  const isMoving = status === 'moving'
  const isUninstalling = status === 'uninstalling'
  const isSyncing = status === 'syncing-saves'
  const isLaunching = status === 'launching'
  const isInstallingWinetricksPackages = status === 'winetricks'
  const isInstallingRedist = status === 'redist'
  const isPreparingDrm = status === 'drm-setup'
  const isDownloadingEngine = status === 'engine-download'
  const isStartingSteam = status === 'steam-starting'
  const notAvailable = !gameAvailable && gameInfo.is_installed
  const legendaryGame = asStoreGame(gameInfo, 'legendary')
  const notSupportedGame =
    hasCapability(gameInfo.runner, 'hasStoreCatalog') &&
    !!gameInfo.thirdPartyManagedApp &&
    !legendaryGame?.isEAManaged &&
    !legendaryGame?.isUbisoftManaged
  const isOffline = connectivity.status !== 'online'
  const notPlayableOffline = isOffline && !gameInfo.canRunOffline
  // The inputs of the install-info ask, as primitives for its effect.
  const hasStatusValue = Boolean(status)
  const { thirdPartyManagedApp } = gameInfo
  const installInfoPlatform =
    gameInfo.install?.platform ||
    (gameInfo.is_mac_native && isMac ? 'Mac' : 'Windows')

  const backToLibraryLabel = tGamelib(
    'gamelib:gamepage.backToLibrary',
    'Back to Library'
  )

  const storage: Storage = window.localStorage

  const [currentTab, setCurrentTab] = useState<
    'info' | 'achievements' | 'extra' | 'requirements'
  >('info')

  // Phase 59 (D-04/D-06/D-13/D-14/D-15): the engine state is computed by the
  // backend; fetch it once per title, once when a launch ends, and when the
  // settings modal opens or closes (59-UAT G11: an override change) -- no polling.
  const engineState = useEngineState(
    (s) => s.byGame[engineStateKey(runner, appName)]
  )
  const wasLaunchingOrPlaying = useRef(false)
  const launchEnded =
    wasLaunchingOrPlaying.current && !isLaunching && !isPlaying
  wasLaunchingOrPlaying.current = isLaunching || isPlaying
  useEffect(() => {
    if (!isMac || gameInfo.install?.platform === 'Browser') return
    let cancelled = false
    void window.api.getEngineState({ runner, appName }).then((result) => {
      if (cancelled) return
      // 59-REVIEW WR-04: a null state drops the cached entry so a stale badge
      // or note cannot linger.
      if (result) useEngineState.getState().set(result)
      else useEngineState.getState().remove(engineStateKey(runner, appName))
    })
    return () => {
      cancelled = true
    }
  }, [
    appName,
    runner,
    isMac,
    gameInfo.install?.platform,
    launchEnded,
    settingsModalProps.isOpen
  ])

  const previousIsPlaying = useRef<boolean>(isPlaying)
  useEffect(() => {
    const updateAchievements = async () => {
      if (!isPlaying && previousIsPlaying.current)
        window.api.clearAchievementCache(appName)
      setAchievements(await window.api.getAchievements(appName, runner))
    }

    updateAchievements()
    previousIsPlaying.current = isPlaying
  }, [isPlaying, appName])

  useEffect(() => {
    const updateGameInfo = async () => {
      if (status) {
        const newInfo = await getGameInfo(appName, runner)
        // A nameless answer is the backend's miss stub, not a game: keep the entry the page already has.
        if (newInfo?.app_name) {
          setGameInfo(newInfo)
        }
        setExtraInfo(await window.api.getExtraInfo(appName, runner))
      }
    }
    updateGameInfo()
    // GAP-17-BOTTLE-INSTALL-NOT-RECOGNIZED: steam.library (and amazon.library) must be a dependency
    // here (mirroring gog.library/epic.library) so a backend-pushed install-state
    // change (focus-triggered reconcile or the bottle install poller's 'done'
    // completion) actually triggers a getGameInfo() refetch for the steam runner.
    // Without this, GamePage's local `gameInfo` state — seeded once at mount
    // from the gate's resolved GameInfo (router state, the library store, or
    // getGameInfo) — never refreshes, and the button stays stuck on
    // Install even after the ACF confirms the game is fully installed.
    // Amazon (nile) is the same: its install-end library refresh lands after
    // the `done` status, so the library store only learns the game is installed
    // when that refresh arrives, and only a library change tells the open page.
  }, [
    status,
    gog.library,
    epic.library,
    amazon.library,
    steam.library,
    isMoving
  ])

  // quick 261220-gss: one ask per title and platform per page open. The
  // dependencies are primitives, so a new gameInfo or library object asks nothing.
  // Retry raises installInfoAttempt and so asks once more.
  useEffect(() => {
    let superseded = false
    setInstallInfoFailed(false)
    setInstallInfoFailureCause(undefined)
    const failed = (error?: unknown, cause?: InstallInfoFailure['failure']) => {
      if (superseded) return
      const line =
        cause === 'certificate'
          ? `Couldn't read the install details of ${gameInfo.title} (${runner}): the store's security certificate was rejected`
          : `Couldn't read the install details of ${gameInfo.title} (${runner})`
      console.error(line, error)
      window.api.logError(
        error === undefined ? line : `${line}: ${String(error)}`
      )
      setInstallInfoFailed(true)
      setInstallInfoFailureCause(cause)
    }
    if (
      hasStatusValue &&
      hasCapability(runner, 'hasStoreCatalog') &&
      !hasCapability(runner, 'installManagedExternally') &&
      !notSupportedGame &&
      !notInstallable &&
      !thirdPartyManagedApp &&
      !isOffline
    ) {
      readInstallInfo(appName, runner, installInfoPlatform)
        .then((info) => {
          if (superseded) return
          if (isInstallInfoFailure(info)) {
            failed(undefined, info.failure)
            return
          }
          if (!info) {
            failed()
            return
          }
          if (
            info.manifest &&
            info.manifest.disk_size === 0 &&
            info.manifest.download_size === 0
          ) {
            setNotInstallable(true)
            return
          }
          setGameInstallInfo(info)
        })
        .catch(failed)
    }
    return () => {
      superseded = true
    }
  }, [
    appName,
    runner,
    installInfoPlatform,
    hasStatusValue,
    thirdPartyManagedApp,
    notSupportedGame,
    notInstallable,
    isOffline,
    gameInfo.title,
    installInfoAttempt
  ])

  useEffect(() => {
    const updateConfig = async () => {
      if (gameInfo && status) {
        try {
          const gameSettings = await window.api.requestGameSettings(appName)
          setGameSettings(gameSettings)
        } catch (error) {
          setHasError({ error: true, message: error })
          window.api.logError(`${error}`)
        }
      }
    }
    updateConfig()
  }, [
    status,
    epic.library,
    gog.library,
    amazon.library,
    gameInfo,
    settingsModalProps.isOpen,
    isOffline
  ])

  useEffect(() => {
    window.api.getWikiGameInfo(gameInfo.title, appName, runner).then((info) => {
      // Accept ANY non-null result, matching `refreshWikiInfo` below. The previous gate
      // (applegamingwiki || howlongtobeat || pcgamingwiki) discarded two useful shapes:
      // a steamInfo-only result, which is what Linux gets and which `hasWikiInfo` would
      // have accepted; and a result carrying only `fetchStatus`, which is how the Extra
      // info tab now reports that a lookup FAILED rather than found nothing.
      if (info) {
        setWikiInfo(info)
      }
    })
  }, [appName])

  // Force-refetch wiki info bypassing the 30-day cache. Unlike the initial
  // useEffect (which gates on applegamingwiki/howlongtobeat/pcgamingwiki), this
  // path accepts any non-null result so a codeweavers-only update still lands.
  const refreshWikiInfo = useCallback(async () => {
    const info = await window.api.getWikiGameInfo(
      gameInfo.title,
      appName,
      runner,
      true
    )
    if (info) setWikiInfo(info)
  }, [gameInfo.title, appName, runner])

  useEffect(() => {
    // when the user clicks the Play button, we disable it so the user can't click it again
    // once we receive a "launching" or "playing" status update we can safely unset this state
    if (releasesPlayClicked(status)) setPlayClicked(false)
  }, [status])

  // quick 261220-gsz: the status leaving 'playing' shows that a Stop landed
  useEffect(() => {
    if (releasesStopClicked(status)) stopLatchRef.current?.release()
  }, [status])

  // quick 261220-gsz: a Stop hold never outlives the page or follows to another game
  useEffect(() => {
    return () => stopLatchRef.current?.cancel()
  }, [appName, runner])

  // 87-73 (RF2): the rendered status can miss a `launching` that a `done` followed at once (a refused launch),
  // so this game's own backend frames release the latch as well. Subscribed for the page's life, not from the
  // click, so no frame can arrive before the listener is in place.
  useEffect(() => {
    return window.api.handleGameStatus((_e, frame) => {
      if (releasesPlayClickedForFrame(frame, appName, runner)) {
        setPlayClicked(false)
      }
    })
  }, [appName, runner])

  function handleUpdate() {
    if (isStore(gameInfo, 'sideload')) return
    if (isStore(gameInfo, 'steam')) {
      void confirmSteamUpdate({
        appName,
        title: gameInfo.overrides?.title || gameInfo.title,
        showDialogModal,
        t: t2,
        onConfirm: () => updateGame({ appName, runner, gameInfo })
      })
      return
    }
    updateGame({ appName, runner, gameInfo })
  }

  function handleModal() {
    openInstallGameModal({ appName, runner, gameInfo })
  }

  let hasUpdate = false

  const settingsContextValues = useSettingsContext({
    appName,
    gameInfo,
    runner
  })

  if (gameInfo && gameInfo.install && settingsContextValues) {
    const {
      runner,
      art_background,
      art_logo,
      install: { platform: installPlatform },
      is_installed
    } = gameInfo
    const title = gameInfo.overrides?.title || gameInfo.title
    const art_cover = gameInfo.overrides?.art_cover || gameInfo.art_cover

    hasUpdate = is_installed && gameUpdates?.includes(appName)

    /*
    Other Keys:
    t('box.stopInstall.title')
    t('box.stopInstall.message')
    t('box.stopInstall.keepInstalling')
    */

    if (hasError.error) {
      const message =
        typeof hasError.message === 'string'
          ? hasError.message
          : t('generic.error', 'Unknown error')
      return <ErrorComponent message={message} />
    }

    const isMacNative = ['osx', 'Mac'].includes(installPlatform ?? '')
    const isLinuxNative = ['linux', 'Linux'].includes(installPlatform ?? '')

    // create setting context functions
    const contextValues: GameContextType = {
      appName,
      gameInfo,
      runner,
      gameSettings,
      gameInstallInfo,
      installInfoFailed,
      installInfoFailureCause,
      retryInstallInfo,
      gameExtraInfo: extraInfo,
      is: {
        installing: isInstalling,
        importing: isImporting,
        installingWinetricksPackages: isInstallingWinetricksPackages,
        installingRedist: isInstallingRedist,
        preparingDrm: isPreparingDrm,
        downloadingEngine: isDownloadingEngine,
        startingSteam: isStartingSteam,
        launching: isLaunching || playClicked,
        linux: isLinux,
        linuxNative: isLinuxNative,
        mac: isMac,
        macNative: isMacNative,
        moving: isMoving,
        native: isWin || isMacNative || isLinuxNative,
        notAvailable,
        notInstallable,
        notSupportedGame,
        playing: isPlaying,
        queued: isQueued,
        reparing: isReparing,
        sideloaded: isSideloaded,
        settingUpBottle,
        syncing: isSyncing,
        uninstalling: isUninstalling,
        updating: isUpdating,
        win: isWin,
        notPlayableOffline: notPlayableOffline
      },
      statusContext,
      status,
      wikiInfo,
      refreshWikiInfo
    }

    // NOTE: this no longer gates whether the Extra info TAB renders -- the tab is now
    // always present. Hiding it on empty data made a failed lookup indistinguishable
    // from a game with no scores, which is how a total PCGamingWiki outage stayed
    // invisible for months. It now decides only whether the panel shows real rows or
    // `WikiInfoEmptyState`.
    const hasWikiInfo =
      wikiInfo?.howlongtobeat ||
      wikiInfo?.pcgamingwiki?.metacritic.score ||
      wikiInfo?.pcgamingwiki?.opencritic.score ||
      wikiInfo?.pcgamingwiki?.igdb.score ||
      wikiInfo?.steamInfo?.compatibilityLevel

    const hasRequirements = extraInfo ? extraInfo.reqs.length > 0 : false

    let wikiLink = <></>
    if (knownFixes && knownFixes.wikiLink) {
      wikiLink = (
        <p className="wikiLink">
          <Info />
          <span>
            {/* `i18nKey` (NOT `key` -- React's reserved prop, invisible to
                Trans) plus an explicit `ns`: this key lives in the
                `gamepage` namespace, while i18next's defaultNS is
                `translation`. Either attribute alone renders the English
                children in every locale. `shouldUnescape` is also required:
                the catalog stores a literal `&nbsp;` entity, and without
                this flag React escapes the `&` and the user sees the text
                `&nbsp;` -- a visible regression across ~31 locales. Trade,
                stated: `shouldUnescape` decodes that entity to an ordinary
                space (U+0020), not a true non-breaking space (U+00A0), so
                one non-breaking space is deliberately downgraded to a
                breaking one, in English too. Accepted -- the alternative is
                either 31 dead translations or visible mojibake, and
                repairing the catalog is out of scope here (REQ-34.8-04). */}
            <Trans i18n={i18n} i18nKey="wikiLink" ns="gamepage" shouldUnescape>
              Important information about this game, read this:&nbsp;
              <Link to={knownFixes.wikiLink}>Open page</Link>
            </Trans>
          </span>
        </p>
      )
    }

    return (
      <SettingsContext.Provider value={settingsContextValues}>
        <div className="gameConfigContainer">
          {!!(art_background ?? art_cover) && (
            <CachedImage
              src={art_background || art_cover}
              className="backgroundImage"
            />
          )}

          {title ? (
            <>
              <GameContext.Provider value={contextValues}>
                {/* NEW DESIGN */}
                <>
                  <div className="mainInfoWrapper">
                    <div className="mainInfo">
                      <div className="mainInfoScroll">
                        <div className="gameArtBand">
                          <GamePicture
                            art_square={art_cover}
                            art_logo={art_logo}
                            store={runner}
                          />
                          <NavLink
                            className="backButton"
                            to="/library"
                            title={backToLibraryLabel}
                            aria-label={backToLibraryLabel}
                          >
                            <ArrowBackIosNew />
                          </NavLink>
                          <MacArchBadge gameInfo={gameInfo} isMac={isMac} />
                          <EditDetailsButton gameInfo={gameInfo} />
                        </div>
                        <div className="mainInfoBody">
                          <div className="titleRow">
                            <h1 style={{ opacity: art_logo ? 0 : 1 }}>
                              {title}
                            </h1>
                            <FavouriteHeart appName={appName} title={title} />
                          </div>
                          <LibraryRow gameInfo={gameInfo} title={title} />
                          <div className="gameMeta">
                            <StoreBadgeLink
                              runner={runner}
                              storeUrl={storeUrl}
                            />
                            <Developer gameInfo={gameInfo} />
                            <ReleaseDate
                              runnerDate={extraInfo?.releaseDate}
                              date={wikiInfo?.pcgamingwiki?.releaseDate}
                            />
                            <Genres
                              genres={
                                gameInfo.extra?.genres ||
                                wikiInfo?.pcgamingwiki?.genres ||
                                []
                              }
                            />
                            <EngineBadge state={engineState} />
                          </div>
                          <div className="gameNotices">
                            <HiddenNotice appName={appName} />
                            <EngineNotices state={engineState} />
                            {wikiLink}
                          </div>

                          <Description />
                        </div>
                      </div>
                      <div className="actionDock">
                        <GameStatus
                          gameInfo={gameInfo}
                          progress={progress}
                          handleUpdate={handleUpdate}
                          hasUpdate={hasUpdate}
                          playTimeLine={playTime.line}
                          playTimeTitle={playTime.title}
                          whatsNew={<WhatsNewLink lead=" · " />}
                        />
                        {isStore(runner, 'steam') && (
                          <AdoptionNote gameInfo={gameInfo} part="note" />
                        )}
                        <div className="buttons">
                          <MainButton
                            gameInfo={gameInfo}
                            handlePlay={handlePlay}
                            stopping={stopClicked}
                            handleInstall={handleInstall}
                          />
                          {isStore(runner, 'steam') && (
                            <AdoptionNote gameInfo={gameInfo} part="action" />
                          )}
                          <SteamUpdateButton
                            gameInfo={gameInfo}
                            hasUpdate={hasUpdate}
                            handleUpdate={handleUpdate}
                          />
                          <LaunchOptionSelector showTitle={false} />
                          <span
                            className="actionDockSpacer"
                            aria-hidden="true"
                          />
                          <SettingsButton
                            gameInfo={gameInfo}
                            isUninstalling={isUninstalling}
                          />
                        </div>
                      </div>
                    </div>
                  </div>
                  <div className="extraInfoWrapper">
                    <div className="extraInfo">
                      <div className="extraInfoTabs">
                        <Tabs
                          className="gameInfoTabs"
                          value={currentTab}
                          onChange={(e, newVal) => setCurrentTab(newVal)}
                          aria-label={tGamelib(
                            'gamelib:gamepage.tabsAriaLabel',
                            'gameinfo tabs'
                          )}
                          selectionFollowsFocus
                          variant="scrollable"
                          scrollButtons="auto"
                        >
                          <Tab
                            className="tabButton"
                            value={'info'}
                            label={tGamelib(
                              'gamelib:gamepage.tabs.install',
                              'Install'
                            )}
                            iconPosition="start"
                            icon={<Info className="gameInfoTabsIcon" />}
                          />
                          {hasAchievements && (
                            <Tab
                              className="tabButton"
                              value={'achievements'}
                              label={
                                t('game.achievements', 'Achievements') +
                                ` · ${achievementPercentage}%`
                              }
                              iconPosition="start"
                              icon={
                                <EmojiEvents className="gameInfoTabsIcon" />
                              }
                            />
                          )}
                          <Tab
                            className="tabButton"
                            value={'extra'}
                            label={tGamelib(
                              'gamelib:gamepage.tabs.ratings',
                              'Ratings'
                            )}
                            iconPosition="start"
                            icon={<Star className="gameInfoTabsIcon" />}
                          />
                          {hasRequirements && (
                            <Tab
                              className="tabButton"
                              value={'requirements'}
                              label={t('game.requirements', 'Requirements')}
                              iconPosition="start"
                              icon={<Monitor className="gameInfoTabsIcon" />}
                            />
                          )}
                        </Tabs>
                      </div>

                      <div>
                        <TabPanel
                          value={currentTab}
                          index="achievements"
                          className="achievementsTab"
                        >
                          <Achievements achievements={achievements} />
                        </TabPanel>
                        <TabPanel
                          value={currentTab}
                          index="info"
                          className="installTab"
                        >
                          <InstallTab
                            gameInfo={gameInfo}
                            platform={platform}
                            handleUpdate={handleUpdate}
                            hasUpdate={hasUpdate}
                          />
                        </TabPanel>

                        <TabPanel
                          value={currentTab}
                          index="extra"
                          className="extraTab"
                        >
                          {hasWikiInfo ? (
                            <>
                              <Scores gameInfo={gameInfo} />
                              <HLTB />
                              <CompatibilityInfo gameInfo={gameInfo} />
                            </>
                          ) : (
                            <WikiInfoEmptyState />
                          )}
                          <AppleWikiInfo gameInfo={gameInfo} />
                          <ProtonDbLink gameInfo={gameInfo} />
                        </TabPanel>

                        <TabPanel
                          className="tabPanelRequirements"
                          value={currentTab}
                          index="requirements"
                        >
                          <Requirements />
                        </TabPanel>
                      </div>
                    </div>

                    <Anticheat anticheatInfo={anticheatInfo} />
                  </div>
                  <ReportIssue gameInfo={gameInfo} />
                </>
              </GameContext.Provider>
            </>
          ) : (
            <UpdateComponent />
          )}
        </div>
      </SettingsContext.Provider>
    )
  }
  return <UpdateComponent />

  async function handlePlay(gameInfo: GameInfo) {
    // quick 261220-gsz: a click while a Stop is still latched does nothing, so
    // the second half of a double-click on Stop cannot relaunch the game
    if (stopLatchRef.current?.isHeld()) return

    if (isPlaying || isUpdating) {
      stopLatchRef.current?.hold()
      try {
        return await sendKill(appName, gameInfo.runner)
      } finally {
        stopLatchRef.current?.release()
      }
    }

    setPlayClicked(true)
    try {
      await launch({
        appName,
        t,
        runner: gameInfo.runner,
        hasUpdate,
        showDialogModal,
        notPlayableOffline
      })
    } finally {
      setPlayClicked(false)
    }
  }

  async function handleInstall(is_installed: boolean) {
    if (isQueued) {
      storage.removeItem(appName)
      return window.api.removeFromDMQueue(appName)
    }

    // Phase 17 (17-11), GAP 3 gap-closure: a guided bottle-setup surface is
    // already active for this game — do NOT re-dispatch install() while it
    // provisions (isBottleReady() would still be false, so this would just
    // re-flash 'queued' and revert with no progress; see MainButton/GameStatus
    // for the corresponding button/status reflection).
    if (settingUpBottle) return

    // 34.13-08 (D-23/D-24, RESEARCH Q4 — the seventh, uncounted call site):
    // this is the path the game page's Install button actually takes. It
    // used to bypass openInstallGameModal, startSteamInstall AND
    // installSteamGame with its own hardcoded window.api.install(...) —
    // meaning D-23's primary-library targeting and D-24's local validity
    // check never applied to this button at all. Routing it through
    // startSteamQuickInstall closes that gap: it resolves Steam's primary
    // library, runs the local check, and either installs with no friction
    // or degrades into the options dialog carrying the reason.
    if (
      hasCapability(gameInfo.runner, 'installHandOffToClient') &&
      !is_installed
    ) {
      return startSteamQuickInstall(appName, gameInfo)
    }

    if (!is_installed && !isInstalling) {
      return handleModal()
    }

    if (!folder) {
      return
    }

    if (isStore(gameInfo, 'sideload')) return

    return install({
      gameInfo,
      installPath: folder,
      isInstalling,
      previousProgress,
      progress,
      t,
      showDialogModal: showDialogModal
    })
  }
})

export default React.memo(function GamePage(): JSX.Element {
  return (
    <GamePageGate>
      {(gameInfo) => <GamePageContent initialGameInfo={gameInfo} />}
    </GamePageGate>
  )
})
