import { makeHandlerInvoker } from '../ipc'

export const removeShortcut = makeHandlerInvoker('removeShortcut')
export const addShortcut = makeHandlerInvoker('addShortcut')
export const moveInstall = makeHandlerInvoker('moveInstall')
/** @public reached only as `window.api.getInterruptedMoves` through the preload api bundle, which knip cannot trace */
export const getInterruptedMoves = makeHandlerInvoker('getInterruptedMoves')
/** @public reached only as `window.api.deleteMoveLeftover` through the preload api bundle, which knip cannot trace */
export const deleteMoveLeftover = makeHandlerInvoker('deleteMoveLeftover')
export const changeInstallPath = makeHandlerInvoker('changeInstallPath')
export const enableEosOverlay = makeHandlerInvoker('enableEosOverlay')
export const disableEosOverlay = makeHandlerInvoker('disableEosOverlay')
export const isEosOverlayEnabled = makeHandlerInvoker('isEosOverlayEnabled')
export const installEosOverlay = makeHandlerInvoker('installEosOverlay')
export const removeFromSteam = makeHandlerInvoker('removeFromSteam')
export const addToSteam = makeHandlerInvoker('addToSteam')
export const shortcutsExists = makeHandlerInvoker('shortcutsExists')
export const isAddedToSteam = makeHandlerInvoker('isAddedToSteam')
