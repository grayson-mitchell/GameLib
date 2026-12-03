/**
 * The steaminstall shims (Phase 90.1, 90.1-21, D-23): each sends exactly one call on its `RUST_STEAMINSTALL_*` channel
 * with the args its parameters build, and returns what Rust answered, unchanged. The schedule test proves the one-call
 * shape; this proves the call itself, for every shim.
 *
 * The hygiene scan (T-90.1-62, the T-90-49 precedent) reads `installShims.ts` and `installReplies.ts` with comments
 * stripped and finds no identifier or property named like a credential, a depot key or a manifest request code.
 */
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import { walkStripped } from 'backend/testUtils/infoPortGate'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'fs'
import { tmpdir } from 'os'
import { join } from 'path'
import * as replies from '../installReplies'
import * as shims from '../installShims'

function rustReturning(reply: unknown) {
  const calls: Array<{ channel: string; args: unknown[] }> = []
  const rust = {
    requestRustInvoke: (channel: string, args: unknown[]) => {
      calls.push({ channel, args })
      return Promise.resolve(reply)
    }
  } as unknown as RustInvokeDeps
  return { rust, calls }
}

const depotOpts = {
  os: 'windows' as const,
  language: 'english',
  branch: 'public',
  targetSteamappsDir: '/bottle/steamapps',
  installdir: 'Game',
  defaultSteamPath: null,
  sessionReason: 'user-install' as const,
  oldGidByDepot: [['441', '7234567890123456789']] as Array<[string, string]>,
  chosenOptInDlc: null
}

/** Each shim: how it is called, and the one `[channel, args]` it must send. */
const CASES: ReadonlyArray<{
  name: keyof typeof shims
  call: (rust: RustInvokeDeps) => Promise<unknown>
  channel: string
  args: unknown[]
}> = [
  {
    name: 'steaminstallInstall',
    call: (rust) =>
      shims.steaminstallInstall(rust, {
        appId: '100',
        os: 'macos',
        targetSteamappsDirOverride: null,
        pollerSource: null,
        installArgs: { path: '/Steam', platformToInstall: 'Mac' }
      }),
    channel: 'steaminstall_install',
    args: [
      {
        appId: '100',
        os: 'macos',
        targetSteamappsDirOverride: null,
        pollerSource: null,
        installArgs: { path: '/Steam', platformToInstall: 'Mac' }
      }
    ]
  },
  {
    name: 'steaminstallCancel',
    call: (rust) => shims.steaminstallCancel(rust, '100'),
    channel: 'steaminstall_cancel',
    args: [{ appId: '100' }]
  },
  {
    name: 'steaminstallHandoff',
    call: (rust) =>
      shims.steaminstallHandoff(rust, {
        appId: '100',
        experimentalInstallApp: true,
        path: '/Steam'
      }),
    channel: 'steaminstall_handoff',
    args: [{ appId: '100', experimentalInstallApp: true, path: '/Steam' }]
  },
  {
    name: 'steaminstallResume',
    call: (rust) => shims.steaminstallResume(rust, '100'),
    channel: 'steaminstall_resume',
    args: [{ appId: '100' }]
  },
  {
    name: 'steaminstallDeleteCancelled',
    call: (rust) =>
      shims.steaminstallDeleteCancelled(rust, {
        appId: '100',
        knownInstalls: [{ key: 'gog:1', path: '/Games/One', title: 'One' }],
        protectedRoots: ['/Games']
      }),
    channel: 'steaminstall_delete_cancelled',
    args: [
      {
        appId: '100',
        knownInstalls: [{ key: 'gog:1', path: '/Games/One', title: 'One' }],
        protectedRoots: ['/Games']
      }
    ]
  },
  {
    name: 'steaminstallQueueHeadInstalled',
    call: (rust) =>
      shims.steaminstallQueueHeadInstalled(rust, {
        appId: '100',
        params: { path: '/Steam' }
      }),
    channel: 'steaminstall_queue_head_installed',
    args: [{ appId: '100', params: { path: '/Steam' } }]
  },
  {
    name: 'steaminstallDetectUpdates',
    call: (rust) =>
      shims.steaminstallDetectUpdates(rust, {
        appIds: ['440'],
        force: true,
        timeoutMs: 3000
      }),
    channel: 'steaminstall_detect_updates',
    args: [{ appIds: ['440'], force: true, timeoutMs: 3000 }]
  },
  {
    name: 'steaminstallUpdateNative',
    call: (rust) =>
      shims.steaminstallUpdateNative(rust, {
        appId: '730',
        experimentalInstallApp: false
      }),
    channel: 'steaminstall_update_native',
    args: [{ appId: '730', experimentalInstallApp: false }]
  },
  {
    name: 'steaminstallUpdatePromptPlan',
    call: (rust) =>
      shims.steaminstallUpdatePromptPlan(rust, {
        appId: '440',
        inFlight: false,
        queuedUpdate: true,
        queueRunning: false
      }),
    channel: 'steaminstall_update_prompt_plan',
    args: [
      { appId: '440', inFlight: false, queuedUpdate: true, queueRunning: false }
    ]
  },
  {
    name: 'steaminstallUpdatePromptAnswer',
    call: (rust) =>
      shims.steaminstallUpdatePromptAnswer(rust, {
        appId: '440',
        targetBuild: '200',
        answer: 'dont-ask-again'
      }),
    channel: 'steaminstall_update_prompt_answer',
    args: [{ appId: '440', targetBuild: '200', answer: 'dont-ask-again' }]
  },
  {
    name: 'steaminstallUninstallNative',
    call: (rust) =>
      shims.steaminstallUninstallNative(rust, {
        appId: '730',
        mode: 'delegate',
        roots: {
          steamRoot: '/Steam',
          bottleSteamappsRoot: null,
          bridgeSteamappsRoot: null
        },
        bridgeAuthoritative: false,
        knownInstalls: null,
        protectedRoots: []
      }),
    channel: 'steaminstall_uninstall_native',
    args: [
      {
        appId: '730',
        mode: 'delegate',
        roots: {
          steamRoot: '/Steam',
          bottleSteamappsRoot: null,
          bridgeSteamappsRoot: null
        },
        bridgeAuthoritative: false,
        knownInstalls: null,
        protectedRoots: []
      }
    ]
  },
  {
    name: 'steaminstallValidate',
    call: (rust) => shims.steaminstallValidate(rust, '730'),
    channel: 'steaminstall_validate',
    args: [{ appId: '730' }]
  },
  {
    name: 'steaminstallHelperRequest',
    call: (rust) =>
      shims.steaminstallHelperRequest(rust, {
        kind: 'move',
        appId: '730',
        libraryPath: '/Volumes/Games/SteamLibrary',
        wait: true,
        addLibrary: true
      }),
    channel: 'steaminstall_helper_request',
    args: [
      {
        kind: 'move',
        appId: '730',
        libraryPath: '/Volumes/Games/SteamLibrary',
        wait: true,
        addLibrary: true
      }
    ]
  },
  {
    name: 'steaminstallLibraryTargets',
    call: (rust) => shims.steaminstallLibraryTargets(rust),
    channel: 'steaminstall_library_targets',
    args: []
  },
  {
    name: 'steaminstallReadAcfInstalldir',
    call: (rust) =>
      shims.steaminstallReadAcfInstalldir(rust, '/Steam/steamapps', '440'),
    channel: 'steaminstall_read_acf_installdir',
    args: [{ steamappsDir: '/Steam/steamapps', appId: '440' }]
  },
  {
    name: 'steaminstallReadAcfInstalledDepots',
    call: (rust) =>
      shims.steaminstallReadAcfInstalledDepots(
        rust,
        '/bottle/steamapps',
        '440'
      ),
    channel: 'steaminstall_read_acf_installed_depots',
    args: [{ steamappsDir: '/bottle/steamapps', appId: '440' }]
  },
  {
    name: 'steaminstallDownloadDepots',
    call: (rust) =>
      shims.steaminstallDownloadDepots(rust, { appId: '440', opts: depotOpts }),
    channel: 'steaminstall_download_depots',
    args: [{ appId: '440', opts: depotOpts }]
  },
  {
    name: 'steaminstallVerify',
    call: (rust) =>
      shims.steaminstallVerify(rust, {
        appId: '440',
        opts: depotOpts,
        installed: {
          buildid: '100',
          depots: [{ depotId: '441', manifest: '7234567890123456789' }]
        }
      }),
    channel: 'steaminstall_verify',
    args: [
      {
        appId: '440',
        opts: depotOpts,
        installed: {
          buildid: '100',
          depots: [{ depotId: '441', manifest: '7234567890123456789' }]
        }
      }
    ]
  },
  {
    name: 'steaminstallSelectFiles',
    call: (rust) =>
      shims.steaminstallSelectFiles(rust, {
        appId: '440',
        opts: depotOpts,
        selectPaths: ['bin/steam_api64.dll']
      }),
    channel: 'steaminstall_select_files',
    args: [
      { appId: '440', opts: depotOpts, selectPaths: ['bin/steam_api64.dll'] }
    ]
  },
  {
    name: 'steaminstallPrescreen',
    call: (rust) =>
      shims.steaminstallPrescreen(rust, { appId: '440', opts: depotOpts }),
    channel: 'steaminstall_prescreen',
    args: [{ appId: '440', opts: depotOpts }]
  },
  {
    name: 'steaminstallSharedRedist',
    call: (rust) =>
      shims.steaminstallSharedRedist(rust, {
        gameAppId: '440',
        cacheSteamappsDir: '/cache/steamapps',
        optInDepotIds: ['229004'],
        allowLogon: false
      }),
    channel: 'steaminstall_shared_redist',
    args: [
      {
        gameAppId: '440',
        cacheSteamappsDir: '/cache/steamapps',
        optInDepotIds: ['229004'],
        allowLogon: false
      }
    ]
  },
  {
    name: 'steaminstallEstimateUpdate',
    call: (rust) =>
      shims.steaminstallEstimateUpdate(rust, {
        appId: '440',
        timeoutMs: 60000,
        chosenOptInDlc: ['500']
      }),
    channel: 'steaminstall_estimate_update',
    args: [{ appId: '440', timeoutMs: 60000, chosenOptInDlc: ['500'] }]
  },
  {
    name: 'steaminstallBridgeUpdateContext',
    call: (rust) => shims.steaminstallBridgeUpdateContext(rust, '440'),
    channel: 'steaminstall_bridge_update_context',
    args: [{ appId: '440' }]
  }
]

describe('steaminstall shims', () => {
  it('the cases cover every exported shim, once each', () => {
    expect(CASES.map((c) => c.name).sort()).toEqual(
      Object.keys(shims)
        .filter((k) => k.startsWith('steaminstall'))
        .sort()
    )
    expect(CASES).toHaveLength(23)
  })

  for (const c of CASES) {
    it(`${c.name} sends its args on ${c.channel} and returns the reply unchanged`, async () => {
      const reply = { marker: c.name }
      const { rust, calls } = rustReturning(reply)
      await expect(c.call(rust)).resolves.toBe(reply)
      expect(calls).toEqual([{ channel: c.channel, args: c.args }])
    })
  }

  it('steaminstallDetectUpdates with no args sends a whole-library pass', async () => {
    const { rust, calls } = rustReturning([])
    await shims.steaminstallDetectUpdates(rust)
    expect(calls).toEqual([
      { channel: 'steaminstall_detect_updates', args: [{}] }
    ])
  })

  it('a rejection from Rust propagates unchanged', async () => {
    const err = new Error('steaminstall:not-ready')
    const rust = {
      requestRustInvoke: () => Promise.reject(err)
    } as unknown as RustInvokeDeps
    for (const c of CASES) {
      await expect(c.call(rust)).rejects.toBe(err)
    }
  })
})

describe('steaminstall shim and narrower hygiene (T-90.1-62)', () => {
  const SECRET_NAME = /\b(?:tokens?|refreshTokens?|depotKeys?|requestCodes?)\b/i
  const SHIMS_FILE = 'src/backend/storeManagers/steam/session/installShims.ts'
  const REPLIES_FILE =
    'src/backend/storeManagers/steam/session/installReplies.ts'
  const FILES = [SHIMS_FILE, REPLIES_FILE]
  const walk = walkStripped(['src/backend/storeManagers/steam/session'], {
    ext: /\.ts$/
  })

  it('neither file, comments stripped, names a credential, a depot key or a request code', () => {
    for (const path of FILES) {
      const file = walk.files.find((f) => f.path === path)
      expect({ path, found: file !== undefined }).toEqual({
        path,
        found: true
      })
      const hits = (file?.code ?? '')
        .split('\n')
        .filter((line) => SECRET_NAME.test(line))
      expect({ path, hits }).toEqual({ path, hits: [] })
    }
  })

  it('anti-vacuity: the stripped text still holds every export, so the scan read the code', () => {
    const code = (path: string): string =>
      walk.files.find((f) => f.path === path)?.code ?? ''
    for (const name of Object.keys(shims)) {
      expect({ name, seen: code(SHIMS_FILE).includes(name) }).toEqual({
        name,
        seen: true
      })
    }
    for (const name of Object.keys(replies)) {
      expect({ name, seen: code(REPLIES_FILE).includes(name) }).toEqual({
        name,
        seen: true
      })
    }
  })

  it('a planted secret-named property is found in code and ignored in a comment', () => {
    const dir = mkdtempSync(join(tmpdir(), 'steaminstall-hygiene-'))
    try {
      const session = join(dir, 'src/backend/storeManagers/steam/session')
      mkdirSync(session, { recursive: true })
      writeFileSync(
        join(session, 'planted.ts'),
        [
          '// a refreshToken never crosses (comment only)',
          'export const a = { appId: 1 }',
          'export const b = (r: { depotKey: string }) => r.depotKey'
        ].join('\n')
      )
      const planted = walkStripped(
        ['src/backend/storeManagers/steam/session'],
        { base: dir, ext: /\.ts$/ }
      )
      expect(planted.count).toBe(1)
      const lines = (planted.files[0]?.code ?? '')
        .split('\n')
        .filter((line) => SECRET_NAME.test(line))
      expect(lines).toHaveLength(1)
      expect(lines[0]).toMatch(/depotKey/)
    } finally {
      rmSync(dir, { recursive: true, force: true })
    }
  })
})
