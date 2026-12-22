/**
 * What is left of the sidecar install-flow suite (deleted with the backend in 98.5-09): the move itself is Rust's
 * (`gamelib_app::move_game`), and nothing else compares its inline dialog defaults to the English catalogue.
 */
import { readFileSync } from 'node:fs'
import { join } from 'node:path'

const REPO_ROOT = join(__dirname, '..', '..', '..', '..')
const GAMELIB_CATALOG = JSON.parse(
  readFileSync(join(REPO_ROOT, 'public/locales/en/gamelib.json'), 'utf-8')
) as {
  installFlows: { pathRejectedTitle: string; pathRejectedBodyMove: string }
}

describe('install flows', () => {
  it('the move rejection-dialog catalogue values agree with the Rust inline defaults (Plan 34.6-19, T-34.6-52)', () => {
    const source = readFileSync(
      join(REPO_ROOT, 'src-tauri/crates/gamelib-app/src/move_game.rs'),
      'utf-8'
    )
    const literal = (text: string | undefined) => JSON.stringify(text)
    expect(source).toContain(
      literal(GAMELIB_CATALOG.installFlows.pathRejectedTitle)
    )
    expect(source).toContain(
      literal(GAMELIB_CATALOG.installFlows.pathRejectedBodyMove)
    )
  })
})
