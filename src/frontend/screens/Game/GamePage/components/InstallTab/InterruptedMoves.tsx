import { useContext, useEffect, useReducer, useState } from 'react'
import { useTranslation } from 'react-i18next'
import type { GameInfo, InterruptedMove } from 'common/types'
import GameContext from '../../../GameContext'
import type {
  InstallActionGate,
  InstallActionId
} from '../../actions/installActionGates'
import {
  isInvokeTimeout,
  reportRowActionFailure,
  useRowAction
} from '../../actions/rowAction'
import { isStatusMoving } from '../../actions/useInstallLocationActions'
import { FactAction, FactRow } from './FactRow'
import { gateReasonText } from './gateReasonText'

interface Props {
  gameInfo: GameInfo
  gates: Record<InstallActionId, InstallActionGate>
}

interface RowProps extends Props {
  move: InterruptedMove
  /** One of this row's actions ended, so the list may have changed. */
  onSettled: () => void
}

/**
 * Quick 261230-l01 (D-01, D-02): one folder an interrupted move left behind,
 * under the Location value, with the action that finishes the move into it.
 * Finish asks nothing: the folder was picked when the move was started, and
 * the backend names it.
 */
export function InterruptedMoveRow({
  gameInfo,
  gates,
  move,
  onSettled
}: RowProps) {
  const { t } = useTranslation('gamelib')
  const { is } = useContext(GameContext)
  const { app_name: appName, runner } = gameInfo
  const { folder, resumeInto } = move
  const finishRow = useRowAction('moveInstall', appName)

  // D-01: no line while the game moves. The row stays mounted, so what its own
  // action ends with is kept.
  if (is.moving) return null

  async function finish() {
    if (resumeInto === null) return
    await finishRow.run(
      () => window.api.moveInstall({ appName, path: resumeInto, runner }),
      undefined,
      (error) => isInvokeTimeout(error) && isStatusMoving(appName)
    )
    onSettled()
  }

  const canFinish = resumeInto !== null && gates.move.show
  const gateReason = gates.move.reason
    ? gateReasonText(gates.move.reason, t)
    : undefined

  const failure =
    canFinish && finishRow.phase === 'failed'
      ? {
          message: t(
            'gamelib:gamepage.installTab.interruptedMove.finishFailed',
            "Couldn't finish the move. Details are in the log."
          ),
          retryLabel: t('gamelib:gamepage.installTab.retry', 'Retry'),
          onRetry: finish,
          retryDisabled: gates.move.disabled,
          retryDisabledReason: gateReason
        }
      : undefined

  return (
    <FactRow
      label=""
      className="fact--interruptedMove"
      valueTitle={folder}
      failure={failure}
      actions={
        canFinish ? (
          <FactAction
            label={t(
              'gamelib:gamepage.installTab.interruptedMove.finish',
              'Finish move'
            )}
            busy={finishRow.phase === 'busy'}
            busyLabel={t('gamelib:gamepage.installTab.busy.moving', 'Moving…')}
            disabled={gates.move.disabled}
            disabledReason={gateReason}
            onClick={finish}
          />
        ) : undefined
      }
    >
      {t(
        'gamelib:gamepage.installTab.interruptedMove.message',
        'A move to {{folder}} was interrupted',
        { folder }
      )}
    </FactRow>
  )
}

/**
 * Quick 261230-l01 (D-01): a line under the Location row for each leftover of
 * an interrupted move. The list is read again when the game starts or stops
 * moving, when it moves elsewhere and when a row's action ends.
 */
const InterruptedMoves = ({ gameInfo, gates }: Props) => {
  const { is } = useContext(GameContext)
  const { app_name: appName, runner } = gameInfo
  const installPath = gameInfo.install.install_path
  const game = `${runner}:${appName}`
  const [held, setHeld] = useState<{ game: string; moves: InterruptedMove[] }>()
  const [reads, readAgain] = useReducer((count: number) => count + 1, 0)

  useEffect(() => {
    // An answer for a game or a page that has changed since is dropped.
    let current = true
    window.api.getInterruptedMoves(appName, runner).then(
      (moves) => {
        if (current) setHeld({ game, moves })
      },
      (error: unknown) => {
        if (!current) return
        reportRowActionFailure({
          action: 'getInterruptedMoves',
          appName,
          error
        })
        setHeld({ game, moves: [] })
      }
    )
    return () => {
      current = false
    }
  }, [appName, runner, game, installPath, is.moving, reads])

  if (held?.game !== game) return null

  return (
    <>
      {held.moves.map((move) => (
        <InterruptedMoveRow
          key={move.id}
          gameInfo={gameInfo}
          gates={gates}
          move={move}
          onSettled={readAgain}
        />
      ))}
    </>
  )
}

export default InterruptedMoves
