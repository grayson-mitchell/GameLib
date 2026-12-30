import { useContext, useEffect, useReducer, useState } from 'react'
import { useTranslation } from 'react-i18next'
import type { GameInfo, InterruptedMove } from 'common/types'
import useUiState from 'frontend/state/uiState'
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
 * under the Location value, with its two ways out. Finish asks nothing: the
 * folder was picked when the move was started, and the backend names it.
 * Delete leftover asks first and sends only the record's id (D-04: the backend
 * puts the files only that folder holds back into the install folder first).
 * Starting either action dismisses the other's failure.
 */
export function InterruptedMoveRow({
  gameInfo,
  gates,
  move,
  onSettled
}: RowProps) {
  const { t } = useTranslation('gamelib')
  const { is } = useContext(GameContext)
  const showDialogModal = useUiState((s) => s.showDialogModal)
  const { app_name: appName, runner } = gameInfo
  const { id, folder, resumeInto } = move
  const finishRow = useRowAction('moveInstall', appName)
  const deleteRow = useRowAction('deleteMoveLeftover', appName)
  const deleting = deleteRow.phase === 'busy'

  // D-01: no line while the game moves, except the one whose own delete reads
  // as that move. The row stays mounted, so what its action ends with is kept.
  if (is.moving && !deleting) return null

  async function finish() {
    if (resumeInto === null) return
    deleteRow.dismiss()
    await finishRow.run(
      () => window.api.moveInstall({ appName, path: resumeInto, runner }),
      undefined,
      (error) => isInvokeTimeout(error) && isStatusMoving(appName)
    )
    onSettled()
  }

  async function deleteLeftover() {
    finishRow.dismiss()
    await deleteRow.run(
      () => window.api.deleteMoveLeftover(appName, runner, id),
      (deleted) => !deleted
    )
    onSettled()
  }

  function askToDelete() {
    showDialogModal({
      showDialog: true,
      title: t(
        'gamelib:gamepage.installTab.interruptedMove.deleteTitle',
        'Delete the leftover folder?'
      ),
      message: t(
        'gamelib:gamepage.installTab.interruptedMove.deleteMessage',
        "This deletes {{folder}}. Any of the game's files that are only there are put back into its install folder first.",
        { folder }
      ),
      buttons: [
        { text: t('gamepage:box.yes'), onClick: deleteLeftover },
        { text: t('gamepage:box.no') }
      ]
    })
  }

  const canFinish = resumeInto !== null && gates.move.show
  const gateReason = gates.move.reason
    ? gateReasonText(gates.move.reason, t)
    : undefined

  const failed =
    deleteRow.phase === 'failed'
      ? {
          message: t(
            'gamelib:gamepage.installTab.interruptedMove.deleteFailed',
            "Couldn't delete the leftover folder. Details are in the log."
          ),
          onRetry: askToDelete
        }
      : canFinish && finishRow.phase === 'failed'
        ? {
            message: t(
              'gamelib:gamepage.installTab.interruptedMove.finishFailed',
              "Couldn't finish the move. Details are in the log."
            ),
            onRetry: finish
          }
        : undefined
  const failure = failed && {
    ...failed,
    retryLabel: t('gamelib:gamepage.installTab.retry', 'Retry'),
    retryDisabled: gates.move.disabled,
    retryDisabledReason: gateReason
  }

  return (
    <FactRow
      label=""
      className="fact--interruptedMove"
      valueTitle={folder}
      failure={failure}
      actions={
        <>
          {canFinish && (
            <FactAction
              label={t(
                'gamelib:gamepage.installTab.interruptedMove.finish',
                'Finish move'
              )}
              busy={finishRow.phase === 'busy'}
              busyLabel={t(
                'gamelib:gamepage.installTab.busy.moving',
                'Moving…'
              )}
              disabled={gates.move.disabled}
              disabledReason={gateReason}
              onClick={finish}
            />
          )}
          {gates.move.show && (
            <FactAction
              label={t(
                'gamelib:gamepage.installTab.interruptedMove.delete',
                'Delete leftover'
              )}
              busy={deleting}
              busyLabel={t(
                'gamelib:gamepage.installTab.interruptedMove.deleting',
                'Deleting…'
              )}
              disabled={gates.move.disabled}
              disabledReason={gateReason}
              onClick={askToDelete}
            />
          )}
        </>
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
        // No list reads as no leftover: nothing is offered on an answer that is not one.
        if (current) setHeld({ game, moves: Array.isArray(moves) ? moves : [] })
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
