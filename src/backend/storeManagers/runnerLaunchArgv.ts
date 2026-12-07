import shlex from 'shlex'

/**
 * Pure argv composition for the legendary and nile `launch` subcommands, split out of
 * `legendary/games.ts` and `nile/games.ts` so it can be tested without either module's
 * import graph.
 *
 * Passthrough game args (`args`) go after a `--` end-of-options marker. Both runners parse
 * `launch` with argparse `parse_known_args()`, so without it a passthrough `--wrapper ...`
 * or `--override-exe ...` is accepted as the RUNNER's option (`--wrapper` exists for both
 * runners, `--override-exe` only for legendary) -- a `gamelib://launch?arg=` deep link could
 * pick the command the runner executes. Measured against legendary 0.21.0
 * (`cli.py`) and nile v1.2.0 (`arguments.py`) under Python 3.10-3.13: both drop the `--`
 * and hand everything after it to the game unparsed. The marker is added only when there
 * are passthrough args, so a launch without any keeps its exact argv.
 *
 * gogdl is NOT handled here: heroic-gogdl v1.3.0 keeps the literal `--` and forwards it to
 * the game's argv, so its builder is unchanged and `protocol.ts` strips `-`-prefixed
 * URL-supplied args for it instead.
 *
 * Known-fix `launchArgs` (remote-reachable data) take the same channel, before the
 * passthrough args, and the marker is emitted when either is non-empty.
 *
 * The user's game-settings launcher args and a launch option's parameters stay where they
 * were (before the runner options / app id), so nothing a user configured changes meaning.
 *
 * nile 1.2.0's `launch` takes only `-h/--help`, `--bottle/-b`, `--wine-prefix`, `--wine`,
 * `--json/-j`, `--no-wine` and `--wrapper` plus the positional id, so the nile builder emits
 * nothing else; in particular no executable override (quick 261128-r52).
 */

interface LaunchArgvInputs {
  /** Passthrough game args (renderer launch, or a `gamelib://launch?arg=` deep link). */
  args: string[]
  /** The selected launch option's own parameters (`type: 'basic'`). */
  launchArgumentArgs?: string
  /** The user's game-settings launcher args. */
  launcherArgs?: string
  /**
   * Tier-1 known-fix `launchArgs` (quick 261029-mbl). Remote-reachable data, so
   * they go behind the `--` marker too, ahead of the passthrough `args`; the
   * runner can never parse one as its own option.
   */
  knownFixLaunchArgs?: string[]
}

export function legendaryLaunchArgumentFields({
  args,
  launchArgumentArgs,
  launcherArgs,
  knownFixLaunchArgs
}: LaunchArgvInputs): { extraArguments: string; gameArguments?: string[] } {
  return {
    extraArguments: [launchArgumentArgs, launcherArgs]
      .filter(Boolean)
      .join(' '),
    // `commandToArgsArray` emits this after every option, behind a `--`, one entry per
    // argument exactly as nile does -- never joined and re-split.
    ...(args.length || knownFixLaunchArgs?.length
      ? { gameArguments: [...(knownFixLaunchArgs ?? []), ...args] }
      : {})
  }
}

export function nileLaunchCommandParts({
  wineFlag,
  launchArgumentArgs,
  launcherArgs,
  knownFixLaunchArgs,
  id,
  args
}: LaunchArgvInputs & {
  wineFlag: string[]
  id: string
}): string[] {
  const tail = [...(knownFixLaunchArgs ?? []), ...args]
  return [
    'launch',
    ...wineFlag,
    ...shlex.split(launchArgumentArgs ?? ''),
    ...shlex.split(launcherArgs ?? ''),
    id,
    ...(tail.length ? ['--', ...tail] : [])
  ]
}
