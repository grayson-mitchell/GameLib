import { useContext, useState } from 'react'
import { useTranslation } from 'react-i18next'
import type { GameInfo } from 'common/types'
import { hasCapability } from 'common/storeCapabilities'
import { repair } from 'frontend/helpers'
import { pushVerifyOutcome } from 'frontend/state/ActionOutcomeNotice'
import GameContext from '../../../GameContext'
import GameVersionModal from '../../../ModifyInstallModal/GOG/GameVersionModal'
import { gogVersionChoice } from '../../../ModifyInstallModal/GOG/versionChoice'
import type {
  InstallActionGate,
  InstallActionId
} from '../../actions/installActionGates'
import { useRowAction } from '../../actions/rowAction'
import { FactAction, FactRow } from './FactRow'
import { gateReasonText } from './gateReasonText'
import WhatsNewLink from './WhatsNewLink'

interface Props {
  gameInfo: GameInfo
  gates: Record<InstallActionId, InstallActionGate>
  handleUpdate: () => void
  hasUpdate: boolean
}

/**
 * quick 261229-c3f: Change version… and the dialog it opens. Its Apply queues
 * the same kind of update as Modify…, so it takes the modify gate.
 */
const ChangeVersionAction = ({
  gameInfo,
  gate
}: {
  gameInfo: GameInfo
  gate: InstallActionGate
}) => {
  const { t } = useTranslation('gamelib')
  const [open, setOpen] = useState(false)

  return (
    <>
      <FactAction
        label={t(
          'gamelib:gamepage.installTab.changeVersion',
          'Change version…'
        )}
        disabled={gate.disabled}
        disabledReason={
          gate.reason ? gateReasonText(gate.reason, t) : undefined
        }
        onClick={() => setOpen(true)}
      />
      {open && (
        <GameVersionModal gameInfo={gameInfo} onClose={() => setOpen(false)} />
      )}
    </>
  )
}

/**
 * Phase 100 (D-01, D-10, D-11, D-13, D-19): the Version fact with Verify,
 * Update and What's new beside it.
 *
 * The row renders for every installed store-catalogue game. A missing version
 * (bridge installs, an ACF buildid of 0) reads Unknown and never "up to date",
 * so Verify stays reachable (CR-01, D-14).
 *
 * Verify starts at once with no confirmation (D-13) and answers how it ended
 * (quick 261227-hqh). Every ending but a stop goes to an outcome notice,
 * whatever page is open (quick 261231-eq7). A failed answer and a rejection
 * also show inline with Retry (D-18), and the line says when too little free
 * disk space was the cause (quick 270102-i7p). A failure found with the connection down
 * arrives as `offline` and has no Retry. The runner's own error dialog can
 * still come first for some failures; it does not say that Verify failed.
 * Update calls the page's `handleUpdate` unchanged. Both buttons read their
 * busy label from the game's status while GameStatus remains the only progress
 * readout.
 *
 * quick 261229-c3f: a GOG game's version is chosen here, through Change
 * version…. It is gated by `gates.modify`, not `gates.update`: applying it
 * queues the same kind of update as Modify… on the Size row. A pinned game says
 * so in place of "available" and "up to date", and its Update is greyed, since
 * an update would install the newest version and leave the pin on.
 */
const VersionRow = ({ gameInfo, gates, handleUpdate, hasUpdate }: Props) => {
  const { t } = useTranslation('gamelib')
  const { is, runner, gameInstallInfo } = useContext(GameContext)
  const verifyRow = useRowAction('repair', gameInfo.app_name)
  const [noSpace, setNoSpace] = useState(false)
  const isSideloaded = !hasCapability(runner, 'hasStoreCatalog')
  const version = gameInfo.install.version

  if (
    !gameInfo.is_installed ||
    isSideloaded ||
    gameInfo.thirdPartyManagedApp ||
    gameInfo.install.platform === 'Browser'
  ) {
    return null
  }

  const availableVersion = gameInstallInfo?.game.version
  const choice = gogVersionChoice(gameInfo, gameInstallInfo)

  const runVerify = () => {
    // A Verify outlives a visit to the page, so the notice names its own game.
    const game = {
      appName: gameInfo.app_name,
      runner: gameInfo.runner,
      title: gameInfo.overrides?.title ?? gameInfo.title
    }

    return verifyRow.run(
      async () => {
        try {
          const result = await repair(game.appName, game.runner)
          pushVerifyOutcome(game, result)
          setNoSpace(result.outcome === 'notEnoughSpace')
          return result
        } catch (error) {
          pushVerifyOutcome(game, { outcome: 'failed' })
          setNoSpace(false)
          throw error
        }
      },
      ({ outcome }) => outcome === 'failed' || outcome === 'notEnoughSpace'
    )
  }

  const pinnedText = choice?.pinned
    ? choice.older
      ? t(
          'gamelib:gamepage.installTab.pinnedOlder',
          '· pinned to an older version'
        )
      : t('gamelib:gamepage.installTab.pinned', '· pinned to this version')
    : undefined
  const unknownText = t('gamelib:gamepage.installTab.versionUnknown', 'Unknown')

  const availableText = availableVersion
    ? t('gamelib:gamepage.installTab.available', '· {{version}} available', {
        version: availableVersion
      })
    : t('gamelib:gamepage.installTab.availableNoVersion', '· update available')

  const reasonFor = (gate: InstallActionGate) =>
    gate.reason ? gateReasonText(gate.reason, t) : undefined

  // The gate's own reason wins while the gate is closed.
  const updateReason =
    reasonFor(gates.update) ??
    (choice?.pinned
      ? t(
          'gamelib:gamepage.installTab.reason.pinned',
          'This game is pinned. Use Change version… to update it'
        )
      : undefined)

  return (
    <FactRow
      label={t('gamelib:gamepage.installTab.version', 'Version')}
      valueTitle={
        choice?.pinned
          ? t(
              'gamelib:gamepage.installTab.pinnedTitle',
              "{{version}}: GameLib doesn't update this game while it is pinned",
              { version: version || unknownText }
            )
          : version
      }
      failure={
        verifyRow.phase === 'failed'
          ? {
              message: noSpace
                ? t(
                    'gamelib:gamepage.installTab.failure.verifyNoSpace',
                    'Verify failed. There is not enough free disk space.'
                  )
                : t(
                    'gamelib:gamepage.installTab.failure.verify',
                    'Verify failed. Details are in the log.'
                  ),
              retryLabel: t('gamelib:gamepage.installTab.retry', 'Retry'),
              onRetry: runVerify,
              retryDisabled: gates.verify.disabled,
              retryDisabledReason: reasonFor(gates.verify)
            }
          : undefined
      }
      actions={
        <>
          {gates.verify.show && (
            <FactAction
              label={t('gamelib:gamepage.installTab.verify', 'Verify')}
              busy={verifyRow.phase === 'busy' || is.reparing}
              busyLabel={t(
                'gamelib:gamepage.installTab.busy.verifying',
                'Verifying…'
              )}
              disabled={gates.verify.disabled}
              disabledReason={reasonFor(gates.verify)}
              onClick={runVerify}
            />
          )}
          {gates.update.show && (
            <FactAction
              label={t('gamelib:gamepage.installTab.update', 'Update')}
              busy={is.updating}
              busyLabel={t(
                'gamelib:gamepage.installTab.busy.updating',
                'Updating…'
              )}
              disabled={gates.update.disabled || choice?.pinned}
              disabledReason={updateReason}
              onClick={handleUpdate}
            />
          )}
          {gates.modify.show && choice?.canChange && (
            <ChangeVersionAction gameInfo={gameInfo} gate={gates.modify} />
          )}
          {gates.whatsNew.show && <WhatsNewLink />}
        </>
      }
    >
      {pinnedText ? (
        <>
          {version || unknownText} {pinnedText}
        </>
      ) : version ? (
        <>
          {version}{' '}
          {hasUpdate ? (
            <span className="fact__value--warning">{availableText}</span>
          ) : (
            t('gamelib:gamepage.installTab.upToDate', '· up to date')
          )}
        </>
      ) : (
        <>
          {unknownText}
          {hasUpdate && (
            <>
              {' '}
              <span className="fact__value--warning">{availableText}</span>
            </>
          )}
        </>
      )}
    </FactRow>
  )
}

export default VersionRow
