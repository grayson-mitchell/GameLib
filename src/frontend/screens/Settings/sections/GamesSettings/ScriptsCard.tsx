import { useContext, useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { isStore } from 'common/storeCapabilities'
import type { SteamDirectLaunchView } from 'common/types/steam'
import useSetting from 'frontend/hooks/useSetting'
import { engineStateKey, useEngineState } from 'frontend/state/EngineState'
import { AfterLaunchScriptPath, BeforeLaunchScriptPath } from '../../components'
import SettingsContext from '../../SettingsContext'
import SettingsCard from './SettingsCard'

/**
 * Whether GameLib starts this Steam game itself, and so runs its scripts: a
 * bridge install, or Launch without Steam where the backend says it applies.
 * Who launches decides, not the operating system.
 */
export function gameLibLaunchesSteamGame(facts: {
  bridgeInstall: boolean
  withoutSteam: boolean
  verdict: SteamDirectLaunchView | undefined
}): boolean {
  return (
    facts.bridgeInstall ||
    (facts.withoutSteam && facts.verdict?.applies === true)
  )
}

/** The saved paths are kept while the card is hidden. */
export default function ScriptsCard() {
  const { t } = useTranslation()
  const { isDefault, appName, runner } = useContext(SettingsContext)
  const isSteamGame = !isDefault && isStore(runner, 'steam')
  const [withoutSteam] = useSetting('launchWithoutSteam', false)
  const [verdict, setVerdict] = useState<SteamDirectLaunchView | undefined>()
  const engineState = useEngineState(
    (s) => s.byGame[engineStateKey('steam', appName)]
  )
  const hasState = engineState !== undefined

  useEffect(() => {
    if (!isSteamGame) return
    let cancelled = false
    window.api
      .steamDirectLaunchVerdict(appName)
      .then((view) => {
        if (!cancelled) setVerdict(view)
      })
      .catch(() => undefined)
    return () => {
      cancelled = true
    }
  }, [isSteamGame, appName])

  // The other tabs that load the engine state may not have been opened yet.
  useEffect(() => {
    if (!isSteamGame || hasState) return
    let cancelled = false
    void window.api
      .getEngineState({ runner: 'steam', appName })
      .then((result) => {
        if (!cancelled && result) useEngineState.getState().set(result)
      })
      .catch(() => undefined)
    return () => {
      cancelled = true
    }
  }, [isSteamGame, appName, hasState])

  if (
    isSteamGame &&
    !gameLibLaunchesSteamGame({
      // True for every bridge install, Steam DRM titles included.
      bridgeInstall: engineState?.overlayEligible === true,
      withoutSteam: withoutSteam === true,
      verdict
    })
  ) {
    return null
  }

  return (
    <SettingsCard title={t('gamelib:settings.cards.scripts', 'Scripts')}>
      <BeforeLaunchScriptPath />
      <AfterLaunchScriptPath />
    </SettingsCard>
  )
}
