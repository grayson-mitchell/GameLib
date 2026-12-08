import { sidecarInternalSendArgs } from 'common/types/ipc/sidecarInternal'
import type { IpcRegistry } from 'backend/sidecar/ipcRegistry'

/**
 * Registers the shell's `legendaryLibraryChanged` frame (Phase 91.1, 91.1-14, D-23) with a sink that validates it and drops it.
 *
 * Rust's Epic library state sends one frame per change (`gamelib-legendary` `mirror.rs`) from the moment a Rust op writes it,
 * and the IPC coverage gate (`ipcSchemaCoverage.test.ts`) wants every channel the schema table names to be registered. The TS
 * mirror that reads the frames is 91.1-17 (`LegendaryLibraryMirror`, which replaces this call in `handlers.ts` with its own
 * listener), and its first reader is 91.2, so until then nothing keeps a frame: this is the placeholder, not a mirror.
 *
 * The frame is shell-originated (not in the renderer allow-list). One call at boot; it creates no timer or handle (sidecar exit
 * contract), and holds no state, so a frame that does not parse is dropped like one that does.
 */
export function registerLegendaryLibraryFrameSink(
  ipc: Pick<IpcRegistry, 'on'>
): void {
  ipc.on('legendaryLibraryChanged', (_event: unknown, ...args: unknown[]) => {
    sidecarInternalSendArgs.legendaryLibraryChanged.safeParse(args)
  })
}
