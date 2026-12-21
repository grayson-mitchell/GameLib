/**
 * Quit handler (Phase 66.1, MH-5): the body of the legacy `utils.handleExit`, with every
 * collaborator passed in. Tracked and long-lived children are torn down through the process
 * runner's tracked and long-lived registries.
 *
 * Games launched by Rust are Game-class: they outlive a sidecar that merely exits, so a graceful quit ends them
 * explicitly on Yes through the Rust registry (`killTrackedRust`), and the dialog also opens while the registry
 * reports a running game (`isGameRunning`). Both are D-27, a recorded behaviour change that amends D-06 and is not
 * parity (88-VALIDATION.md, `Behaviour changes (88.2)`).
 *
 * Quick 261204-l6w: once the registry answered that a game runs, the handler reads the running-game list
 * (`runningGames`) and names the one game, or says several games run; any failed or malformed read keeps the unnamed
 * sentence and never hides the dialog.
 *
 * Value imports: none; every collaborator arrives as a dep.
 */
import type { Runner } from 'common/types'
import type { ProcessRunner } from './process/types'

export interface QuitHandler {
  handleExit(): Promise<void>
}

interface QuitMessageBoxOptions {
  buttons: string[]
  cancelId: number
  message: string
  title: string
}

export interface QuitHandlerDeps {
  runner: Pick<ProcessRunner, 'killAllTracked' | 'teardownAll'>
  isLocked(): boolean
  /** Whether the download queue is running a download. A rejection is read as running. */
  isRunning(): Promise<boolean>
  /**
   * Tells the download queue the app is quitting. Awaited before anything is killed, so a run the quit ends is
   * recorded as an interruption and not as a finished download (93-05, D-02).
   */
  markQuitting(): Promise<void>
  /**
   * Whether Rust's native helper registry holds a hosted bridged game (96-17, SC3, D-07). Fail closed: a rejection, and any
   * answer but `false`, is read as hosting, so the dialog asks (88.2 prohibition 4).
   */
  isBridgeHosting(): Promise<boolean>
  /** Whether the Rust running-game registry holds a game (D-07). A rejection is read as a running game. */
  isGameRunning(): Promise<boolean>
  /**
   * The raw `launch_games_list` reply (quick 261204-l6w): read only after the registry answered that a game runs, and
   * validated here.
   */
  runningGames(): Promise<unknown>
  /** The library manager's title for one game, with no app-name fallback (quick 261204-l6w). */
  gameTitle(runner: Runner, key: string): string | undefined
  /** Ends every game tree and Rust-tracked helper through gamelib-proc; answers how many were ended. */
  killTrackedRust(): Promise<number>
  /** The log for a failure the quit goes on past (the logger arrives as a dep: this module has no value imports). */
  logError(message: unknown): void
  showMessageBox(opts: QuitMessageBoxOptions): Promise<{ response: number }>
  t(
    key: string,
    fallback: string,
    values?: Readonly<Record<string, string>>
  ): string
  abortAll(): void
  releaseSteam(): Promise<void>
  exit(): void
}

/** The five library runners: the only runners a title is looked up for (quick 261204-l6w, Q-05). */
const LIBRARY_RUNNERS: readonly Runner[] = [
  'gog',
  'legendary',
  'nile',
  'sideload',
  'steam'
]

/**
 * A game-class wine command, the sideload launch, registers as `{ runner: 'wine', key }`; `gamelib-launch`
 * `funnel/session.rs` `matches_run` makes the same mapping, so the list reads `wine` as `sideload` (Q-04).
 */
function libraryRunnerName(runner: string): string {
  return runner === 'wine' ? 'sideload' : runner
}

/**
 * The distinct `{ runner, key }` pairs of a `launch_games_list` reply, after the `wine` mapping, or `null` for a
 * malformed reply (Q-03): anything but an array of non-null, non-array objects each with a string `runner` and `key`.
 */
function distinctGames(
  reply: unknown
): { runner: string; key: string }[] | null {
  if (!Array.isArray(reply)) return null
  const seen = new Set<string>()
  const games: { runner: string; key: string }[] = []
  for (const element of reply as unknown[]) {
    if (
      typeof element !== 'object' ||
      element === null ||
      Array.isArray(element)
    ) {
      return null
    }
    const { runner, key } = element as { runner?: unknown; key?: unknown }
    if (typeof runner !== 'string' || typeof key !== 'string') return null
    const mapped = libraryRunnerName(runner)
    const identity = JSON.stringify([mapped, key])
    if (seen.has(identity)) continue
    seen.add(identity)
    games.push({ runner: mapped, key })
  }
  return games
}

/** How the dialog speaks of the running game: by its title, as several games, or unnamed. */
type GameForm =
  | { kind: 'named'; title: string }
  | { kind: 'several' }
  | { kind: 'unnamed' }

export function createQuitHandler(deps: QuitHandlerDeps): QuitHandler {
  /**
   * Which game sentence the dialog shows, from the running-game list (Q-02 to Q-05). Called only after the registry
   * answered `true`. Any rejection, malformed reply, unknown runner, throwing lookup or blank title is unnamed.
   */
  async function resolveGameForm(): Promise<GameForm> {
    try {
      const reply = await deps.runningGames().catch(() => undefined)
      const games = distinctGames(reply)
      if (games === null) return { kind: 'unnamed' }
      if (games.length >= 2) return { kind: 'several' }
      const game = games[0]
      if (game === undefined) return { kind: 'unnamed' }
      const runner = LIBRARY_RUNNERS.find((r) => r === game.runner)
      if (runner === undefined) return { kind: 'unnamed' }
      const title: unknown = deps.gameTitle(runner, game.key)
      if (typeof title !== 'string' || title.trim().length === 0) {
        return { kind: 'unnamed' }
      }
      // Trimmed and otherwise as typed: never percent-escaped (`rpc_dialog_message`'s header in `dialogs.rs`).
      return { kind: 'named', title: title.trim() }
    } catch {
      return { kind: 'unnamed' }
    }
  }

  /**
   * What the dialog says: the sentence for each thing quitting would end, then the question. Bridge hosting keeps its
   * own text only when nothing else is running; beside a game or a download it adds no sentence of its own.
   */
  function quitMessage(state: {
    gameRunning: boolean
    gameForm: GameForm
    downloading: boolean
    bridgeHosting: boolean
  }): string {
    if (state.bridgeHosting && !state.gameRunning && !state.downloading) {
      return deps.t(
        'box.quit.bridgeHosting',
        'A game is running through the Steam bridge. Quitting GameLib ends any multiplayer session it is hosting. Quit anyway?'
      )
    }
    const sentences: string[] = []
    if (state.gameRunning) {
      if (state.gameForm.kind === 'several') {
        sentences.push(
          deps.t(
            'gamelib:box.quit.gamesRunning',
            'Several games are running. Quitting GameLib closes them.'
          )
        )
      } else if (state.gameForm.kind === 'named') {
        sentences.push(
          deps.t(
            'gamelib:box.quit.gameRunningNamed',
            '{{title}} is running. Quitting GameLib closes it.',
            { title: state.gameForm.title }
          )
        )
      } else {
        sentences.push(
          deps.t(
            'gamelib:box.quit.gameRunning',
            'A game is running. Quitting GameLib closes it.'
          )
        )
      }
    }
    if (state.downloading) {
      sentences.push(
        deps.t(
          'gamelib:box.quit.download',
          'A download is in progress. It will pick up where it left off next time.'
        )
      )
    }
    sentences.push(deps.t('gamelib:box.quit.confirm', 'Quit anyway?'))
    return sentences.join(' ')
  }

  async function handleExit(): Promise<void> {
    const isLocked = deps.isLocked()
    // A failed or unreadable hosting read asks, as a failed game-running read does: only a `false` answer is "no".
    // The read runs inside the chain, so a dep that throws before it returns a promise asks too.
    const isBridgeHosting = await Promise.resolve()
      .then(() => deps.isBridgeHosting())
      .then(
        (value) => value !== false,
        () => true
      )
    const isRunning = await Promise.resolve()
      .then(() => deps.isRunning())
      .then(
        (value) => value,
        () => true
      )
    // A failed registry read asks: never end or orphan a game without the prompt (88.2 prohibition 4). Whether the
    // read answered is kept too: the list is read only after an answered `true` (quick 261204-l6w, Q-02).
    const gameRead = await deps.isGameRunning().then(
      (value) => ({ value, answered: true }),
      () => ({ value: true, answered: false })
    )
    const isGameRunning = gameRead.value

    if (isLocked || isRunning || isBridgeHosting || isGameRunning) {
      const gameForm: GameForm =
        gameRead.answered && isGameRunning
          ? await resolveGameForm()
          : { kind: 'unnamed' }
      const { response } = await deps.showMessageBox({
        buttons: [deps.t('box.no', 'No'), deps.t('box.yes', 'Yes')],
        // CR-04: `cancelId` is LOAD-BEARING, not cosmetic. This dialog's sense is
        // INVERTED relative to every other `showMessageBox` caller in the codebase:
        // index 0 is the SAFE "No" and index 1 is the DESTRUCTIVE "Yes"
        // (killAllTracked() + abortAll() +
        // app.exit(), i.e. killing an in-flight install/download). The sidecar's
        // `platformApi.showMessageBox` fail-safe default is
        // `options?.cancelId ?? (buttons.length ?? 1) - 1`, which without an explicit
        // cancelId evaluates to 1 here -- so ANY transport error or timeout on the
        // newly-sidecar-reachable `quit` path returned the DESTRUCTIVE answer. Declaring
        // cancelId: 0 restores the stub's documented fail-safe-to-decline property for
        // this caller. cancelId is ALSO the response for a dismissal (Esc / window close,
        // no button pressed) -- Electron's semantics, which the Tauri path only matches
        // since `dialog_message` began returning null for a dismissal (todo 2026-10-05
        // dialog-dismiss). Before that, a dismissal on Windows/Linux came back as
        // buttons[1], so Esc here meant "Yes, kill everything and quit".
        cancelId: 0,
        message: quitMessage({
          gameRunning: isGameRunning,
          gameForm,
          // The legacy lock file and the download queue both mean a download (the lock file is the legacy marker).
          downloading: isLocked || isRunning,
          bridgeHosting: isBridgeHosting
        }),
        title: deps.t('box.quit.title', 'Exit')
      })

      if (response === 0) {
        return
      }

      // First, before any teardown or kill: a runner that dies under the queue before it knows of the quit would be
      // recorded as finished and dropped (93-05, D-02). A queue that cannot be told must not strand the quit.
      await Promise.resolve()
        .then(() => deps.markQuitting())
        .catch((error: unknown) => {
          deps.logError([
            'Marking the download queue as quitting failed; quitting anyway:',
            error
          ])
        })

      // Long-lived children (comet, the Steam bridge helper) go first, through their own
      // teardowns (stopBridgeHelper etc.): a raw SIGTERM from killAllTracked would bypass
      // them (A-WR-5, 66.1 review). Both quit paths now run the teardowns.
      deps.runner.teardownAll()

      // Phase 72 D-13: kill only the children this sidecar spawned (tracked PIDs),
      // never by name pattern. Includes tracked Wine children (games).
      deps.runner.killAllTracked()

      // D-27: games and helpers Rust spawned end through gamelib-proc after its pid-and-stamp proof, bounded by the
      // child grace (inside the one 5 s exit budget). A kill that fails must not strand the quit: abortAll still runs.
      // Nor may it be silent (88.2-30, WR-08): the user chose Yes and the games may be left running.
      await deps.killTrackedRust().catch((error: unknown) => {
        deps.logError([
          'Ending the running games failed; quitting anyway:',
          error
        ])
        return 0
      })

      // Kill all child processes
      deps.abortAll()
    }

    // Routed-quit layer: log the CM client off and pay any owed Mac Steam goonline. It must finish
    // before app.exit(), which leads to shutdown_child()'s group SIGTERM within milliseconds.
    await deps.releaseSteam()
    // The GOG presence delete is Rust's: the shell's `gog-presence` exit drain runs it inside the one exit budget (92.1-11, D-17).

    // Quick task 260907-juv, Layer A: tear down every runner-registered long-lived child
    // (comet, the Steam bridge helper) gracefully before exiting. This is the ONLY quit
    // path this call can reach -- see the runner's long-lived registry docblock for why a
    // second, unconditional layer in the Rust shell is also required.
    deps.runner.teardownAll()

    deps.exit()
  }

  return { handleExit }
}
