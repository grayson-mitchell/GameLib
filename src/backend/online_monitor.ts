import type { ConnectivityStatus } from 'common/types'
import { sidecarInternalSendArgs } from 'common/types/ipc/sidecarInternal'
import {
  RUST_CONNECTIVITY_RECHECK,
  RUST_CONNECTIVITY_STATUS
} from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import type { IpcRegistry } from 'backend/sidecar/ipcRegistry'
import { logError, LogPrefix } from './logger'
import EventEmitter from 'node:events'

/**
 * The sidecar's read-only mirror of connectivity (Phase 98, 98-09). The Rust shell owns it now (`connectivity_native.rs`: the probing, the
 * retry countdown, the offline watch and the renderer's three connectivity channels); this module only lets the TypeScript that still
 * asks "are we online?" keep asking, until Phase 98.5 deletes the sidecar's readers and this file with them.
 *
 * The mirror holds `{status, epoch, seq}` and learns of changes two ways: a seed call to Rust at `start()` (`RUST_CONNECTIVITY_STATUS`,
 * the owner's last push) and a `connectivityMirror` frame on every publish. A push carries `epoch` (one per shell process) and `seq`
 * (one per publish): a frame applies only when its epoch is new or its seq is greater, so a seed that lands after a newer frame, or a
 * frame replayed late, can never roll the status back. Callbacks fire on a change of status, not on every publish (the countdown
 * publishes `retryIn` changes inside one status).
 *
 * Sidecar exit contract: the mirror holds one `ipc.on` listener and one bounded seed request, and creates no timer, watcher, socket or
 * child. Module state is none: everything lives inside `createOnlineMonitor` (`diPhaseGates` `OWNED_66_3`).
 */

export interface OnlineMonitorDeps {
  /** Where the `connectivityMirror` frames arrive. */
  ipc: Pick<IpcRegistry, 'on'>
  /** The sidecar -> Rust request leg: the boot seed and the recheck. */
  rust: RustInvokeDeps
}

export interface OnlineMonitor {
  /** Registers the mirror's frame listener and asks Rust for its current status once. */
  start(): void
  onConnectivityChange(callback: (status: ConnectivityStatus) => unknown): void
  runOnceWhenOnline(callback: () => unknown): void
  isOnline(): boolean
  /** Three-state status for callers that must tell unknown ('check-online') from offline. */
  getConnectivityStatus(): ConnectivityStatus
  recheckConnectivity(reason: string, finding: string): void
}

// A listener's own bug must not derail the mirror: an exception out of `emit` would land in the frame listener and be dropped
// silently, and the next listener would never run.
const guarded = (name: string, listener: () => unknown) => () => {
  try {
    listener()
  } catch (error) {
    logError(
      [`Connectivity listener for '${name}' threw:`, error],
      LogPrefix.Connection
    )
  }
}

export function createOnlineMonitor(deps: OnlineMonitorDeps): OnlineMonitor {
  // Before the seed lands nothing is known: 'check-online' (unknown) is the honest reading and behaves like the old never-assigned status
  // (not online, and a Play falls through to the OS check).
  let status: ConnectivityStatus = 'check-online'
  let epoch: string | undefined
  let seq = 0
  let recheckFailureLogged = false
  const connectivityEmitter = new EventEmitter()

  /** Applies one push when it is newer than what the mirror holds. */
  const apply = (push: {
    status: ConnectivityStatus
    epoch: string
    seq: number
  }) => {
    if (push.epoch === epoch && push.seq <= seq) return
    epoch = push.epoch
    seq = push.seq
    if (push.status === status) return
    status = push.status
    connectivityEmitter.emit(status)
  }

  const isOnline = () => status === 'online'

  return {
    start() {
      // Rust's frames, one per publish. Shell-originated and never renderer-reachable; validated again here with the strict schema, and a
      // malformed one is dropped without printing it.
      deps.ipc.on(
        'connectivityMirror',
        (_event: unknown, ...args: unknown[]) => {
          const parsed =
            sidecarInternalSendArgs.connectivityMirror.safeParse(args)
          if (!parsed.success) return
          apply(parsed.data[0])
        }
      )

      // The seed: what Rust has published so far, which the frames sent before this listener (or before the sidecar existed) never reached.
      // A rejected seed leaves the mirror at 'check-online' until the next frame, which is the honest unknown.
      void deps.rust
        .requestRustInvoke(RUST_CONNECTIVITY_STATUS, [])
        .then((reply) => {
          const parsed = sidecarInternalSendArgs.connectivityMirror.safeParse([
            reply
          ])
          if (parsed.success) apply(parsed.data[0])
        })
        .catch((error: unknown) => {
          logError(
            ['Connectivity mirror: the status seed failed:', error],
            LogPrefix.Connection
          )
        })
    },

    onConnectivityChange(callback) {
      connectivityEmitter.on(
        'online',
        guarded('online', () => callback('online'))
      )
      connectivityEmitter.on(
        'offline',
        guarded('offline', () => callback('offline'))
      )
      connectivityEmitter.on(
        'check-online',
        guarded('check-online', () => callback('check-online'))
      )
    },

    runOnceWhenOnline(callback) {
      if (isOnline()) {
        callback()
      } else {
        connectivityEmitter.once(
          'online',
          guarded('online', () => callback())
        )
      }
    },

    isOnline,

    getConnectivityStatus: () => status,

    // A fresh check found the machine offline while the mirror says online: hand it to Rust, which owns the probe loop and moves its status
    // back to 'check-online'. Fire and forget; Rust ignores it at any status but online, and the mirror skips the call then too, so a
    // recheck of an offline machine costs no round trip. A failed call is logged once, then dropped: the next frame sets the status.
    recheckConnectivity(reason, finding) {
      if (!isOnline()) return
      void deps.rust
        .requestRustInvoke(RUST_CONNECTIVITY_RECHECK, [reason, finding])
        .catch((error: unknown) => {
          if (recheckFailureLogged) return
          recheckFailureLogged = true
          logError(
            ['Connectivity mirror: the recheck was not delivered:', error],
            LogPrefix.Connection
          )
        })
    }
  }
}
