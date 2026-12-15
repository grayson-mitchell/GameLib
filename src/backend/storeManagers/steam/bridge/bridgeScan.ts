/**
 * The bottle-containment check `moveNative.ts` still calls (Phase 101). The runtime-loaded steam_api dll walk, the
 * Unreal layout and the walk root left TypeScript with the DRM stage (97.3-16); the walks live in Rust
 * (`gamelib-steambridge`, `gamelib-scan`).
 *
 * Boundary: `node:*` only -- no `backend/` alias, no logger, no spawn helpers.
 */

import { isAbsolute, relative, sep } from 'node:path'

/**
 * True iff `candidateAbsPath` resolves to a location strictly inside
 * `rootAbsPath` (steam-two-install-paths-acf-location / MAC32 lesson:
 * `path.join`/string-prefix checks are NOT containment -- use
 * `path.resolve` + `path.relative` and reject an empty result, a result of
 * exactly `..`, one starting with `..` plus the path separator, or an
 * absolute result). A child named like `..foo` is still contained
 * (53-REVIEW IN-03).
 */
export function isContainedWithin(
  rootAbsPath: string,
  candidateAbsPath: string
): boolean {
  const rel = relative(rootAbsPath, candidateAbsPath)
  return (
    rel !== '' &&
    rel !== '..' &&
    !rel.startsWith('..' + sep) &&
    !isAbsolute(rel)
  )
}
