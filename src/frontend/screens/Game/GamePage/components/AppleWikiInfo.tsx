import { MouseEvent, useContext, useEffect, useState } from 'react'
import { asStoreGame } from 'common/gameInfoNarrowing'
import { hasCapability } from 'common/storeCapabilities'
import { useTranslation } from 'react-i18next'
import GameContext from '../../GameContext'
import { Build, CheckCircle, Refresh, WineBar } from '@mui/icons-material'
import { IconButton, Rating } from '@mui/material'
import classNames from 'classnames'
import { useMinimumSpin } from 'frontend/hooks/useMinimumSpin'
import { createNewWindow } from 'frontend/helpers'
import useLibraryState from 'frontend/state/libraryState'
import { GameInfo, GamelibFixStatus } from 'common/types'
import type { SteamBridgeRouteVerdict } from 'common/types/steam'
import { ratingTier } from './appleRating'
import { protonTierToStars } from './protonRating'
import { resolveBridgeRouteDisplay } from './bridgeRouteDisplay'
import { resolveGamelibFixDisplay } from './gamelibFixDisplay'
import SteamBridgeRouteSummary from './SteamBridgeRouteSummary'
import { findLibraryGame } from '../GamePageGate'
import CrossoverIcon from 'frontend/assets/crossover_icon.svg?react'

interface Props {
  gameInfo: GameInfo
}

const AppleWikiInfo = ({ gameInfo }: Props) => {
  const { t } = useTranslation('gamepage')
  const { t: tGamelib } = useTranslation('gamelib')
  const { wikiInfo, is, refreshWikiInfo } = useContext(GameContext)
  const [refreshing, setRefreshing] = useState(false)
  // Quick 261123-bbi: the refresh icon spins for max(1 s from the click, end
  // of the refresh). Declared above the early returns below (Rules of Hooks).
  const { spinning: ratingSpinning, onClickStart: startRatingSpin } =
    useMinimumSpin(refreshing)

  // Plan 16 (D-51-09/D-51-02): the game-page route row + limited-features
  // lines, fetched via their own bridge-route IPC round trip (below).
  // Declared before the early `!wikiInfo`/`is.native` returns below so these
  // hooks always run in the same order across renders (Rules of Hooks),
  // independent of whether those two values change between them.
  const [bridgeVerdict, setBridgeVerdict] = useState<
    SteamBridgeRouteVerdict | undefined
  >(undefined)

  // Quick 261205-9sp: the row refetches whenever a library push replaces this
  // game's entry. The key is the entry's reference, not its fields: the
  // forced-Windows clear pushes the entry as held (quick 261204-nnf) and the
  // forced flag is not on GameInfo. Nor is it the `gameInfo` prop's identity,
  // which GamePage replaces after every Steam library change. The one-key
  // object makes useShallow compare the entry by reference.
  const { libraryEntry } = useLibraryState((state) => ({
    libraryEntry: findLibraryGame(state, gameInfo.runner, gameInfo.app_name)
  }))

  useEffect(() => {
    if (!hasCapability(gameInfo.runner, 'appNameIsSteamAppId')) {
      return
    }
    let bridgeRouteCancelled = false
    window.api
      .getSteamBridgeRoute(gameInfo.app_name)
      .then((verdict) => {
        if (!bridgeRouteCancelled) setBridgeVerdict(verdict)
      })
      .catch(() => {
        // D-51-09: fail-closed-and-silent -- resolveBridgeRouteDisplay
        // treats an undefined verdict the same as 'not-eligible', so the
        // row simply stays hidden.
        if (!bridgeRouteCancelled) setBridgeVerdict(undefined)
      })
    return () => {
      bridgeRouteCancelled = true
    }
  }, [gameInfo.runner, gameInfo.app_name, libraryEntry])

  // Quick 261027-ch9: GameLib row (bundled/local known-fix exists). Declared
  // before the early returns for the same Rules-of-Hooks reason as above.
  const [gamelibFix, setGamelibFix] = useState<
    GamelibFixStatus | null | undefined
  >(undefined)

  useEffect(() => {
    if (!hasCapability(gameInfo.runner, 'hasStoreCatalog')) {
      return
    }
    let gamelibFixCancelled = false
    window.api
      .getGamelibFixStatus(gameInfo.app_name, gameInfo.runner)
      .then((status) => {
        if (!gamelibFixCancelled) setGamelibFix(status)
      })
      .catch(() => {
        // Fail-closed and silent: no row.
        if (!gamelibFixCancelled) setGamelibFix(undefined)
      })
    return () => {
      gamelibFixCancelled = true
    }
  }, [gameInfo.runner, gameInfo.app_name])

  const gamelibLine = resolveGamelibFixDisplay(gamelibFix)

  const onClickRefresh = async (event: MouseEvent<HTMLButtonElement>) => {
    // Stop the parent <a onClick={onClickCrossover}> from opening CodeWeavers.
    event.stopPropagation()
    event.preventDefault()
    startRatingSpin()
    setRefreshing(true)
    try {
      await refreshWikiInfo?.()
    } finally {
      setRefreshing(false)
    }
  }

  if (!wikiInfo && !gamelibLine.visible) {
    return null
  }

  if (is.native) {
    return null
  }

  const codeweavers = wikiInfo?.codeweavers
  const applegamingwiki = wikiInfo?.applegamingwiki
  const steamInfo = wikiInfo?.steamInfo

  const showProton =
    is.linux &&
    hasCapability(gameInfo.runner, 'appNameIsSteamAppId') &&
    !!steamInfo?.compatibilityLevel
  const showCrossover = is.mac && !!codeweavers
  const showWine = !!applegamingwiki && !showProton
  // D-08 (Phase 17): confirmed-not-native macOS Steam games run through the
  // Windows Steam client inside a GameLib-managed CrossOver/Wine bottle
  // (Phase 17). `is.native` already early-returns above, but this row is
  // gated on the concrete platformsCaptured-aware flag (is_mac_native ===
  // false, not just falsy/undefined) so it only fires for CONFIRMED
  // non-native games, matching the backend's D-11-safe eligibility check.
  // Plan 09 (D-08 reconciliation): also requires steamPlatformsCaptured===true
  // so the indicator matches the backend routing gate (games.ts
  // isBottleEligible()) exactly — a never-synced game defaults is_mac_native
  // to false (library.ts), which alone would over-promise the bottle
  // indicator for a game that hasn't actually been confirmed Windows-only.
  const showBottle =
    is.mac &&
    hasCapability(gameInfo.runner, 'usesBottleRuntime') &&
    gameInfo.is_mac_native === false &&
    asStoreGame(gameInfo, 'steam')?.steamPlatformsCaptured === true

  const bridgeLine = resolveBridgeRouteDisplay(bridgeVerdict)

  const onClickCrossover = () => {
    if (codeweavers?.slug) {
      createNewWindow(
        `https://www.codeweavers.com/compatibility/crossover/${codeweavers.slug}`
      )
    } else {
      createNewWindow(
        `https://www.codeweavers.com/compatibility?browse=&app_desc=&company=&rating=&platform=&date_start=&date_end=&name=${gameInfo.title}&search=app#results`
      )
    }
  }

  const onClickProton = () => {
    createNewWindow(`https://www.protondb.com/app/${gameInfo.app_name}`)
  }

  const onClickWine = () => {
    if (is.mac) {
      createNewWindow(
        `https://www.applegamingwiki.com/w/index.php?search=${encodeURIComponent(gameInfo.title)}`
      )
    } else {
      createNewWindow(
        `https://appdb.winehq.org/objectManager.php?sClass=application&sTitle=Browse+Applications&bIsQueue=false&bIsRejected=false&sOrderBy=appName&bAscending=true&sHavingText=${encodeURIComponent(gameInfo.title)}`
      )
    }
  }

  return (
    <>
      {showBottle && (
        <span
          className="iconWithText"
          title={t('info.runs-via-bottle', 'Runs via Windows Steam bottle')}
        >
          <CrossoverIcon style={{ width: '24px', height: '24px' }} />
          <b>{t('info.runs-via-bottle', 'Runs via Windows Steam bottle')}</b>
        </span>
      )}
      {showCrossover && (
        <a
          role="button"
          className="iconWithText"
          title={t('info.clickToOpen', 'Click to open')}
          onClick={onClickCrossover}
        >
          <CrossoverIcon style={{ width: '24px', height: '24px' }} />
          <b>{t('info.crossover-rating', 'Crossover emulation')}:</b>
          {codeweavers?.macRating != null ? (
            <Rating
              value={codeweavers.macRating}
              precision={0.5}
              max={5}
              readOnly
              size="small"
            />
          ) : (
            t('info.unrated', 'Unrated')
          )}
          <IconButton
            size="small"
            color="inherit"
            disabled={refreshing}
            onClick={onClickRefresh}
            title={tGamelib('info.refresh-rating', 'Refresh rating')}
            aria-label={tGamelib('info.refresh-rating', 'Refresh rating')}
          >
            <Refresh
              fontSize="small"
              className={classNames({ 'fa-spin': ratingSpinning })}
            />
          </IconButton>
        </a>
      )}
      {showProton &&
        (() => {
          const stars = protonTierToStars(steamInfo?.compatibilityLevel)
          return (
            <a
              role="button"
              className="iconWithText"
              title={t('info.clickToOpen', 'Click to open')}
              onClick={onClickProton}
            >
              <WineBar />
              <b>{t('info.proton-rating', 'Proton emulation')}:</b>
              {stars !== null ? (
                <Rating value={stars} max={5} readOnly size="small" />
              ) : (
                t('info.unrated', 'Unrated')
              )}
            </a>
          )
        })()}
      {showWine && (
        <a
          role="button"
          className="iconWithText"
          title={t('info.clickToOpen', 'Click to open')}
          onClick={onClickWine}
        >
          <WineBar />
          <b>{t('info.wine-rating', 'Wine emulation')}:</b>
          {ratingTier(applegamingwiki?.wineRating ?? '', tGamelib).label}
        </a>
      )}
      {gamelibLine.visible && (
        <span
          className="iconWithText"
          title={
            tGamelib(
              'info.gamelibFix.title',
              'GameLib has a fix for this game, so it should run'
            ) +
            (gamelibLine.launchNotice ? `\n\n${gamelibLine.launchNotice}` : '')
          }
        >
          <Build />
          <b>{tGamelib('info.gamelibFix.label', 'GameLib')}:</b>
          <CheckCircle
            fontSize="small"
            color="success"
            aria-label={tGamelib(
              'info.gamelibFix.title',
              'GameLib has a fix for this game, so it should run'
            )}
          />
        </span>
      )}
      {bridgeLine.visible && (
        <span className="iconWithText steamBridgeRouteRow">
          <SteamBridgeRouteSummary
            routeKey={bridgeLine.routeKey}
            reasonKey={bridgeLine.reasonKey}
            reasonParams={bridgeLine.reasonParams}
            missingSymbols={bridgeLine.missingSymbols}
            notes={bridgeLine.limitedLineKeys.map((key) =>
              tGamelib(`gamelib:${key}`)
            )}
          />
        </span>
      )}
    </>
  )
}

export default AppleWikiInfo
