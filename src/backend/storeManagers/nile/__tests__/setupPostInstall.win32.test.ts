/**
 * Quick 261203-a4o: nile's post-install programs through the real `setup()` and the real
 * powershell.exe on Windows.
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

const winDescribe = process.platform === 'win32' ? describe : describe.skip

/** Writes argv (after the output path) and the cwd to argv[2] as JSON. */
const PROBE = `
const fs = require('fs')
fs.writeFileSync(process.argv[2], JSON.stringify({ args: process.argv.slice(3), cwd: process.cwd() }))
`

interface Recorded {
  args: string[]
  cwd: string
}

interface Action {
  Command: string
  Args?: string[]
}

winDescribe(
  '261203-a4o nile post-install programs start with their arguments verbatim (not elevated)',
  () => {
    jest.setTimeout(60_000)
    const harness = createRealRunner()
    const runnerSpawn = createRunnerSpawnAsync(harness.runner)
    const cleanup: string[] = []
    let summaries: string[] = []

    // A spawn that keeps every result, so a test can assert the exit codes before it reads anything.
    const spawnAsync: SpawnAsync = async (command, args, options, onOutput) => {
      const result = await runnerSpawn(command, args, options, onOutput)
      const stderr = result.stderr.trim()
      summaries.push(`code ${result.code}${stderr ? `: ${stderr}` : ''}`)
      return result
    }

    beforeAll(() => initHeadless())

    afterAll(() => {
      harness.dispose()
      for (const folder of cleanup) {
        rmSync(folder, {
          recursive: true,
          force: true,
          maxRetries: 20,
          retryDelay: 100
        })
      }
    })

    function makeFolder(prefix: string): string {
      const folder = mkdtempSync(join(tmpdir(), prefix))
      cleanup.push(folder)
      return folder
    }

    /** A copy of node at `relative` under the folder, plus the probe script at the folder's root. */
    function installProgram(folder: string, relative: string): void {
      mkdirSync(dirname(join(folder, relative)), { recursive: true })
      copyFileSync(process.execPath, join(folder, relative))
      writeFileSync(join(folder, 'probe.js'), PROBE)
    }

    /** Runs the real setup() on the actions and returns what each powershell spawn reported. */
    async function runSetup(
      folder: string,
      actions: Action[]
    ): Promise<string[]> {
      summaries = []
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
        spawnAsync
      } as unknown as Parameters<typeof setup>[0]
      await setup(deps, 'amzn-test', folder)
      return summaries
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
  }
)
