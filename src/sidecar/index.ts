/**
 * Stub sidecar entry (Phase 98.5).
 *
 * The shell no longer spawns this entry: the backend it used to boot is
 * deleted. The file exists only so that `pnpm build:sidecar`,
 * `pnpm build:sidecar-sea` and `pnpm smoke:sidecar` keep working until
 * Phase 99 removes them together with the SEA binary.
 *
 * It writes the READY sentinel the smoke looks for, then keeps stdin open.
 * At stdin EOF nothing else holds the event loop, so the process drains and
 * exits 0 (the sidecar exit contract: no explicit exit call). It creates no
 * timer, watcher or socket.
 */

process.stdout.write('__GAMELIB_SIDECAR_READY__\n')
process.stdin.resume()

export {}
