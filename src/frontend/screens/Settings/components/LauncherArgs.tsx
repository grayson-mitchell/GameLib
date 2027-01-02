import { useContext, useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome'
import { faExclamationTriangle } from '@fortawesome/free-solid-svg-icons'
import { isStore } from 'common/storeCapabilities'
import type { SteamDirectLaunchView } from 'common/types/steam'
import { InfoBox, TextInputField } from 'frontend/components/UI'
import useSetting from 'frontend/hooks/useSetting'
import { launchOptionsQuotingProblem } from 'frontend/helpers/launchOptionsQuoting'
import SettingsContext from '../SettingsContext'
import { describeLaunchWithoutSteamControl } from './LaunchWithoutSteam'

const LauncherArgs = () => {
  const { t } = useTranslation()
  const { isDefault, runner, appName } = useContext(SettingsContext)
  const [launcherArgs, setLauncherArgs] = useSetting('launcherArgs', '')
  const [withoutSteam] = useSetting('launchWithoutSteam', false)
  const [error, setError] = useState('')
  const [verdict, setVerdict] = useState<SteamDirectLaunchView | undefined>()

  // A game started without Steam may ask Steam to start it again. Steam then asks about the
  // arguments, and ignores every start of the game until that is answered (quick 270102-idd).
  const mayBeAsked =
    !isDefault &&
    isStore(runner, 'steam') &&
    withoutSteam === true &&
    launcherArgs.trim() !== ''

  useEffect(() => {
    setVerdict(undefined)
    if (!mayBeAsked) return
    let cancelled = false
    window.api
      .steamDirectLaunchVerdict(appName)
      .then((v) => {
        if (!cancelled) setVerdict(v)
      })
      .catch(() => undefined) // no verdict, no note
    return () => {
      cancelled = true
    }
  }, [mayBeAsked, appName])

  const control = describeLaunchWithoutSteamControl(verdict, mayBeAsked)
  const showSteamNote = control.kind === 'toggle' && control.warn

  const handleLauncherArgs = (newValue: string) => setLauncherArgs(newValue)

  useEffect(() => {
    // First: the only problem here that makes Play refuse the launch.
    const quoting = launchOptionsQuotingProblem(launcherArgs)

    // The messages never include the typed text, which may hold a password.
    if (quoting === 'unterminatedQuote') {
      setError(
        t(
          'gamelib:settings.fields.launchArguments.error.unterminatedQuote',
          'A quote here is never closed. Add the closing quote.'
        )
      )
    } else if (quoting === 'loneBackslash') {
      setError(
        t(
          'gamelib:settings.fields.launchArguments.error.loneBackslash',
          'This ends in a lone backslash. Remove it, or put a character after it.'
        )
      )
    } else if (launcherArgs.match(/%command/)) {
      setError(
        t(
          'options.gameargs.error.command',
          'The %command% syntax from Steam is not valid as game arguments.'
        )
      )
    } else if (launcherArgs.match(/[A-Z_]+=\S/)) {
      setError(
        t(
          'options.gameargs.error.env',
          'Environment variables must be configured in the table below.'
        )
      )
    } else {
      setError('')
    }
  }, [launcherArgs])

  if (isDefault) {
    return <></>
  }

  const launcherArgsInfo = (
    <InfoBox text="infobox.help" iconOnly>
      {t(
        'gamelib:settings.fields.launchArguments.help',
        'Passed to the game executable after its own arguments, for example -nolauncher to skip the launcher in some games.'
      )}
      {isStore(runner, 'steam') && (
        <>
          {' '}
          {t(
            'gamelib:settings.fields.launchArguments.helpSteam',
            'When the game starts through the Steam app, Steam may ask you to allow these arguments.'
          )}
        </>
      )}
    </InfoBox>
  )

  let errorDiv = <></>
  if (error) {
    errorDiv = <p className="error">{error}</p>
  }

  return (
    <>
      <TextInputField
        label={t(
          'gamelib:settings.fields.launchArguments.label',
          'Launch arguments'
        )}
        htmlId="launcherArgs"
        placeholder={t('options.gameargs.placeholder')}
        value={launcherArgs}
        onChange={handleLauncherArgs}
        afterInput={errorDiv}
        labelHelp={launcherArgsInfo}
      />
      {showSteamNote && (
        <div className="settingsWarning" role="note">
          <FontAwesomeIcon icon={faExclamationTriangle} />
          <span>
            {t(
              'gamelib:settings.fields.launchArguments.askedBySteam',
              "Launch without Steam is on, but this game may still ask Steam to start it. Steam then asks you to allow these arguments, perhaps behind the game, and won't start the game again until you answer."
            )}
          </span>
        </div>
      )}
    </>
  )
}

export default LauncherArgs
