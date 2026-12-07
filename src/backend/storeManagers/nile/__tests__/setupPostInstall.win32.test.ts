/**
 * Quick 261203-a4o: nile's post-install programs through the real `setup()` and the real
 * powershell.exe on Windows. Quick 261203-nwx: setup() waits for each program in turn, judges its
 * exit code, does not wait for what a program leaves behind, and a failure fails install().
 *
 * Windows only: every describe is skipped elsewhere, so the ubuntu CI never runs this file.
 * Nothing is elevated and no UAC prompt can appear: the program is a copy of node (or a .cmd
 * file), run with the plain statement. Every child goes through createRealRunner(), which gives it
 * a fresh fake-HOME profile. No module is mocked.
 *
 * The values in a fuel.json come from the publisher, so the cases treat them as hostile.
 */
import {
  copyFileSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  readdirSync,
  rmSync,
  writeFileSync
} from 'fs'
import { tmpdir } from 'os'
import { dirname, join } from 'path'

import { initHeadless } from 'backend/logger'
import type { SpawnAsync } from 'backend/spawnAsync'
import { createRunnerSpawnAsync } from 'backend/testUtils/runnerSpawnAsync'
import { createRealRunner } from 'backend/testUtils/realRunner'
import setup from '../setup'
import NileGameManager from '../games'

const winDescribe = process.platform === 'win32' ? describe : describe.skip

/** Writes argv (after the output path) and the cwd to argv[2] as JSON. */
const PROBE = `
const fs = require('fs')
fs.writeFileSync(process.argv[2], JSON.stringify({ args: process.argv.slice(3), cwd: process.cwd() }))
`

/**
 * argv: output file, delay in ms, exit code, and an optional file to look for at start. Records
 * whether that file existed when the program started, writes the output after the delay, then
 * exits with the code.
 */
const SLOW_PROBE = `
const fs = require('fs')
const [out, delay, code, check] = process.argv.slice(2)
const existed = check ? fs.existsSync(check) : null
setTimeout(() => {
  fs.writeFileSync(out, JSON.stringify({ existed }))
  process.exit(Number(code))
}, Number(delay))
`

/**
 * argv: a PID file and a late file. Leaves a detached child behind that writes the late file after
 * 20 s, records the child's PID and exits 0 at once. No env of its own: the child inherits the
 * harness's fake-HOME profile through powershell and the program.
 */
const LEAVE_PROBE = `
const { spawn } = require('child_process')
const fs = require('fs')
const path = require('path')
const [pidFile, lateFile] = process.argv.slice(2)
const child = spawn(
  process.execPath,
  ['-e', "setTimeout(() => require('fs').writeFileSync(process.argv[1], 'late'), 20000)", path.resolve(lateFile)],
  { detached: true, stdio: 'ignore' }
)
fs.writeFileSync(pidFile, String(child.pid))
child.unref()
process.exit(0)
`

interface Recorded {
  args: string[]
  cwd: string
}

interface Action {
  Command: string
  Args?: string[]
  ValidReturns?: unknown
  HideWindow?: unknown
}

winDescribe(
  '261203-a4o nile post-install programs start with their arguments verbatim (not elevated)',
  () => {
    jest.setTimeout(60_000)
    const harness = createRealRunner()
    const runnerSpawn = createRunnerSpawnAsync(harness.runner)
    const cleanup: string[] = []
    const leftBehind: number[] = []
    let summaries: string[] = []
    let lastResult: unknown
    let dialogCalls = 0

    // Answers the setup question (quick 261203-nwx Task 2) with Cancel, so a failure stays one.
    const dialogs = {
      showMessageBox: () => {
        dialogCalls++
        return Promise.resolve({ response: 2 })
      }
    }

    // A spawn that keeps every result, so a test can assert the exit codes before it reads anything.
    const spawnAsync: SpawnAsync = async (command, args, options, onOutput) => {
      const result = await runnerSpawn(command, args, options, onOutput)
      const stderr = result.stderr.trim()
      summaries.push(`code ${result.code}${stderr ? `: ${stderr}` : ''}`)
      return result
    }

    beforeAll(() => initHeadless())

    function isRunning(pid: number): boolean {
      try {
        process.kill(pid, 0)
        return true
      } catch {
        return false
      }
    }

    afterAll(() => {
      for (const pid of leftBehind) {
        if (isRunning(pid)) process.kill(pid)
      }
      harness.dispose()
      for (const folder of cleanup) {
        rmSync(folder, {
          recursive: true,
          force: true,
          maxRetries: 20,
          retryDelay: 100
        })
      }
      expect(leftBehind.filter(isRunning)).toEqual([])
      expect(
        readdirSync(tmpdir()).filter((name) => name.startsWith('gl-nwx-'))
      ).toEqual([])
    })

    function makeFolder(prefix: string): string {
      const folder = mkdtempSync(join(tmpdir(), prefix))
      cleanup.push(folder)
      return folder
    }

    /** A copy of node at `relative` under the folder, plus the probe scripts at the folder's root. */
    function installProgram(folder: string, relative: string): void {
      mkdirSync(dirname(join(folder, relative)), { recursive: true })
      copyFileSync(process.execPath, join(folder, relative))
      writeFileSync(join(folder, 'probe.js'), PROBE)
      writeFileSync(join(folder, 'slow.js'), SLOW_PROBE)
      writeFileSync(join(folder, 'leave.js'), LEAVE_PROBE)
    }

    /** Runs the real setup() on the actions and returns what each powershell spawn reported. */
    async function runSetup(
      folder: string,
      actions: Action[]
    ): Promise<string[]> {
      summaries = []
      dialogCalls = 0
      const deps = {
        libraryManagers: {
          nile: {
            getGameInfo: () => ({
              title: 'Test Game',
              install: { install_path: folder }
            }),
            fetchFuelJSON: () => ({ PostInstall: actions })
          }
        },
        gameConfigs: { get: () => ({ config: {} }) },
        sendFrontendMessage: () => undefined,
        appRuntime: { events: { emit: () => undefined } },
        dialogs,
        spawnAsync
      } as unknown as Parameters<typeof setup>[0]
      lastResult = await setup(deps, 'amzn-test', folder)
      return summaries
    }

    /** Runs the real setup() and returns what it resolved. */
    async function setupResult(
      folder: string,
      actions: Action[]
    ): Promise<unknown> {
      await runSetup(folder, actions)
      return lastResult
    }

    /** nile does not wait for the program, so poll for its output file. */
    async function waitForRecorded(file: string): Promise<Recorded> {
      const deadline = Date.now() + 15_000
      for (;;) {
        try {
          return JSON.parse(readFileSync(file, 'utf8')) as Recorded
        } catch {
          if (Date.now() > deadline) {
            throw new Error(`the program never wrote ${file}`)
          }
          await new Promise((resolve) => setTimeout(resolve, 100))
        }
      }
    }

    async function waitForText(file: string): Promise<string> {
      const deadline = Date.now() + 15_000
      while (!existsSync(file)) {
        if (Date.now() > deadline) {
          throw new Error(`the program never wrote ${file}`)
        }
        await new Promise((resolve) => setTimeout(resolve, 100))
      }
      // The file exists when the shell opens it; give the write a moment to land.
      for (let i = 0; i < 50; i++) {
        const text = readFileSync(file, 'utf8')
        if (text.trim().length > 0) return text.trim()
        await new Promise((resolve) => setTimeout(resolve, 100))
      }
      throw new Error(`the program left ${file} empty`)
    }

    it('starts a program given two or more arguments, which never started before', async () => {
      const folder = makeFolder('gl-a4o-plain-')
      installProgram(folder, 'tool.exe')
      const out = join(folder, 'out.json')

      const codes = await runSetup(folder, [
        {
          Command: 'tool.exe',
          Args: ['probe.js', 'out.json', '/q', '/norestart']
        }
      ])

      expect(codes).toEqual(['code 0'])
      const recorded = await waitForRecorded(out)
      expect(recorded.args).toEqual(['/q', '/norestart'])
      expect(recorded.cwd).toBe(folder)
    })

    it('delivers hostile arguments verbatim from a hostile game folder, for a relative command with hostile names', async () => {
      const folder = makeFolder("gl-a4o-o'brien [x] \u2019Gate\u2019 $HOME ")
      const relative = join('re d', 'to;(o) l $x \u2019.exe')
      installProgram(folder, relative)
      const out = join(folder, 'out.json')
      const hostile = [
        '$env:USERNAME',
        'a;b',
        '(calc)',
        'back`tick `n $(calc)',
        'say "hi"',
        'C:\\t d\\',
        '',
        '\u2019',
        "it's",
        'a,b',
        '@(1)',
        '-Verb',
        '/v"/qn"',
        'line1\nline2 $x',
        'C:\\two\\\\',
        'a\\"b'
      ]

      const codes = await runSetup(folder, [
        {
          Command: relative,
          Args: ['probe.js', 'out.json', ...hostile]
        }
      ])

      expect(codes).toEqual(['code 0'])
      const recorded = await waitForRecorded(out)
      expect(recorded.args).toEqual(hostile)
      expect(recorded.cwd).toBe(folder)
    })

    it('starts the program in the game folder when the folder name holds every typographic quote and a bracket', async () => {
      const folder = makeFolder(
        'gl-a4o-q\u2018a\u2019 \u201Ab\u201B [y] \u201Cc\u201D '
      )
      installProgram(folder, 'tool.exe')
      const out = join(folder, 'out.json')
      const hostile = [
        'a\u2018b',
        'a\u2019b',
        'a\u201Ab',
        'a\u201Bb',
        'say \u201Chi\u201D',
        'it\u2019s \u2018all\u2019 \u201Aof\u201B them',
        "'; Write-Host x; '",
        '\u2019; Write-Host x; \u2019'
      ]

      const codes = await runSetup(folder, [
        { Command: 'tool.exe', Args: ['probe.js', 'out.json', ...hostile] }
      ])

      expect(codes).toEqual(['code 0'])
      const recorded = await waitForRecorded(out)
      expect(recorded.args).toEqual(hostile)
      expect(recorded.cwd).toBe(folder)
    })

    it.each([
      [
        'an ASCII-quote',
        (marker: string) => `; New-Item -ItemType File -Path ${marker}; #`
      ],
      [
        'a U+2019',
        (marker: string) =>
          `\u2019; New-Item -ItemType File -Path \u2019${marker}\u2019; #`
      ],
      [
        'a backtick and $()',
        (marker: string) => `$(New-Item -ItemType File -Path ${marker}) \`; #`
      ]
    ])(
      'runs nothing from %s injection payload in an argument',
      async (_name, payloadFor) => {
        const folder = makeFolder('gl-a4o-inj-')
        installProgram(folder, 'tool.exe')
        const markerFolder = makeFolder('gl-a4o-m-')
        const marker = join(markerFolder, 'marker.txt')
        const payload = payloadFor(marker)
        const out = join(folder, 'out.json')

        const codes = await runSetup(folder, [
          { Command: 'tool.exe', Args: ['probe.js', 'out.json', payload] }
        ])

        // Asserted first: powershell has exited, so anything it would have run has run.
        expect(existsSync(marker)).toBe(false)
        expect(codes).toEqual(['code 0'])
        const recorded = await waitForRecorded(out)
        expect(recorded.args).toEqual([payload])
      }
    )

    it('runs nothing from an injection payload in the command', async () => {
      const folder = makeFolder('gl-a4o-injc-')
      const markerFolder = makeFolder('gl-a4o-m-')
      const marker = join(markerFolder, 'marker.txt')

      // A Command is a file name, so this is no file: Start-Process refuses it, as it must.
      await runSetup(folder, [
        { Command: `x'; New-Item -ItemType File -Path ${marker}; #`, Args: [] }
      ])

      expect(existsSync(marker)).toBe(false)
    })

    it('starts an action with Args: [] and an action with no Args, each receiving nothing', async () => {
      const folder = makeFolder('gl-a4o-noargs-')
      writeFileSync(
        join(folder, 'a.cmd'),
        '@echo ran [%*]> "%~dp0%~n0.txt"\r\n'
      )
      writeFileSync(
        join(folder, 'b.cmd'),
        '@echo ran [%*]> "%~dp0%~n0.txt"\r\n'
      )

      const codes = await runSetup(folder, [
        { Command: 'a.cmd', Args: [] },
        { Command: 'b.cmd' }
      ])

      expect(codes).toEqual(['code 0', 'code 0'])
      expect(await waitForText(join(folder, 'a.txt'))).toBe('ran []')
      expect(await waitForText(join(folder, 'b.txt'))).toBe('ran []')
    })

    it('runs the game folder own where.exe, not the System32 one of the same name on PATH', async () => {
      const folder = makeFolder('gl-a4o-path-')
      installProgram(folder, 'where.exe')
      const out = join(folder, 'out.json')

      const codes = await runSetup(folder, [
        { Command: 'where.exe', Args: ['probe.js', 'out.json', '/q'] }
      ])

      expect(codes).toEqual(['code 0'])
      const recorded = await waitForRecorded(out)
      expect(recorded.args).toEqual(['/q'])
      expect(recorded.cwd).toBe(folder)
    })

    it('starts a command whose folder and file names hold brackets and a backtick', async () => {
      const folder = makeFolder('gl-a4o-brk [x] ')
      const relative = join('re[y] d`1', 'to[z]`o l.exe')
      installProgram(folder, relative)
      const out = join(folder, 'out.json')

      const codes = await runSetup(folder, [
        { Command: relative, Args: ['probe.js', 'out.json', '[z]'] }
      ])

      expect(codes).toEqual(['code 0'])
      const recorded = await waitForRecorded(out)
      expect(recorded.args).toEqual(['[z]'])
      expect(recorded.cwd).toBe(folder)
    })

    it('starts a command that names no file in the game folder and has no extension', async () => {
      const folder = makeFolder('gl-a4o-noext-')
      installProgram(folder, join('redist', 'tool.exe'))
      const out = join(folder, 'out.json')

      const codes = await runSetup(folder, [
        { Command: join('redist', 'tool'), Args: ['probe.js', 'out.json', 'x'] }
      ])

      expect(codes).toEqual(['code 0'])
      const recorded = await waitForRecorded(out)
      expect(recorded.args).toEqual(['x'])
    })
    it('waits for the program: its file is written the moment setup() resolves', async () => {
      const folder = makeFolder('gl-nwx-wait-')
      installProgram(folder, 'tool.exe')

      const result = await setupResult(folder, [
        { Command: 'tool.exe', Args: ['slow.js', 'out.json', '1500', '0'] }
      ])

      // Read once, no polling: setup() has waited for the program.
      expect(existsSync(join(folder, 'out.json'))).toBe(true)
      expect(result).toEqual({ blockingFailures: 0 })
    })

    it('runs the actions one after another', async () => {
      const folder = makeFolder('gl-nwx-order-')
      installProgram(folder, 'tool.exe')

      await setupResult(folder, [
        { Command: 'tool.exe', Args: ['slow.js', 'first.json', '1500', '0'] },
        {
          Command: 'tool.exe',
          Args: ['slow.js', 'second.json', '0', '0', 'first.json']
        }
      ])

      const second = JSON.parse(
        readFileSync(join(folder, 'second.json'), 'utf8')
      ) as { existed: boolean }
      expect(second.existed).toBe(true)
    })

    it.each([
      ['exit 7 against ValidReturns [0]', 7, [0], 1],
      ['exit 7 against ValidReturns [0, 7]', 7, [0, 7], 0],
      ['exit 3010 with no ValidReturns', 3010, undefined, 0],
      ['exit 5 with no ValidReturns', 5, undefined, 1]
    ])(
      'judges %s by its exit code',
      async (_name, code, validReturns, blockingFailures) => {
        const folder = makeFolder('gl-nwx-code-')
        installProgram(folder, 'tool.exe')

        const result = await setupResult(folder, [
          {
            Command: 'tool.exe',
            Args: ['slow.js', 'out.json', '0', String(code)],
            ...(validReturns ? { ValidReturns: validReturns } : {})
          }
        ])

        expect(result).toEqual({ blockingFailures })
      }
    )

    it('counts a program that does not exist as a failure, and does not throw', async () => {
      const folder = makeFolder('gl-nwx-missing-')

      const result = await setupResult(folder, [
        { Command: 'gl-nwx-no-such-program.exe', Args: ['/q'] }
      ])

      expect(result).toEqual({ blockingFailures: 1 })
      // One question, answered Cancel: the program is tried once.
      expect(summaries).toHaveLength(1)
      expect(summaries[0]).toMatch(/^code 1: /)
      expect(dialogCalls).toBe(1)
    })

    it('does not wait for a background process the program leaves behind', async () => {
      const folder = makeFolder('gl-nwx-leave-')
      installProgram(folder, 'tool.exe')
      const late = join(folder, 'late.txt')

      const started = Date.now()
      const result = await setupResult(folder, [
        { Command: 'tool.exe', Args: ['leave.js', 'pid.txt', 'late.txt'] }
      ])
      const elapsed = Date.now() - started

      // Recorded before any assertion so the child is killed even when one fails. Once setup()
      // waits, the file is already there; the poll only matters for a setup() that does not wait.
      const pid = Number(await waitForText(join(folder, 'pid.txt')))
      leftBehind.push(pid)
      expect(result).toEqual({ blockingFailures: 0 })
      expect(elapsed).toBeLessThan(10_000)
      expect(existsSync(late)).toBe(false)
      expect(isRunning(pid)).toBe(true)
      process.kill(pid)
    })

    describe('NileGameManager.install()', () => {
      const ID = 'amzn-nwx-install'

      function buildManager(
        folder: string,
        actions: Action[]
      ): {
        manager: NileGameManager
        removed: string[]
        refreshed: { count: number }
        states: [string, boolean][]
        sent: [string, unknown][]
        invoked: string[]
      } {
        const removed: string[] = []
        const refreshed = { count: 0 }
        const states: [string, boolean][] = []
        const sent: [string, unknown][] = []
        const invoked: string[] = []
        const deps = {
          config: {
            getSettings: () => ({
              disableLogs: true,
              addDesktopShortcuts: false,
              addStartMenuShortcuts: false,
              addSteamShortcuts: false
            })
          },
          libraryManagers: {
            nile: {
              runRunnerCommand: () =>
                Promise.resolve({ stdout: '', stderr: '' }),
              installState: (appName: string, state: boolean) => {
                states.push([appName, state])
              },
              getInstallMetadata: () => ({ path: folder }),
              getGameInfo: () => ({
                app_name: ID,
                runner: 'nile',
                title: 'Test Game',
                install: { install_path: folder }
              }),
              fetchFuelJSON: () => ({ PostInstall: actions }),
              removeFromInstalledConfig: (appName: string) => {
                removed.push(appName)
              },
              refreshInstalled: () => {
                refreshed.count++
              }
            }
          },
          gameConfigs: { get: () => ({ config: {} }) },
          sendFrontendMessage: (channel: string, payload: unknown) => {
            sent.push([channel, payload])
          },
          appRuntime: { events: { emit: () => undefined } },
          requestRustInvoke: (channel: string) => {
            invoked.push(channel)
            return Promise.resolve(true)
          },
          dialogs,
          spawnAsync
        } as unknown as ConstructorParameters<typeof NileGameManager>[1]
        return {
          manager: new NileGameManager(ID, deps),
          removed,
          refreshed,
          states,
          sent,
          invoked
        }
      }

      /** Lets a fire-and-forget shortcut request land before it is asserted absent or present. */
      const settle = () => new Promise((resolve) => setTimeout(resolve, 300))

      it('resolves error, withdraws the game and keeps its files when a setup program fails', async () => {
        const folder = makeFolder('gl-nwx-inst-')
        installProgram(folder, 'tool.exe')
        const built = buildManager(folder, [
          {
            Command: 'tool.exe',
            Args: ['slow.js', 'out.json', '0', '7'],
            ValidReturns: [0]
          }
        ])

        const result = await built.manager.install({
          path: folder
        } as Parameters<NileGameManager['install']>[0])
        await settle()

        expect(result.status).toBe('error')
        expect((result as { error?: string }).error).toContain('setup')
        expect(built.removed).toEqual([ID])
        expect(built.refreshed.count).toBeGreaterThan(0)
        expect(built.states.at(-1)).toEqual([ID, false])
        // 90.3-11: install() records the game installed only after the setup check passes.
        expect(built.states).not.toContainEqual([ID, true])
        expect(built.sent).toContainEqual(['refreshLibrary', 'nile'])
        expect(built.invoked).toEqual([])
        expect(existsSync(join(folder, 'tool.exe'))).toBe(true)
        expect(existsSync(join(folder, 'out.json'))).toBe(true)
      })

      it('resolves done and withdraws nothing when every setup program succeeds', async () => {
        const folder = makeFolder('gl-nwx-inst-ok-')
        installProgram(folder, 'tool.exe')
        const built = buildManager(folder, [
          { Command: 'tool.exe', Args: ['slow.js', 'out.json', '0', '0'] }
        ])

        const result = await built.manager.install({
          path: folder
        } as Parameters<NileGameManager['install']>[0])
        await settle()

        expect(result).toEqual({ status: 'done' })
        expect(built.removed).toEqual([])
        expect(built.states).toEqual([[ID, true]])
        expect(built.invoked).toHaveLength(1)
      })
    })
  }
)
