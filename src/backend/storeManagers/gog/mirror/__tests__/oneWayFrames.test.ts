/**
 * The ack-less GOG frames Rust sends the sidecar (Phase 92.1-06, D-22). `gogSignInChanged` has no listener since 92.3-14: the
 * shell's sign-in owner consumes it. There is no awaiting-user frame since 93-22: the stall watchdog is Rust.
 */
import { readFileSync } from 'fs'
import { join } from 'path'
import { stripSourceComments } from 'backend/testUtils/stripSourceComments'

describe('gogSignInChanged', () => {
  test('has no TypeScript listener: the shell consumes the frame (92.3-14)', () => {
    const source = stripSourceComments(
      readFileSync(join(__dirname, '..', 'oneWayFrames.ts'), 'utf8')
    )
    expect(source).not.toMatch(
      /gogSignInChanged|registerGogSignInChangedListener/
    )
    expect(source).not.toMatch(
      /applySignInVerdict|noteSignInSucceeded|noteSignedOut/
    )
  })
})

describe('the listeners', () => {
  test('create no timer, handle or promise and write no store (the sidecar exit contract; Rust is the one writer)', () => {
    const source = stripSourceComments(
      readFileSync(join(__dirname, '..', 'oneWayFrames.ts'), 'utf8')
    )
    expect(source).not.toMatch(/setTimeout|setInterval|new Promise/)
    expect(source).not.toMatch(/gogInstalledGamesStore|gogLibraryStore/)
  })
})
