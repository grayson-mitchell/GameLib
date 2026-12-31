import type { IpcRendererEvent } from 'common/types/hostTypes'
import { create } from 'zustand'
import type {
  SteamClientUpdate,
  SteamClientUpdatesPayload
} from 'common/types/steam'
import useLibraryState from './libraryState'

interface SteamClientUpdatesStore {
  /** The updates of the newest snapshot. */
  updates: SteamClientUpdate[]
}

// Quick 261231-gjo: the updates the Steam client runs by itself. Written ONLY from the backend
// `steamClientUpdates` push, which carries the whole list each time, so a page that reloads is right
// again at the next one. Read by the Downloads page's "Managed by Steam" section.
export const useSteamClientUpdates = create<SteamClientUpdatesStore>()(() => ({
  updates: []
}))

const isAppId = (value: unknown): value is string =>
  typeof value === 'string' && /^[0-9]{1,10}$/.test(value)

const isUpdate = (value: unknown): value is SteamClientUpdate => {
  if (!value || typeof value !== 'object') return false
  const { appName, percent, bytes } = value as Partial<SteamClientUpdate>
  return (
    isAppId(appName) &&
    Number.isFinite(percent) &&
    (bytes === undefined || typeof bytes === 'string')
  )
}

// A payload of the wrong shape changes nothing; a wrong entry of a good one is left out. A finished
// update takes its game's update badge with it, on whatever page the user is.
export const handleSteamClientUpdatesSignal = (
  _e: IpcRendererEvent,
  payload: SteamClientUpdatesPayload
): void => {
  if (!payload || typeof payload !== 'object') return
  const { updates, finished } = payload
  if (!Array.isArray(updates) || !Array.isArray(finished)) return
  useSteamClientUpdates.setState({ updates: updates.filter(isUpdate) })
  for (const appName of finished.filter(isAppId)) {
    useLibraryState.getState().dropGameUpdate(appName, 'steamClientUpdate')
  }
}
