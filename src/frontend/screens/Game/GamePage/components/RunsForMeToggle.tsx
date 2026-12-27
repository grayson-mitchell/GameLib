import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import useUiState from 'frontend/state/uiState'
import useLibraryState from 'frontend/state/libraryState'
import { runsForMeKey, isRunsForMeOn } from 'common/runsForMe'
import type { GameInfo } from 'common/types'
import {
  isInvokeTimeout,
  optimisticChecked,
  useRowAction
} from '../actions/rowAction'
import { SwitchRow } from './InstallTab/SwitchRow'

interface Props {
  gameInfo: GameInfo
}

/**
 * Quick 261029-mkz (U-1): per-game "Runs for me" override. macOS only, and
 * only for games that are not Mac-native (those are already "Runs natively").
 * Persisted by the backend; the returned map is written straight into the
 * slice (the `runsForMeChanged` push also arrives, both idempotent).
 *
 * Phase 100 (D-01, D-12, D-18, D-24): a switch row in Library & integration.
 * The switch moves at once to the position captured at click time, so the
 * `runsForMeChanged` push that precedes the answer cannot move the knob or turn
 * the aside round. The confirmed value is only ever the slice the backend
 * writes, so a failed write snaps back, shows fixed text with Retry and logs the
 * raw error. An invoke timeout is not a failure (CR-02): the row hands off to
 * the slice.
 */
const RunsForMeToggle = ({ gameInfo }: Props) => {
  const { t: tGamelib } = useTranslation('gamelib')
  const platform = useUiState((s) => s.platform)
  const { runsForMe } = useLibraryState.keys('runsForMe')
  const { app_name: appName, runner } = gameInfo
  const row = useRowAction('setRunsForMe', appName)
  // D-24: the requested position while the call runs, null otherwise.
  const [target, setTarget] = useState<boolean | null>(null)

  if (platform !== 'darwin' || gameInfo.is_mac_native === true) {
    return null
  }

  const state = runsForMe[runsForMeKey(appName, runner)]
  const confirmed = isRunsForMeOn(state)
  const checked = optimisticChecked(confirmed, target)
  // The direction of the running call, not of the slice, which the push moves
  // before the call answers.
  const turningOn = target ?? !confirmed

  const handleToggle = async () => {
    const next = !confirmed
    setTarget(next)
    try {
      await row.run(
        async () => {
          const map = await window.api.setRunsForMe({
            appName,
            runner,
            on: next
          })
          useLibraryState.getState().setRunsForMe(map)
        },
        undefined,
        isInvokeTimeout
      )
    } finally {
      setTarget(null)
    }
  }

  const description = tGamelib(
    'info.runsForMe.description',
    'Mark this game as working on this Mac, whatever its CrossOver rating says. GameLib turns this on by itself after the game has run for a minute, unless you have turned it off.'
  )
  const autoSet = tGamelib(
    'info.runsForMe.autoSet',
    'Turned on automatically after a play session of a minute or more'
  )

  return (
    <SwitchRow
      id="runsForMe"
      label={tGamelib('info.runsForMe.label', 'Runs for me')}
      description={state === 'auto' ? `${description} ${autoSet}` : description}
      checked={checked}
      busy={row.phase === 'busy'}
      busyLabel={
        turningOn
          ? tGamelib('gamepage.installTab.switch.turningOn', 'Turning on…')
          : tGamelib('gamepage.installTab.switch.turningOff', 'Turning off…')
      }
      failure={
        row.phase === 'failed'
          ? {
              message: tGamelib(
                'gamepage.installTab.runsForMe.failed',
                "Couldn't save Runs for me. Details are in the log."
              ),
              retryLabel: tGamelib('gamepage.installTab.retry', 'Retry'),
              onRetry: handleToggle
            }
          : undefined
      }
      onToggle={handleToggle}
    />
  )
}

export default RunsForMeToggle
