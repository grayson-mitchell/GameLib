import { useContext, useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { isStore } from 'common/storeCapabilities'
import { InfoBox, TextInputField } from 'frontend/components/UI'
import useSetting from 'frontend/hooks/useSetting'
import { launchOptionsQuotingProblem } from 'frontend/helpers/launchOptionsQuoting'
import SettingsContext from '../SettingsContext'

const LauncherArgs = () => {
  const { t } = useTranslation()
  const { isDefault, runner } = useContext(SettingsContext)
  const [launcherArgs, setLauncherArgs] = useSetting('launcherArgs', '')
  const [error, setError] = useState('')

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
  )
}

export default LauncherArgs
