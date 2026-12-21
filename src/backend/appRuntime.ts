/**
 * The boot-owned app runtime (66.4-17, D-05).
 *
 * The launch / known-fixes long tail's former module-level state (the backend
 * event bus) lives in per-file `createX()` closures. The launch single-flight table is Rust's since 88.3-18
 * (D-04); its TS glue left this bundle in 90.2-25, when the Steam dispatch it served moved into Rust.
 * The known-fix overlay install single-flight left this bundle in 88-14: Rust's `KnownFixCtx` owns it. The CrossOver
 * index fetch layer and lookups were Rust's from 86-19 and left this bundle with the TS module (86-24).
 * This bundle builds one of each, once per boot, in the 'app-runtime' boot step, and consumers reach it through `Pick<AppRuntime, ...>` slices (D-01).
 *
 * Construction only allocates an emitter: it does no I/O, arms no timer and adds no
 * listener (sidecar exit contract).
 */
import type { FrontendMessageDeps } from 'backend/host/frontendMessage'
import { createBackendEvents } from './backend_events'
import type { BackendEventBus } from './backend_events'

export interface AppRuntime {
  /** The typed backend event bus: one emitter per boot. */
  events: BackendEventBus
}

/** One event bus per boot (the frontend-ready flag is Rust's since 98.4-07). */
export function createAppRuntime(): AppRuntime {
  return {
    events: createBackendEvents()
  }
}

/** What a consumer reads from the boot's app runtime: exactly the members it uses (D-01 slice). */
export interface AppRuntimeSlice<K extends keyof AppRuntime> {
  appRuntime: Pick<AppRuntime, K>
}

/**
 * What the game-status and progress helpers (`sendGameStatusUpdate`, `sendProgressUpdate`) need: the
 * renderer push and the boot's event bus. The bus half feeds the install stall watchdog.
 */
export type StatusUpdateDeps = FrontendMessageDeps & AppRuntimeSlice<'events'>
