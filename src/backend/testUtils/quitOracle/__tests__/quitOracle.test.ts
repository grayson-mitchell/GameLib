/**
 * The recorder of the Phase 98.4 `quit` goldens (98.4-01): see `../harness.ts`. No `jest.mock`; every collaborator is
 * injected. `GAMELIB_WRITE_QUIT_GOLDEN=1` writes the goldens, a plain run compares.
 */
import { createQuitHandler, type QuitHandlerDeps } from 'backend/quitHandler'
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  writeOrCompareGolden
} from 'backend/testUtils/goldenIo'
import {
  answerCall,
  FAMILY,
  goldenOptions,
  messageOf,
  plain,
  recordedDefault,
  renderLog,
  textToken,
  type Answer,
  type CaseSpec,
  type Golden
} from '../harness'

/** The fewest cases the family may hold (the crate test carries the same number: `QUIT_CASE_FLOOR`). */
const FLOOR = 62

const reply = (value: unknown): Answer => ({ reply: value })
const reject = (message: string): Answer => ({ reject: message })

const DOWNLOAD: Partial<CaseSpec> = { queue: reply(true) }
const GAME: Partial<CaseSpec> = { game: reply(true) }
const BRIDGE: Partial<CaseSpec> = { hosting: reply(true) }
const LOCKED: Partial<CaseSpec> = { locked: true }

/** A running game list of one pair. */
const one = (runner: string, key: string): Answer => reply([{ runner, key }])

const NAMED = (title: Answer, runner = 'legendary', key = 'Quail') => ({
  ...GAME,
  games: one(runner, key),
  titles: { [`${runner}:${key}`]: title }
})

const answers = ['no', 'yes', 'dismiss'] as const

/** One case per answer of the dialog. */
const perAnswer = (name: string, spec: Partial<CaseSpec>): CaseSpec[] =>
  answers.map((answer) => ({ ...spec, name: `${name}-${answer}`, answer }))

const CASES: CaseSpec[] = [
  // ----- nothing running: no dialog, the quit goes on -----
  { name: 'nothing-running' },
  {
    name: 'nothing-running-release-steam-fails',
    releaseSteam: reject('release failed')
  },

  // ----- each reason alone -----
  ...perAnswer('download-only', DOWNLOAD),
  ...perAnswer('game-only', GAME),
  ...perAnswer('bridge-hosting-only', BRIDGE),
  ...perAnswer('lock-file-only', LOCKED),

  // ----- the combinations -----
  { name: 'download-and-game-yes', ...DOWNLOAD, ...GAME, answer: 'yes' },
  { name: 'download-and-bridge-yes', ...DOWNLOAD, ...BRIDGE, answer: 'yes' },
  { name: 'game-and-bridge-yes', ...GAME, ...BRIDGE, answer: 'yes' },
  { name: 'lock-file-and-game-no', ...LOCKED, ...GAME, answer: 'no' },
  { name: 'lock-file-and-download-yes', ...LOCKED, ...DOWNLOAD, answer: 'yes' },
  ...perAnswer('everything-running', {
    ...LOCKED,
    ...DOWNLOAD,
    ...GAME,
    ...BRIDGE
  }),

  // ----- each failed or non-boolean read asks -----
  { name: 'hosting-read-rejects-asks', hosting: reject('hosting:down') },
  {
    name: 'hosting-read-throws-before-a-promise-asks',
    hosting: { throws: 'hosting:sync' }
  },
  { name: 'hosting-read-null-is-hosting', hosting: reply(null) },
  { name: 'hosting-read-string-false-is-hosting', hosting: reply('false') },
  { name: 'queue-read-rejects-asks', queue: reject('queue:down') },
  { name: 'queue-read-non-boolean-reply-asks', queue: reply('running') },
  {
    name: 'game-read-rejects-asks-unnamed-and-never-reads-the-list',
    game: reject('registry:down'),
    games: one('legendary', 'Quail'),
    titles: { 'legendary:Quail': reply('Quail') }
  },
  {
    name: 'game-read-rejects-then-yes',
    game: reject('registry:down'),
    answer: 'yes'
  },
  { name: 'game-read-non-boolean-reply-counts-as-running', game: reply(1) },

  // ----- the game list forms (read only after the registry answered true) -----
  { name: 'games-none', ...GAME, games: reply([]) },
  { name: 'games-one-titled', ...NAMED(reply('Quail')) },
  {
    name: 'games-one-titled-then-yes',
    ...NAMED(reply('Quail')),
    answer: 'yes'
  },
  {
    name: 'games-title-trimmed-with-amp-and-lt-raw',
    ...NAMED(reply('  Q & A <b>"x"</b>  '))
  },
  { name: 'games-title-blank', ...NAMED(reply('')) },
  { name: 'games-title-whitespace', ...NAMED(reply('   ')) },
  { name: 'games-title-missing', ...NAMED(reply(undefined)) },
  { name: 'games-title-not-a-string', ...NAMED(reply(7)) },
  { name: 'games-title-lookup-throws', ...NAMED({ throws: 'no such game' }) },
  { name: 'games-unknown-runner', ...NAMED(reply('Quail'), 'epic', 'Quail') },
  {
    name: 'games-wine-is-read-as-sideload',
    ...NAMED(reply('Sideloaded'), 'wine', 'sideload-app'),
    titles: { 'sideload:sideload-app': reply('Sideloaded') }
  },
  { name: 'games-steam', ...NAMED(reply('Oracle Steam'), 'steam', '730') },
  {
    name: 'games-several',
    ...GAME,
    games: reply([
      { runner: 'legendary', key: 'Quail' },
      { runner: 'gog', key: '1207658924' }
    ])
  },
  {
    name: 'games-the-same-pair-twice-is-one',
    ...GAME,
    games: reply([
      { runner: 'legendary', key: 'Quail' },
      { runner: 'legendary', key: 'Quail' }
    ]),
    titles: { 'legendary:Quail': reply('Quail') }
  },
  {
    name: 'games-wine-and-sideload-with-one-key-is-one',
    ...GAME,
    games: reply([
      { runner: 'wine', key: 'sideload-app' },
      { runner: 'sideload', key: 'sideload-app' }
    ]),
    titles: { 'sideload:sideload-app': reply('Sideloaded') }
  },
  {
    name: 'games-same-key-on-two-runners-is-several',
    ...GAME,
    games: reply([
      { runner: 'legendary', key: 'Quail' },
      { runner: 'gog', key: 'Quail' }
    ])
  },
  {
    name: 'games-reply-not-an-array',
    ...GAME,
    games: reply({ runner: 'gog' })
  },
  { name: 'games-reply-null', ...GAME, games: reply(null) },
  { name: 'games-element-null', ...GAME, games: reply([null]) },
  { name: 'games-element-an-array', ...GAME, games: reply([['gog', 'x']]) },
  {
    name: 'games-element-key-missing',
    ...GAME,
    games: reply([{ runner: 'gog' }])
  },
  {
    name: 'games-element-key-not-a-string',
    ...GAME,
    games: reply([{ runner: 'gog', key: 12 }])
  },
  {
    name: 'games-one-bad-element-spoils-the-list',
    ...GAME,
    games: reply([{ runner: 'gog', key: 'a' }, { runner: 'gog' }])
  },
  { name: 'games-read-rejects', ...GAME, games: reject('games:down') },
  { name: 'games-read-throws', ...GAME, games: { throws: 'games:sync' } },

  // ----- the answers, with the failures a Yes goes past -----
  {
    name: 'yes-mark-quitting-rejects-quits-anyway',
    ...DOWNLOAD,
    answer: 'yes',
    markQuitting: reject('queue:cannot-mark')
  },
  {
    name: 'yes-mark-quitting-throws-quits-anyway',
    ...DOWNLOAD,
    answer: 'yes',
    markQuitting: { throws: 'queue:sync' }
  },
  {
    name: 'yes-kill-tracked-rust-fails-quits-anyway',
    ...GAME,
    answer: 'yes',
    killTrackedRust: reject('kill:failed')
  },
  {
    name: 'yes-mark-quitting-and-kill-tracked-both-fail',
    ...DOWNLOAD,
    ...GAME,
    answer: 'yes',
    markQuitting: reject('queue:cannot-mark'),
    killTrackedRust: reject('kill:failed')
  },
  {
    name: 'yes-release-steam-fails-never-exits',
    ...DOWNLOAD,
    answer: 'yes',
    releaseSteam: reject('release failed')
  },
  { name: 'dialog-rejects', ...DOWNLOAD, answer: 'rejects' }
] as CaseSpec[]

/** Records the quit handler's every call over the case's scripted dependencies. */
async function record(spec: CaseSpec): Promise<Golden> {
  const effects: Record<string, unknown>[] = []
  const call = (
    name: string,
    extra: Record<string, unknown> = {}
  ): Record<string, unknown> => ({ call: name, ...extra })

  const deps: QuitHandlerDeps = {
    runner: {
      killAllTracked: () => {
        effects.push(call('killAllTracked'))
        return 0
      },
      teardownAll: () => void effects.push(call('teardownAll'))
    },
    isLocked: () => {
      effects.push(call('isLocked', { reply: spec.locked === true }))
      return spec.locked === true
    },
    isRunning: () =>
      answerCall(
        effects,
        call('isRunning'),
        spec.queue,
        false
      ) as Promise<boolean>,
    markQuitting: () =>
      answerCall(
        effects,
        call('markQuitting'),
        spec.markQuitting,
        undefined
      ) as Promise<void>,
    isBridgeHosting: () =>
      answerCall(
        effects,
        call('isBridgeHosting'),
        spec.hosting,
        false
      ) as Promise<boolean>,
    isGameRunning: () =>
      answerCall(
        effects,
        call('isGameRunning'),
        spec.game,
        false
      ) as Promise<boolean>,
    runningGames: () =>
      answerCall(effects, call('runningGames'), spec.games, []),
    gameTitle: (runner, key) => {
      const effect = call('gameTitle', { runner, key })
      effects.push(effect)
      const answer = spec.titles?.[`${runner}:${key}`]
      if (answer === undefined) {
        effect.reply = null
        return undefined
      }
      if ('throws' in answer) {
        effect.throws = answer.throws
        throw new Error(answer.throws)
      }
      if ('reject' in answer) {
        effect.throws = answer.reject
        throw new Error(answer.reject)
      }
      effect.reply = plain(answer.reply)
      return answer.reply as string | undefined
    },
    killTrackedRust: () =>
      answerCall(
        effects,
        call('killTrackedRust'),
        spec.killTrackedRust,
        1
      ) as Promise<number>,
    logError: (message) =>
      void effects.push(call('logError', { message: renderLog(message) })),
    showMessageBox: (options) => {
      const effect = call('showMessageBox', { options: plain(options) })
      effects.push(effect)
      const answer = spec.answer ?? 'no'
      if (answer === 'rejects') {
        effect.reject = 'dialog:down'
        return Promise.reject(new Error('dialog:down'))
      }
      const response =
        answer === 'yes' ? 1 : answer === 'no' ? 0 : options.cancelId
      if (answer === 'dismiss') effect.dismissed = true
      effect.response = response
      return Promise.resolve({ response })
    },
    t: (key, fallback, values) => {
      const recorded = recordedDefault(key, fallback)
      effects.push(
        call('t', { key, default: recorded, params: plain(values ?? null) })
      )
      return textToken(key, recorded, values)
    },
    abortAll: () => void effects.push(call('abortAll')),
    releaseSteam: () =>
      answerCall(
        effects,
        call('releaseSteam'),
        spec.releaseSteam,
        undefined
      ) as Promise<void>,
    exit: () => void effects.push(call('exit'))
  }

  let settle: Golden['settle'] = 'resolved'
  try {
    await createQuitHandler(deps).handleExit()
  } catch (error) {
    settle = { rejected: messageOf(error) }
  }
  const { name, ...rest } = spec
  return {
    case: name,
    input: plain({ locked: false, answer: 'no', ...rest }),
    effects,
    settle
  }
}

describe('the quit goldens', () => {
  const ids = CASES.map((spec) => spec.name)

  it('holds every case the recorder has', () => {
    syncManifest(FAMILY, ids, FLOOR, goldenOptions())
    assertManifest(FAMILY, ids, FLOOR, goldenOptions())
    expectEmptyCasesToFail(FAMILY, FLOOR, goldenOptions())
  })

  it.each(CASES)('$name', async (spec) => {
    writeOrCompareGolden(FAMILY, spec.name, await record(spec), goldenOptions())
  })
})
