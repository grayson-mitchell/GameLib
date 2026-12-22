import { ButtonOptions, DialogType } from 'common/types'
import type { IpcRendererEvent } from 'common/types/hostTypes'
import useUiState from 'frontend/state/uiState'
import { markDialogListenerRegistered } from 'frontend/state/dialogListenerReady'
import { ackWhenVisible } from './ackWhenVisible'
import { configStore } from 'frontend/helpers/stores'
import { useEffect, useRef } from 'react'
import { useNavigate } from 'react-router-dom'
import { useTranslation } from 'react-i18next'
import type { TFunction } from 'i18next'
import MessageBoxModal from './components/MessageBoxModal'
import { DialogModalOptions } from 'frontend/types'

// 37-02 (D-07): maps a button's serializable `action` discriminator to a
// real handler. `onClick` does not survive the backend's
// sendFrontendMessage('showDialog', ...) structured-clone/JSON hop, so
// every affordance a backend-composed button needs must be threaded through
// this enum instead of a function. Kept exhaustive over the `action` union
// (common/types.ts's ButtonOptions) so an unrecognized/future value falls
// through to "no handler attached" rather than a silently-wrong default.
// 260919-sch: added the VCRuntime download/skip and Snap-warning suppress
// actions, moved off the native dialog shim onto this renderer-side path.
type ResolveButtonActionDeps = {
  navigate: ReturnType<typeof useNavigate>
  t: TFunction
  showDialogModal: (options: DialogModalOptions) => void
}

function resolveButtonAction(
  action: ButtonOptions['action'],
  { navigate, t, showDialogModal }: ResolveButtonActionDeps
): (() => void) | undefined {
  switch (action) {
    case 'steamSignIn':
      return () => navigate('/login')
    case 'vcRuntimeSkip':
      return () => configStore.set('skipVcRuntime', true)
    case 'snapWarningSuppress':
      return () => configStore.set('showSnapWarning', false)
    case 'vcRuntimeDownload':
      return () => {
        window.api.openExternalUrl(
          'https://aka.ms/vs/17/release/vc_redist.x86.exe'
        )
        window.api.openExternalUrl(
          'https://aka.ms/vs/17/release/vc_redist.x64.exe'
        )
        showDialogModal({
          message: t(
            'box.vcruntime.install.message',
            'The download links for the Visual C++ Runtimes have been opened. Please install both the x86 and x64 versions.'
          ),
          type: 'MESSAGE',
          buttons: [{ text: t('box.ok', 'OK') }]
        })
      }
    case undefined:
      return undefined
    default: {
      // Exhaustiveness guard — a new `action` literal added to ButtonOptions
      // without a case here fails `tsc`, not silently drops the button.
      const _exhaustive: never = action
      return _exhaustive
    }
  }
}

export default function DialogHandler() {
  const { dialogModalOptions, showDialogModal } = useUiState.keys(
    'dialogModalOptions',
    'showDialogModal'
  )
  const navigate = useNavigate()
  const { t } = useTranslation()
  // Read from inside the long-lived listener without resubscribing it.
  const dialogOpenRef = useRef(false)
  dialogOpenRef.current = Boolean(dialogModalOptions.showDialog)

  useEffect(() => {
    const onMessage = (
      e: IpcRendererEvent,
      title: string,
      message: string,
      type: DialogType,
      buttons?: Array<ButtonOptions>,
      ackId?: string
    ) => {
      // 261116-han: most backend callers send no buttons, which rendered a
      // dialog closable only by its window control. A backend frame cannot
      // carry custom controls, so give it a plain dismiss. Renderer callers
      // that pass `buttons: []` on purpose do not come through here.
      const frameButtons: Array<ButtonOptions> = buttons?.length
        ? buttons
        : [{ text: t('box.ok', 'OK') }]
      // 37-02 (D-07): attach a real onClick for any button carrying a
      // recognized `action` discriminator BEFORE showDialogModal renders it.
      // Buttons with no `action` (the vast majority) pass through untouched.
      const mappedButtons = frameButtons.map((button) =>
        button.action
          ? {
              ...button,
              onClick: resolveButtonAction(button.action, {
                navigate,
                t,
                showDialogModal
              })
            }
          : button
      )
      // Renderer-side half of the display check: the backend can only log
      // "frame sent", so record here that the frame arrived, whether it
      // replaces an open dialog (the renderer holds one at a time), and the
      // document state. Title only, never the body.
      window.api.logInfo(
        `[dialog] showDialog frame received title="${title}" ackId=${ackId ?? 'none'} replacesOpenDialog=${dialogOpenRef.current} visibility=${document.visibilityState} hasFocus=${document.hasFocus()}`
      )
      showDialogModal({ title, message, type, buttons: mappedButtons, ackId })
    }

    const removeHandleShowDialogListener =
      window.api.handleShowDialog(onMessage)
    // The boot holds frontendReady (and so the shell's held dialogs) for this.
    markDialogListenerRegistered()

    //useEffect unmount
    return () => {
      removeHandleShowDialogListener()
    }
  }, [navigate, t, showDialogModal])

  // Ack only once THIS dialog is the one rendered (a queued dialog waits its turn) and the
  // document is visible; the backend turns the ack into `display=confirmed`.
  const {
    showDialog: dialogOpen,
    ackId: openAckId,
    dialogKey: openKey
  } = dialogModalOptions
  useEffect(() => {
    if (!dialogOpen) return
    // Records state only: this dialog is current. Only the ack
    // (display=confirmed) proves it was visible.
    window.api.logInfo(
      `[dialog] current ackId=${openAckId ?? 'none'} key=${openKey ?? 'none'}`
    )
  }, [dialogOpen, openKey, openAckId])
  useEffect(() => {
    if (!dialogOpen || !openAckId) return undefined
    return ackWhenVisible(openAckId, window.api.dialogDisplayed, document)
  }, [dialogOpen, openAckId])

  return (
    <>
      {dialogModalOptions.showDialog && (
        <MessageBoxModal
          key={dialogModalOptions.dialogKey}
          type={dialogModalOptions.type ? dialogModalOptions.type : 'MESSAGE'}
          title={dialogModalOptions.title ? dialogModalOptions.title : ''}
          message={dialogModalOptions.message ? dialogModalOptions.message : ''}
          buttons={dialogModalOptions.buttons ? dialogModalOptions.buttons : []}
          className={dialogModalOptions.className}
          onClose={() => {
            window.api.logInfo(
              `[dialog] closed ackId=${dialogModalOptions.ackId ?? 'none'} key=${dialogModalOptions.dialogKey ?? 'none'}`
            )
            if (dialogModalOptions.onClose) return dialogModalOptions.onClose()
            showDialogModal({
              showDialog: false,
              dialogKey: dialogModalOptions.dialogKey
            })
          }}
        />
      )}
    </>
  )
}
