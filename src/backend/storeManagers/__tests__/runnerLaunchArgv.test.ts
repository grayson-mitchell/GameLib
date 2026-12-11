/**
 * Passthrough game args must never be parsed as runner options (todo
 * `2026-10-05-gamelib-deep-link-launch-args-reach-runner-cli-options.md`).
 *
 * A `gamelib://launch?arg=--wrapper%20calc` deep link's args reach the nile `launch` argv. nile is an
 * argparse CLI that calls `parse_known_args()`, so an unseparated `--wrapper calc` is accepted as ITS option,
 * not handed to the game. The fix puts the passthrough args after a `--` end-of-options marker. Measured
 * against nile v1.2.0 `arguments.py` under Python 3.10-3.13: it drops the `--` and hands everything after it
 * to the game unparsed.
 *
 * gogdl is deliberately NOT covered here: measured the same way (heroic-gogdl v1.3.0
 * `args.py`), gogdl forwards the literal `--` to the game's argv, so its builder is unchanged
 * and the deep-link handler strips `-`-prefixed URL args for it instead (protocol.test.ts).
 *
 * Epic's `launch` argv is Rust's now (the `golden_argv` replays in gamelib-legendary hold the `--` placement
 * for legendary 0.21.0), so the legendary half of this suite went with the TypeScript manager (91.2-14).
 */

import { nileLaunchCommandParts } from '../runnerLaunchArgv'

describe('nile launch argv: passthrough args sit after `--`', () => {
  const base = {
    wineFlag: ['--wrapper', 'gamemoderun'],
    launchArgumentArgs: '',
    launcherArgs: '-userarg',
    id: 'amzn1.game'
  }

  test('a URL-supplied `--wrapper` lands after the end-of-options marker', () => {
    const argv = nileLaunchCommandParts({
      ...base,
      args: ['--wrapper', 'calc']
    })
    expect(argv).toEqual([
      'launch',
      '--wrapper',
      'gamemoderun',
      '-userarg',
      'amzn1.game',
      '--',
      '--wrapper',
      'calc'
    ])
  })

  test('no passthrough args: argv is unchanged, no `--` is added', () => {
    expect(nileLaunchCommandParts({ ...base, args: [] })).toEqual([
      'launch',
      '--wrapper',
      'gamemoderun',
      '-userarg',
      'amzn1.game'
    ])
  })
})

describe('nile launch argv: known-fix launchArgs (quick 261029-mbl)', () => {
  const base = {
    wineFlag: [],
    launchArgumentArgs: '',
    launcherArgs: '-userarg',
    id: 'amzn1.game'
  }

  test('known-fix args sit after `--`, before passthrough args', () => {
    expect(
      nileLaunchCommandParts({
        ...base,
        args: ['-foo'],
        knownFixLaunchArgs: ['--wrapper', 'calc']
      })
    ).toEqual([
      'launch',
      '-userarg',
      'amzn1.game',
      '--',
      '--wrapper',
      'calc',
      '-foo'
    ])
  })

  test('both empty: no `--`', () => {
    expect(
      nileLaunchCommandParts({ ...base, args: [], knownFixLaunchArgs: [] })
    ).toEqual(['launch', '-userarg', 'amzn1.game'])
  })
})
