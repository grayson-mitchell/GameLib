/**
 * (92.3-18: the nile TypeScript manager is deleted; the Amazon stop is Rust's `nile_stop_game` and the router's, held by `nileRouter.test.ts`, and
 * the one nile auth call that passed `nileAuth` went to Rust with `nile/user.ts`, so its call-site check is gone with it.)
 * (92.3-16: the sideload TypeScript manager is deleted; the sideload stop is Rust's `sideload_stop` and the router's, held by
 * `sideloadRouter.test.ts` and the crate's `stop.rs`.)
 *
 * The last TS call sites of the command runner (Phase 88.2, 88.2-22, D-02, the 82 amendment).
 *
 * (98.3-10: the D-07 and 88.2-30 cases went with the routers' `stop()`. Stop is Rust's `gamelib_app::kill`, held by its
 * goldens and by `game_control_native`'s tests.)
 *
 * - D-02: the auth runner calls pass the name of a Rust sanitizer, never a function; gog's two went to Rust with the GOG TypeScript
 *   (92.1-16) and nile's one with the nile TypeScript (92.3-18).
 * - the 82 amendment: the launcher's folder-missing prompt is Rust's (golden/funnel); gog's own deleted-folder call went to Rust with the GOG
 *   TypeScript (92.1-16, golden/launch).
 */
import { readFileSync } from 'fs'
import { join } from 'path'

import { stripSourceComments } from 'backend/testUtils/stripSourceComments'

const BACKEND = join(__dirname, '..')
const source = (relative: string) =>
  stripSourceComments(readFileSync(join(BACKEND, relative), 'utf8'))

describe('the auth runner calls pass the name of a Rust sanitizer (D-02, T-88.2-33)', () => {
  it('the option type is the two names, not a function', () => {
    expect(readFileSync(join(BACKEND, '../common/types.ts'), 'utf8')).toMatch(
      /logSanitizer\?: 'gogAuth' \| 'nileAuth'/
    )
  })
})

describe('the folder-missing prompt is asked in Rust through askForceUninstall (the 82 amendment)', () => {
  // 88.3-17: the launcher's folder-missing case (ask first, then report done and abort) was a TS-funnel test. The funnel is
  // deleted; the case lives on as `golden/funnel` `funnel--folder-missing-asks-and-aborts`, which `gamelib-launch/tests/funnel.rs`
  // replays in Rust.

  it('no non-test file still imports errorHandler or askForceUninstall from backend/utils', () => {
    for (const file of ['launchrust/launcher.ts']) {
      const text = source(file)
      expect(text).not.toMatch(/\berrorHandler\b/)
      expect(text).not.toMatch(
        /import\s*{[^}]*\baskForceUninstall\b[^}]*}\s*from\s*['"](\.\/utils|\.\.\/\.\.\/utils|backend\/utils)['"]/
      )
    }
  })
})
