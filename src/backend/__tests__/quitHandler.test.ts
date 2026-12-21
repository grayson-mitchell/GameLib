import { createQuitHandler, type QuitHandlerDeps } from '../quitHandler'

/** The default `t`: the fallback with each `{{name}}` that has a value put in, through a replacer function. */
function interpolatingT(
  _key: string,
  fallback: string,
  values?: Readonly<Record<string, string>>
): string {
  if (values === undefined) return fallback
  return fallback.replace(/\{\{\s*([^{}\s]+)\s*\}\}/g, (token, name: string) =>
    Object.prototype.hasOwnProperty.call(values, name)
      ? (values[name] ?? token)
      : token
  )
}

function setup(
  over: Partial<QuitHandlerDeps> = {},
  response = 1
): {
  calls: string[]
  dialogs: Record<string, unknown>[]
  logged: unknown[]
  deps: QuitHandlerDeps
} {
  const calls: string[] = []
  const logged: unknown[] = []
  const dialogs: Record<string, unknown>[] = []
  const deps: QuitHandlerDeps = {
    runner: {
      killAllTracked: () => (calls.push('runner.kill'), 0),
      teardownAll: () => void calls.push('runner.teardown')
    },
    isGameRunning: async () => false,
    runningGames: () => Promise.resolve([]),
    gameTitle: () => undefined,
    killTrackedRust: async () => (calls.push('rust.kill'), 0),
    isLocked: () => false,
    isRunning: () => Promise.resolve(false),
    markQuitting: async () => void calls.push('markQuitting'),
    isBridgeHosting: () => Promise.resolve(false),
    showMessageBox: async (opts) => {
      dialogs.push(opts as unknown as Record<string, unknown>)
      calls.push('dialog')
      return { response }
    },
    t: interpolatingT,
    abortAll: () => void calls.push('abort'),
    releaseSteam: async () => void calls.push('releaseSteam'),
    exit: () => void calls.push('exit'),
    logError: (message) => void logged.push(message),
    ...over
  }
  return { calls, dialogs, logged, deps }
}

describe('createQuitHandler', () => {
  test('nothing pending: no dialog, teardown order, no kill', async () => {
    const { calls, deps } = setup()
    await createQuitHandler(deps).handleExit()
    expect(calls).toEqual(['releaseSteam', 'runner.teardown', 'exit'])
  })

  test('pending and the user answers No: returns before any teardown', async () => {
    const { calls, deps } = setup({ isLocked: () => true }, 0)
    await createQuitHandler(deps).handleExit()
    expect(calls).toEqual(['dialog'])
  })

  test('pending and Yes: dialog with cancelId 0, then the full ordered teardown', async () => {
    const { calls, dialogs, deps } = setup(
      { isRunning: () => Promise.resolve(true) },
      1
    )
    await createQuitHandler(deps).handleExit()
    expect(dialogs[0]!.cancelId).toBe(0)
    expect(calls).toEqual([
      'dialog',
      'markQuitting',
      // A-WR-5: long-lived teardowns run BEFORE the raw tracked kill. The registry empties on
      // teardownAll, so the final call is a no-op in the real runner.
      'runner.teardown',
      'runner.kill',
      'rust.kill',
      'abort',
      'releaseSteam',
      'runner.teardown',
      'exit'
    ])
  })

  test('Yes waits for markQuitting to settle before it tears down or kills anything (D-02)', async () => {
    let release: () => void = () => {}
    let reached: () => void = () => {}
    const entered = new Promise<void>((resolve) => (reached = resolve))
    const { calls, deps } = setup(
      {
        isRunning: () => Promise.resolve(true),
        markQuitting: () => {
          calls.push('markQuitting')
          reached()
          return new Promise<void>((resolve) => (release = resolve))
        }
      },
      1
    )
    const quitting = createQuitHandler(deps).handleExit()
    await entered
    await new Promise((resolve) => setImmediate(resolve))
    expect(calls).toEqual(['dialog', 'markQuitting'])

    release()
    await quitting
    expect(calls).toEqual([
      'dialog',
      'markQuitting',
      'runner.teardown',
      'runner.kill',
      'rust.kill',
      'abort',
      'releaseSteam',
      'runner.teardown',
      'exit'
    ])
  })

  test.each<[string, (failure: Error) => Promise<void>]>([
    ['rejects', (failure) => Promise.reject(failure)],
    [
      'throws before it returns a promise',
      (failure) => {
        throw failure
      }
    ]
  ])(
    'a markQuitting that %s is logged and the teardown still runs in the same order',
    async (_name, fail) => {
      const failure = new Error('queue gone')
      const { calls, logged, deps } = setup(
        {
          isRunning: () => Promise.resolve(true),
          markQuitting: () => {
            calls.push('markQuitting')
            return fail(failure)
          }
        },
        1
      )
      await createQuitHandler(deps).handleExit()
      expect(calls).toEqual([
        'dialog',
        'markQuitting',
        'runner.teardown',
        'runner.kill',
        'rust.kill',
        'abort',
        'releaseSteam',
        'runner.teardown',
        'exit'
      ])
      expect(logged).toEqual([
        [
          'Marking the download queue as quitting failed; quitting anyway:',
          failure
        ]
      ])
    }
  )

  test('a queue read that rejects asks, with the download message', async () => {
    const { calls, dialogs, deps } = setup(
      { isRunning: () => Promise.reject(new Error('transport')) },
      0
    )
    await createQuitHandler(deps).handleExit()
    expect(dialogs[0]!.message).toBe(
      'A download is in progress. It will pick up where it left off next time. Quit anyway?'
    )
    expect(calls).toEqual(['dialog'])
  })

  test('bridge hosting only: bridge-hosting message', async () => {
    const { dialogs, deps } = setup(
      { isBridgeHosting: () => Promise.resolve(true) },
      0
    )
    await createQuitHandler(deps).handleExit()
    expect(String(dialogs[0]!.message)).toMatch(/Steam bridge/)
  })

  test('a rejected hosting read asks, with the bridge text (fail closed, T-96-41)', async () => {
    const { dialogs, deps } = setup(
      {
        isBridgeHosting: () =>
          Promise.reject(new Error('steambridge:not-ready'))
      },
      0
    )
    await createQuitHandler(deps).handleExit()
    expect(dialogs).toHaveLength(1)
    expect(String(dialogs[0]!.message)).toMatch(/Steam bridge/)
  })

  test('a hosting read that throws before it returns a promise asks too', async () => {
    const { dialogs, deps } = setup(
      {
        isBridgeHosting: () => {
          throw new Error('host not ready')
        }
      },
      0
    )
    await createQuitHandler(deps).handleExit()
    expect(dialogs).toHaveLength(1)
  })

  test('a hosting read that answers false with nothing else running quits without asking', async () => {
    const { dialogs, deps } = setup(
      { isBridgeHosting: () => Promise.resolve(false) },
      0
    )
    await createQuitHandler(deps).handleExit()
    expect(dialogs).toHaveLength(0)
  })

  const GAME = 'A game is running. Quitting GameLib closes it.'
  const DOWNLOAD =
    'A download is in progress. It will pick up where it left off next time.'
  const BRIDGE =
    'A game is running through the Steam bridge. Quitting GameLib ends any multiplayer session it is hosting. Quit anyway?'

  test('bridge hosting only: the bridge text, byte for byte', async () => {
    const { dialogs, deps } = setup(
      { isBridgeHosting: () => Promise.resolve(true) },
      0
    )
    await createQuitHandler(deps).handleExit()
    expect(dialogs[0]!.message).toBe(BRIDGE)
  })

  test('lock file only: the download message', async () => {
    const { dialogs, deps } = setup({ isLocked: () => true }, 0)
    await createQuitHandler(deps).handleExit()
    expect(dialogs[0]!.message).toBe(`${DOWNLOAD} Quit anyway?`)
  })

  test('queue running only: the download message', async () => {
    const { dialogs, deps } = setup(
      { isRunning: () => Promise.resolve(true) },
      0
    )
    await createQuitHandler(deps).handleExit()
    expect(dialogs[0]!.message).toBe(`${DOWNLOAD} Quit anyway?`)
  })

  test('bridge hosting with a lock: the download message alone', async () => {
    const { dialogs, deps } = setup(
      { isBridgeHosting: () => Promise.resolve(true), isLocked: () => true },
      0
    )
    await createQuitHandler(deps).handleExit()
    expect(dialogs[0]!.message).toBe(`${DOWNLOAD} Quit anyway?`)
  })

  test('with t echoing the key, every sentence of game plus lock goes through deps.t', async () => {
    const { dialogs, deps } = setup(
      {
        isGameRunning: () => Promise.resolve(true),
        isLocked: () => true,
        t: (key) => `<${key}>`
      },
      0
    )
    await createQuitHandler(deps).handleExit()
    expect(dialogs[0]!.message).toBe(
      '<gamelib:box.quit.gameRunning> <gamelib:box.quit.download> <gamelib:box.quit.confirm>'
    )
  })

  test('a running game alone shows the game message and Yes ends it through the Rust registry', async () => {
    const { calls, dialogs, deps } = setup(
      { isGameRunning: async () => true },
      1
    )
    await createQuitHandler(deps).handleExit()
    expect(dialogs).toHaveLength(1)
    expect(dialogs[0]).toMatchObject({
      buttons: ['No', 'Yes'],
      cancelId: 0,
      title: 'Exit',
      message: `${GAME} Quit anyway?`
    })
    expect(calls.filter((c) => c === 'rust.kill')).toHaveLength(1)
    expect(calls).toEqual([
      'dialog',
      'markQuitting',
      'runner.teardown',
      'runner.kill',
      'rust.kill',
      'abort',
      'releaseSteam',
      'runner.teardown',
      'exit'
    ])
  })

  test('No with a running game kills nothing and does not exit', async () => {
    const { calls, deps } = setup({ isGameRunning: async () => true }, 0)
    await createQuitHandler(deps).handleExit()
    expect(calls).toEqual(['dialog'])
  })

  test('a dismissal (the cancelId answer) with a running game kills nothing', async () => {
    let cancelId: number | undefined
    const { calls, deps } = setup({
      isGameRunning: async () => true,
      showMessageBox: async (opts) => {
        cancelId = opts.cancelId
        calls.push('dialog')
        return { response: opts.cancelId }
      }
    })
    await createQuitHandler(deps).handleExit()
    expect(cancelId).toBe(0)
    expect(calls).toEqual(['dialog'])
  })

  test('a rejected registry read is treated as a running game: the dialog still asks', async () => {
    const { calls, dialogs, deps } = setup(
      { isGameRunning: async () => Promise.reject(new Error('transport')) },
      0
    )
    await createQuitHandler(deps).handleExit()
    expect(dialogs).toHaveLength(1)
    expect(dialogs[0]).toMatchObject({
      buttons: ['No', 'Yes'],
      cancelId: 0,
      message: `${GAME} Quit anyway?`
    })
    expect(calls).toEqual(['dialog'])
  })

  test('a running game together with a lock: the game sentence then the download sentence', async () => {
    const { dialogs, deps } = setup(
      { isGameRunning: () => Promise.resolve(true), isLocked: () => true },
      0
    )
    await createQuitHandler(deps).handleExit()
    expect(dialogs[0]!.message).toBe(`${GAME} ${DOWNLOAD} Quit anyway?`)
  })

  test('a running game together with bridge hosting: the game message alone', async () => {
    const { dialogs, deps } = setup(
      {
        isGameRunning: () => Promise.resolve(true),
        isBridgeHosting: () => Promise.resolve(true)
      },
      0
    )
    await createQuitHandler(deps).handleExit()
    expect(dialogs[0]!.message).toBe(`${GAME} Quit anyway?`)
  })

  test('no game and no other condition: no dialog, no kill, and the quit exits as before', async () => {
    const { calls, dialogs, deps } = setup({ isGameRunning: async () => false })
    await createQuitHandler(deps).handleExit()
    expect(dialogs).toHaveLength(0)
    expect(calls).toEqual(['releaseSteam', 'runner.teardown', 'exit'])
  })

  test('a failed Rust kill on Yes does not strand the quit: abortAll and exit still run, and the failure is logged once', async () => {
    const failure = new Error('shell gone')
    const { calls, logged, deps } = setup(
      {
        isGameRunning: async () => true,
        killTrackedRust: async () => Promise.reject(failure)
      },
      1
    )
    await createQuitHandler(deps).handleExit()
    expect(calls).toContain('abort')
    expect(calls[calls.length - 1]).toBe('exit')
    expect(logged).toHaveLength(1)
    expect((logged[0] as unknown[])[0]).toBe(
      'Ending the running games failed; quitting anyway:'
    )
    expect((logged[0] as unknown[])[1]).toBe(failure)
  })

  test('a Yes whose Rust kill succeeds logs nothing', async () => {
    const { logged, deps } = setup({ isGameRunning: async () => true }, 1)
    await createQuitHandler(deps).handleExit()
    expect(logged).toEqual([])
  })

  // Quick 261204-l6w: the dialog names the one running game, or says several games run, and falls back to the
  // unnamed sentence on any failed or malformed read.
  describe('naming the running game (quick 261204-l6w)', () => {
    const NAMED = 'SOMA is running. Quitting GameLib closes it.'
    const SEVERAL = 'Several games are running. Quitting GameLib closes them.'
    const UNNAMED = `${GAME} Quit anyway?`

    function gameRun(
      reply: unknown,
      title: QuitHandlerDeps['gameTitle'] = () => 'SOMA',
      over: Partial<QuitHandlerDeps> = {},
      response = 0
    ): ReturnType<typeof setup> & {
      titleCalls: [string, string][]
      listCalls: () => number
    } {
      const titleCalls: [string, string][] = []
      let listed = 0
      const result = setup(
        {
          isGameRunning: () => Promise.resolve(true),
          runningGames: () => {
            listed += 1
            return reply instanceof Error
              ? Promise.reject(reply)
              : Promise.resolve(reply)
          },
          gameTitle: (runner, key) => {
            titleCalls.push([runner, key])
            return title(runner, key)
          },
          ...over
        },
        response
      )
      return { ...result, titleCalls, listCalls: () => listed }
    }

    function expectSafeButtons(dialog: Record<string, unknown> | undefined) {
      expect(dialog).toMatchObject({ buttons: ['No', 'Yes'], cancelId: 0 })
    }

    test('one game with a title: the named sentence, and Yes keeps the teardown order', async () => {
      const { calls, dialogs, deps, titleCalls } = gameRun(
        [{ runner: 'gog', key: 'g1' }],
        () => 'SOMA',
        {},
        1
      )
      await createQuitHandler(deps).handleExit()
      expect(dialogs).toHaveLength(1)
      expectSafeButtons(dialogs[0])
      expect(dialogs[0]!.message).toBe(
        'SOMA is running. Quitting GameLib closes it. Quit anyway?'
      )
      expect(titleCalls).toEqual([['gog', 'g1']])
      expect(calls).toEqual([
        'dialog',
        'markQuitting',
        'runner.teardown',
        'runner.kill',
        'rust.kill',
        'abort',
        'releaseSteam',
        'runner.teardown',
        'exit'
      ])
    })

    test('one named game and No: nothing is killed', async () => {
      const { calls, dialogs, deps } = gameRun([{ runner: 'gog', key: 'g1' }])
      await createQuitHandler(deps).handleExit()
      expectSafeButtons(dialogs[0])
      expect(dialogs[0]!.message).toBe(`${NAMED} Quit anyway?`)
      expect(calls).toEqual(['dialog'])
    })

    test('the runner wine is looked up as sideload', async () => {
      const { dialogs, deps, titleCalls } = gameRun([
        { runner: 'wine', key: 's1' }
      ])
      await createQuitHandler(deps).handleExit()
      expect(titleCalls).toEqual([['sideload', 's1']])
      expect(dialogs[0]!.message).toBe(`${NAMED} Quit anyway?`)
    })

    test('two distinct games: the several sentence, and no title lookup', async () => {
      const { dialogs, deps, titleCalls } = gameRun([
        { runner: 'gog', key: 'a' },
        { runner: 'legendary', key: 'b' }
      ])
      await createQuitHandler(deps).handleExit()
      expectSafeButtons(dialogs[0])
      expect(dialogs[0]!.message).toBe(
        'Several games are running. Quitting GameLib closes them. Quit anyway?'
      )
      expect(titleCalls).toEqual([])
    })

    test.each([
      [
        'wine and sideload of one key',
        [
          { runner: 'wine', key: 's' },
          { runner: 'sideload', key: 's' }
        ],
        ['sideload', 's']
      ],
      [
        'the same pair twice',
        [
          { runner: 'gog', key: 'a' },
          { runner: 'gog', key: 'a' }
        ],
        ['gog', 'a']
      ]
    ])(
      'two runs of one game (%s) are one game and named (Q-04)',
      async (_name, reply, lookup) => {
        const { dialogs, deps, titleCalls } = gameRun(reply)
        await createQuitHandler(deps).handleExit()
        expect(titleCalls).toEqual([lookup])
        expect(dialogs[0]!.message).toBe(`${NAMED} Quit anyway?`)
      }
    )

    test('a named game with a lock: the named sentence, then the download sentence', async () => {
      const { dialogs, deps } = gameRun(
        [{ runner: 'gog', key: 'g1' }],
        () => 'SOMA',
        { isLocked: () => true }
      )
      await createQuitHandler(deps).handleExit()
      expectSafeButtons(dialogs[0])
      expect(dialogs[0]!.message).toBe(
        'SOMA is running. Quitting GameLib closes it. A download is in progress. It will pick up where it left off next time. Quit anyway?'
      )
    })

    test('a named game with bridge hosting: the named sentence alone (Q-08)', async () => {
      const { dialogs, deps } = gameRun(
        [{ runner: 'gog', key: 'g1' }],
        () => 'SOMA',
        { isBridgeHosting: () => Promise.resolve(true) }
      )
      await createQuitHandler(deps).handleExit()
      expectSafeButtons(dialogs[0])
      expect(dialogs[0]!.message).toBe(`${NAMED} Quit anyway?`)
    })

    test('several games with a running queue: the several sentence, then the download sentence', async () => {
      const { dialogs, deps } = gameRun(
        [
          { runner: 'gog', key: 'a' },
          { runner: 'steam', key: 'b' }
        ],
        () => 'SOMA',
        { isRunning: () => Promise.resolve(true) }
      )
      await createQuitHandler(deps).handleExit()
      expectSafeButtons(dialogs[0])
      expect(dialogs[0]!.message).toBe(`${SEVERAL} ${DOWNLOAD} Quit anyway?`)
    })

    test.each<[string, unknown]>([
      ['a rejected list read', new Error('transport')],
      ['undefined', undefined],
      ['null', null],
      ['an object', {}],
      ['a string', 'x'],
      ['an empty list', []],
      ['an element with no key', [{ runner: 'gog' }]],
      ['a number runner', [{ runner: 1, key: 'a' }]],
      ['a null element', [null]],
      ['an array element', [[]]],
      [
        'a valid element beside a malformed one',
        [{ runner: 'gog', key: 'a' }, { runner: 'gog' }]
      ],
      [
        'a runner that is not a library runner',
        [{ runner: 'humble', key: 'a' }]
      ]
    ])(
      '%s: the dialog opens with the unnamed sentence (Q-03, Q-05)',
      async (_name, reply) => {
        const { calls, dialogs, deps } = gameRun(reply)
        await createQuitHandler(deps).handleExit()
        expect(dialogs).toHaveLength(1)
        expectSafeButtons(dialogs[0])
        expect(dialogs[0]!.message).toBe(UNNAMED)
        expect(calls).toEqual(['dialog'])
      }
    )

    test.each<[string, QuitHandlerDeps['gameTitle']]>([
      [
        'a throwing title lookup',
        () => {
          throw new Error('no such game')
        }
      ],
      ['an undefined title', () => undefined],
      ['an empty title', () => ''],
      ['a blank title', () => '   ']
    ])(
      '%s: the dialog opens with the unnamed sentence (Q-05)',
      async (_name, title) => {
        const { dialogs, deps } = gameRun([{ runner: 'gog', key: 'g1' }], title)
        await createQuitHandler(deps).handleExit()
        expect(dialogs).toHaveLength(1)
        expectSafeButtons(dialogs[0])
        expect(dialogs[0]!.message).toBe(UNNAMED)
      }
    )

    test('a rejected running-game read: the unnamed sentence and no list read (Q-02)', async () => {
      const { dialogs, deps, listCalls } = gameRun(
        [{ runner: 'gog', key: 'g1' }],
        () => 'SOMA',
        { isGameRunning: () => Promise.reject(new Error('transport')) }
      )
      await createQuitHandler(deps).handleExit()
      expect(dialogs).toHaveLength(1)
      expectSafeButtons(dialogs[0])
      expect(dialogs[0]!.message).toBe(UNNAMED)
      expect(listCalls()).toBe(0)
    })

    test('a lock with no game: the download sentence and no list read (Q-02)', async () => {
      const { dialogs, deps, listCalls } = gameRun(
        [{ runner: 'gog', key: 'g1' }],
        () => 'SOMA',
        { isGameRunning: () => Promise.resolve(false), isLocked: () => true }
      )
      await createQuitHandler(deps).handleExit()
      expect(dialogs[0]!.message).toBe(`${DOWNLOAD} Quit anyway?`)
      expect(listCalls()).toBe(0)
    })

    test('nothing running: no dialog and no list read (Q-02)', async () => {
      const { calls, dialogs, deps, listCalls } = gameRun(
        [{ runner: 'gog', key: 'g1' }],
        () => 'SOMA',
        { isGameRunning: () => Promise.resolve(false) },
        1
      )
      await createQuitHandler(deps).handleExit()
      expect(dialogs).toHaveLength(0)
      expect(listCalls()).toBe(0)
      expect(calls).toEqual(['releaseSteam', 'runner.teardown', 'exit'])
    })

    test('a title reaches deps.t and the message as typed: no percent-escape, no &amp;, $& literal', async () => {
      const title = 'Command & Conquer <$&> 100% %s'
      const seen: (Readonly<Record<string, string>> | undefined)[] = []
      const { dialogs, deps } = gameRun(
        [{ runner: 'gog', key: 'g1' }],
        () => title,
        {
          t: (key, fallback, values) => {
            if (key === 'gamelib:box.quit.gameRunningNamed') seen.push(values)
            return interpolatingT(key, fallback, values)
          }
        }
      )
      await createQuitHandler(deps).handleExit()
      expect(seen).toEqual([{ title }])
      const message = String(dialogs[0]!.message)
      expect(message.startsWith(`${title} is running.`)).toBe(true)
      expect(message).not.toContain('%%')
      expect(message).not.toContain('&amp;')
      expect(message).toContain('<$&>')
    })

    test('with t echoing the key, a named game plus lock goes through deps.t with exactly the title', async () => {
      const seen: (Readonly<Record<string, string>> | undefined)[] = []
      const { dialogs, deps } = gameRun(
        [{ runner: 'gog', key: 'g1' }],
        () => '  SOMA  ',
        {
          isLocked: () => true,
          t: (key, _fallback, values) => {
            if (key === 'gamelib:box.quit.gameRunningNamed') seen.push(values)
            return `<${key}>`
          }
        }
      )
      await createQuitHandler(deps).handleExit()
      expect(dialogs[0]!.message).toBe(
        '<gamelib:box.quit.gameRunningNamed> <gamelib:box.quit.download> <gamelib:box.quit.confirm>'
      )
      expect(seen).toEqual([{ title: 'SOMA' }])
    })
  })
})
