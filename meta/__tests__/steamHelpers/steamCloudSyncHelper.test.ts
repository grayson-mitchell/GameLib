/**
 * quick 261230-vn4: the REAL compiled `steam-bridge-helper --steam-cloud-sync` subcommand, which
 * downloads an app's Steam Cloud files before a bridged launch and says whether the game may use
 * Steam Cloud this session. `ready:1` lets a game write cloud saves, so this pins when it is 1.
 *
 * Every run is under a fake HOME. The helper dlopens `steamclient.dylib` from a fixed path under
 * HOME, so the isolated arm either has none (`steamclient-missing`) or has the in-repo mock
 * (`fixtures/mock_steamclient_cloud.c`). No run here can reach the real Steam client, and none
 * calls a real SynchronizeApp. The real-profile arm is the live `--dry-run`, run by hand: the
 * function-ID resolution and argument widths only arm against a real, signed-in client.
 */
import { execFileSync, spawnSync } from 'node:child_process'
import {
  chmodSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync
} from 'node:fs'
import { dirname, join, resolve } from 'node:path'

import {
  createFakeHomeProfile,
  type FakeHomeProfile
} from '../../testUtils/fakeHomeProfile'

import { buildHelperCompileArgv } from '../../buildSteamBridgeShims'
import { at } from '../fixtures/indexed'

const REPO_ROOT = resolve(__dirname, '..', '..', '..')
const MOCK_SOURCE = join(
  __dirname,
  '..',
  'fixtures',
  'mock_steamclient_cloud.c'
)
const describeDarwinOnly =
  process.platform === 'darwin' ? describe : describe.skip
const itArm64Only = process.arch === 'arm64' ? it : it.skip

function compileHelper(
  profile: FakeHomeProfile,
  arch?: 'arm64' | 'x64'
): string {
  const buildDir = mkdtempSync(join(profile.root, 'helper-build-'))
  const helper = join(buildDir, 'steam-bridge-helper')
  const { command, args } = buildHelperCompileArgv(arch)
  const customArgs = [...args]
  customArgs[customArgs.indexOf('-o') + 1] = helper
  execFileSync(command, customArgs, {
    cwd: REPO_ROOT,
    env: profile.childEnv(),
    stdio: 'pipe'
  })
  chmodSync(helper, 0o755)
  return helper
}

function oneLine(stdout: string): Record<string, unknown> {
  const lines = stdout.split('\n').filter(Boolean)
  expect(lines).toHaveLength(1)
  return JSON.parse(at(lines, 0)) as Record<string, unknown>
}

describeDarwinOnly(
  'steam-bridge-helper --steam-cloud-sync (real compiled helper -- darwin only, skipped elsewhere: Mach-O clang compile)',
  () => {
    let profile: FakeHomeProfile
    let helper: string

    beforeAll(() => {
      profile = createFakeHomeProfile({ prefix: 'gamelib-cloudsync-home-' })
      helper = compileHelper(profile)
    }, 60000)

    afterAll(() => {
      profile.dispose()
    })

    const run = (...args: string[]) => {
      const res = spawnSync(helper, args, {
        env: profile.childEnv(),
        encoding: 'utf8',
        timeout: 30000
      })
      return { status: res.status, stdout: res.stdout, stderr: res.stderr }
    }

    const noClient =
      process.arch === 'arm64' ? 'steamclient-missing' : 'unsupported-arch'

    it.each([
      ['a sync', ['--steam-cloud-sync', '400', '--wait', '5']],
      ['the longest wait', ['--steam-cloud-sync', '400', '--wait', '60']],
      ['--dry-run', ['--steam-cloud-sync', '400', '--dry-run']]
    ])(
      `reports unavailable under a fresh HOME for %s, one line, exit 2, never the bridge server`,
      (_name, args) => {
        const res = run(...args)
        expect(res.status).toBe(2)
        expect(oneLine(res.stdout)).toEqual({
          result: 'unavailable',
          reason: noClient
        })
        expect(res.stderr).not.toMatch(/^(AUTH|LISTEN|INIT|READY)/m)
      }
    )

    it.each([
      ['no appid', [], 'bad-appid'],
      ['appid 0', ['0', '--wait', '5'], 'bad-appid'],
      ['a non-numeric appid', ['40a', '--wait', '5'], 'bad-appid'],
      ['a negative appid', ['-1', '--wait', '5'], 'bad-appid'],
      ['an appid above uint32', ['4294967296', '--wait', '5'], 'bad-appid'],
      ['a flag as the appid', ['--dry-run', '400'], 'bad-appid'],
      ['no --wait', ['400'], 'missing-wait'],
      ['--wait 0', ['400', '--wait', '0'], 'bad-wait'],
      ['--wait 61', ['400', '--wait', '61'], 'bad-wait'],
      ['--wait three digits', ['400', '--wait', '100'], 'bad-wait'],
      ['--wait negative', ['400', '--wait', '-1'], 'bad-wait'],
      ['--wait non-numeric', ['400', '--wait', 'abc'], 'bad-wait'],
      ['--wait empty', ['400', '--wait', ''], 'bad-wait'],
      ['--wait with no value', ['400', '--wait'], 'unknown-argument'],
      ['a flags argument', ['400', '--flags', '2'], 'unknown-argument'],
      ['an upload argument', ['400', '--up'], 'unknown-argument']
    ])('rejects %s, exit 64', (_name, args, error) => {
      const res = run('--steam-cloud-sync', ...args)
      expect(res.status).toBe(64)
      expect(oneLine(res.stdout)).toEqual({ result: 'usage', error })
    })

    it('has one SynchronizeApp call site, with the literal Down type and flags 0', () => {
      const source = readFileSync(
        join(
          REPO_ROOT,
          'native',
          'steam-bridge',
          'helper',
          'gamelib_cloudsync.h'
        ),
        'utf8'
      )
      expect(source).toMatch(/^#define GL_CS_SYNC_DOWN 1$/m)
      expect(source.match(/rs\.vt\[rs\.sync\]/g)).toHaveLength(1)
      expect(source).toMatch(
        /rs\.vt\[rs\.sync\]\)\(rs\.obj, app, GL_CS_SYNC_DOWN,\s*\(uint64_t\)0\)/
      )
    })

    it('answers unsupported-arch on the x86_64 slice (needs Rosetta on Apple silicon)', () => {
      const x64 = compileHelper(profile, 'x64')
      const res = spawnSync(x64, ['--steam-cloud-sync', '400', '--wait', '1'], {
        env: profile.childEnv(),
        encoding: 'utf8',
        timeout: 30000
      })
      if (res.error) {
        console.warn(
          `x86_64 slice SKIPPED, cannot run it: ${res.error.message}`
        )
        return
      }
      expect(res.status).toBe(2)
      expect(oneLine(res.stdout)).toEqual({
        result: 'unavailable',
        reason: 'unsupported-arch'
      })
    }, 60000)

    describe('against the mock steamclient.dylib (arm64 only)', () => {
      let mockHome: FakeHomeProfile
      let mockHelper: string
      let calls: string

      beforeAll(() => {
        if (process.arch !== 'arm64') return
        mockHome = createFakeHomeProfile({ prefix: 'gamelib-cloudsync-mock-' })
        mockHelper = compileHelper(mockHome)
        const dylib = join(
          mockHome.root,
          'Library',
          'Application Support',
          'Steam',
          'Steam.AppBundle',
          'Steam',
          'Contents',
          'MacOS',
          'steamclient.dylib'
        )
        mkdirSync(dirname(dylib), { recursive: true })
        execFileSync(
          'clang',
          ['-dynamiclib', '-O1', '-arch', 'arm64', '-o', dylib, MOCK_SOURCE],
          { env: mockHome.childEnv(), stdio: 'pipe' }
        )
        calls = join(mockHome.root, 'cloud-sync-calls.txt')
      }, 60000)

      afterAll(() => {
        mockHome?.dispose()
      })

      const sync = (scenario: string, wait = '10', extra: string[] = []) => {
        rmSync(calls, { force: true })
        const env = { ...mockHome.childEnv(), GL_FAKE_CLOUD: scenario }
        const res = spawnSync(
          mockHelper,
          ['--steam-cloud-sync', '400', '--wait', wait, ...extra],
          { env, encoding: 'utf8', timeout: 45000 }
        )
        return {
          status: res.status,
          line: oneLine(res.stdout),
          calls: existsSync(calls)
            ? readFileSync(calls, 'utf8').split('\n').filter(Boolean)
            : []
        }
      }

      itArm64Only.each([
        ['synchronized', '', 2],
        ['only local changes waiting to upload', 'state=5', 5],
        ['a sync that stays busy for several polls', 'polls=8', 2],
        ['a sync too short to be seen running', 'known=1 polls=0', 2]
      ])(
        'is ready after %s, with one Down sync and flags 0',
        (_name, scenario, state) => {
          const res = sync(scenario)
          expect(res.status).toBe(0)
          expect(res.line).toEqual({
            result: 'ok',
            ready: 1,
            reason: 'synced',
            hasCloud: 1,
            state,
            waitMs: expect.any(Number)
          })
          expect(res.calls).toEqual(['sync 400 1 0'])
        }
      )

      itArm64Only.each([
        ['conflicting timestamps', 'conflict=1', 'conflict'],
        ['the conflict state', 'state=7', 'conflict'],
        ['files not current', 'latest=0', 'not-synced'],
        ['state still pending in cloud', 'state=4', 'not-synced'],
        ['state still in progress', 'state=3', 'not-synced'],
        ['SynchronizeApp returning false', 'accept=0', 'refused'],
        // An app synced earlier keeps reading state 2 / latest 1 (known=1), so
        // only Steam's own result tells a failed download from a good one.
        ['a failed result', 'known=1 polls=0 result=2', 'not-synced'],
        ['no result at all', 'known=1 polls=0 result=0', 'not-synced'],
        ["another app's result", 'known=1 cbapp=401', 'not-synced'],
        ['a result of another size', 'known=1 cblen=8', 'not-synced'],
        [
          'only an OK queued before the sync',
          'known=1 stale=1 result=0',
          'not-synced'
        ],
        ['a logon lost during the sync', 'known=1 logon=2', 'not-synced']
      ])('is not ready on %s', (_name, scenario, reason) => {
        const res = sync(scenario)
        expect(res.status).toBe(0)
        expect(res.line).toMatchObject({ result: 'ok', ready: 0, reason })
        expect(res.calls).toEqual(['sync 400 1 0'])
      })

      itArm64Only(
        'is not ready when the sync outlasts --wait',
        () => {
          const res = sync('polls=100000', '1')
          expect(res.line).toMatchObject({ ready: 0, reason: 'timeout' })
          expect(res.line['waitMs'] as number).toBeGreaterThanOrEqual(1000)
        },
        30000
      )

      itArm64Only.each([
        ['the account switch', 'acct=0'],
        ['the app switch', 'app=0']
      ])('syncs nothing when %s is off', (_name, scenario) => {
        const res = sync(scenario)
        expect(res.line).toMatchObject({
          ready: 0,
          reason: 'cloud-disabled',
          hasCloud: 1,
          waitMs: 0
        })
        expect(res.calls).toEqual([])
      })

      itArm64Only.each([
        ['quota and no files', 'quota=1000 files=0', 1],
        ['files and no quota', 'quota=0 files=3', 1],
        ['neither', 'quota=0 files=0', 0],
        ['both reads unresolved', 'drop=8 files=0 quota=0', 0]
      ])('reports hasCloud for %s', (_name, scenario, hasCloud) => {
        expect(sync(scenario).line).toMatchObject({ hasCloud })
      })

      itArm64Only.each([
        ['SynchronizeApp is missing', 'drop=1', 'SynchronizeApp'],
        ['IsAppSyncInProgress is missing', 'drop=2', 'IsAppSyncInProgress'],
        ['the neighbour guard fails', 'gap=1', 'SynchronizeApp'],
        ['the state read is missing', 'drop=3', 'GetRemoteStorageSyncState'],
        [
          'HaveLatestFilesLocally is missing',
          'drop=4',
          'HaveLatestFilesLocally'
        ],
        [
          'the conflict read is missing',
          'drop=5',
          'GetConflictingFileTimestamps'
        ],
        ['the account switch is missing', 'drop=6', 'IsCloudEnabledForAccount'],
        ['the app switch is missing', 'drop=7', 'IsCloudEnabledForApp']
      ])('calls nothing that writes when %s', (_name, scenario, method) => {
        const res = sync(scenario)
        expect(res.status).toBe(2)
        expect(res.line).toEqual({
          result: 'unavailable',
          reason: `method-unverified:${method}`
        })
        expect(res.calls).toEqual([])
      })

      itArm64Only.each([
        ['Steam is not running', 'pipe=0', 'steam-not-running'],
        ['nobody is signed in', 'user=0', 'not-signed-in'],
        ['Steam is not logged on', 'known=1 logon=0', 'not-logged-on'],
        [
          'the logon read is missing',
          'nologon=1',
          'method-unverified:BLoggedOn'
        ]
      ])('is unavailable when %s', (_name, scenario, reason) => {
        const res = sync(scenario)
        expect(res.status).toBe(2)
        expect(res.line).toEqual({ result: 'unavailable', reason })
        expect(res.calls).toEqual([])
      })

      itArm64Only('--dry-run reads state and calls no sync', () => {
        const res = sync('', '5', ['--dry-run'])
        expect(res.status).toBe(0)
        expect(res.line).toMatchObject({
          result: 'ok',
          ready: 0,
          reason: 'not-synced',
          dryRun: true,
          state: 8,
          haveLatest: 0
        })
        expect(res.calls).toEqual([])
      })
    })
  }
)
