/**
 * The steaminstall reply narrowers (Phase 90.1, 90.1-21, T-90.1-63): each reads a recorded golden reply (the TS
 * recording the Rust replays are held to, `gamelib-steaminstall/tests/fixtures/golden`) into the same value, and turns a
 * malformed reply or a rejection into the op's plain refusal or error result, never a half-built value or a throw.
 */
import { REPO_ROOT } from 'backend/testUtils/infoPortGate'
import { readFileSync } from 'fs'
import { t } from 'i18next'
import { join } from 'path'
import * as replies from '../installReplies'
import {
  parseAcfInstalldir,
  parseAcfInstalledDepotsReply,
  parseBooleanReply,
  parseBridgeUpdateContext,
  parseCancelDeleteReply,
  parseDepotOutcome,
  parseEstimateReply,
  parseExecReply,
  parseInstallAppOutcome,
  parseInstallReply,
  parseInstallResult,
  parseLibraryTargets,
  parseMoveAppOutcome,
  parsePrescreenReply,
  parseSelectFilesReply,
  parseSharedRedistReply,
  parseUpdatePromptAnswer,
  parseUpdatePromptPlan,
  parseUpdateStates
} from '../installReplies'

const GOLDEN = 'src-tauri/crates/gamelib-steaminstall/tests/fixtures/golden'

/** The `result` of the first step named `op` in one golden case. */
function golden(family: string, kase: string, op: string): unknown {
  const file = join(REPO_ROOT, GOLDEN, family, `${family}--${kase}.json`)
  const doc = JSON.parse(readFileSync(file, 'utf8')) as {
    steps: Array<{ op: string; result: unknown }>
  }
  const step = doc.steps.find((s) => s.op === op)
  if (!step) throw new Error(`${family}--${kase} has no ${op} step`)
  return step.result
}

/** `golden(...)[member]`: the recordings wrap some replies beside their side effects. */
function goldenMember(
  family: string,
  kase: string,
  op: string,
  member: string
): unknown {
  return (golden(family, kase, op) as Record<string, unknown>)[member]
}

const rejection = new Error('steaminstall:not-ready')

/** What `parse` makes of a rejection passed through `.then(parse, parse)`, as a caller would. */
function rejected<T>(parse: (reply: unknown) => T): Promise<T> {
  return Promise.reject(rejection).then(parse, parse)
}

/** Values no reply has the shape of, for every narrower. */
const JUNK: readonly unknown[] = [null, undefined, 'x', 42, [], {}]

/** The generic install copy as this test's i18next renders it (the same key and default the TS classifier used). */
const GENERIC = t(
  'gamelib:steam.download.error.genericV2',
  'The Steam download failed.'
)
const UNREADABLE = 'The Steam install service gave no usable reply'

/** Each narrower over junk, the extra malformed replies given, and a rejection, all equal to `failed`. */
function expectFailsClosed(
  parse: (reply: unknown) => unknown,
  failed: unknown,
  malformed: readonly unknown[] = []
): Promise<void> {
  for (const bad of [...JUNK, ...malformed]) {
    expect({ bad, parsed: parse(bad) }).toEqual({ bad, parsed: failed })
  }
  return rejected(parse).then((parsed) => {
    expect(parsed).toEqual(failed)
  })
}

describe('the narrower tests', () => {
  it('cover every exported narrower', () => {
    expect(Object.keys(replies).sort()).toEqual([
      'parseAcfInstalldir',
      'parseAcfInstalledDepotsReply',
      'parseBooleanReply',
      'parseBridgeUpdateContext',
      'parseCancelDeleteReply',
      'parseDepotOutcome',
      'parseEstimateReply',
      'parseExecReply',
      'parseInstallAppOutcome',
      'parseInstallReply',
      'parseInstallResult',
      'parseLibraryTargets',
      'parseMoveAppOutcome',
      'parsePrescreenReply',
      'parseSelectFilesReply',
      'parseSharedRedistReply',
      'parseUpdatePromptAnswer',
      'parseUpdatePromptPlan',
      'parseUpdateStates'
    ])
  })
})

describe('parseInstallReply', () => {
  const failed = {
    result: { status: 'error', error: GENERIC, errorAction: 'retry' }
  }

  it('reads a recorded native install reply, handoff included', () => {
    const reply = golden('install_flow', 'native-ok-handoff', 'install')
    expect(parseInstallReply(reply)).toEqual(reply)
    expect(parseInstallReply(reply).handoff?.skippedDepots).toEqual([])
  })

  it('reads recorded results with their optional members, and a handoff reply with none', () => {
    for (const [kase, op] of [
      ['installdir-fallback', 'install'],
      ['error-classified', 'install'],
      ['abort-during-client-gate', 'install'],
      ['handoff-client-not-ready', 'handoffInstall'],
      ['handoff-open-and-poll', 'handoffInstall']
    ] as const) {
      const reply = golden('install_flow', kase, op)
      expect({ kase, parsed: parseInstallReply(reply) }).toEqual({
        kase,
        parsed: reply
      })
    }
  })

  it('drops a member it does not know', () => {
    expect(
      parseInstallReply({ result: { status: 'done', extra: 1 }, other: 2 })
    ).toEqual({ result: { status: 'done' } })
  })

  it('turns a malformed reply or a rejection into the generic install error, with no handoff', () =>
    expectFailsClosed(parseInstallReply, failed, [
      { result: null },
      { result: { status: 'finished' } },
      { result: { status: 'error', error: 7 } },
      { result: { status: 'done', errorAction: 'reboot' } },
      { result: { status: 'done', deferredToSetup: 'yes' } },
      { result: { status: 'done' }, handoff: null },
      { result: { status: 'done' }, handoff: { manifestPath: '/a.acf' } },
      {
        result: { status: 'done' },
        handoff: { manifestPath: '/a.acf', skippedDepots: [1] }
      }
    ]))
})

describe('parseInstallResult', () => {
  it('reads recorded update_native results', () => {
    for (const kase of [
      'acf-pending-target-equal-build-uses-pics',
      'already-current-invalidates',
      'handoff-poll-not-owned',
      'installapp-error',
      'running-refusal'
    ]) {
      const reply = goldenMember(
        'update_native',
        kase,
        'updateRegisteredSteamGame',
        'result'
      )
      expect({ kase, parsed: parseInstallResult(reply) }).toEqual({
        kase,
        parsed: reply
      })
    }
  })

  it('fails closed to the generic install error', () =>
    expectFailsClosed(
      parseInstallResult,
      { status: 'error', error: GENERIC, errorAction: 'retry' },
      [{ status: 'later' }, { status: 'done', handedOffToSteam: 1 }]
    ))
})

describe('parseBooleanReply', () => {
  it('reads recorded queue-head replies', () => {
    expect(
      parseBooleanReply(
        golden(
          'resume_cancel',
          'queue-head-installed-clears-breadcrumb',
          'steamQueueHeadAlreadyInstalled'
        )
      )
    ).toBe(true)
    expect(
      parseBooleanReply(
        golden(
          'resume_cancel',
          'queue-head-not-installed',
          'steamQueueHeadAlreadyInstalled'
        )
      )
    ).toBe(false)
  })

  it('anything but true, a rejection included, is false', () =>
    expectFailsClosed(parseBooleanReply, false, ['true', 1]))
})

describe('parseCancelDeleteReply', () => {
  it('reads recorded deleted and refused replies', () => {
    for (const kase of [
      'cancel-delete-partial',
      'cancel-refuses-breadcrumb-incomplete',
      'cancel-safety-no-is-protected-root'
    ]) {
      const reply = golden('resume_cancel', kase, 'deleteCancelledSteamInstall')
      expect({ kase, parsed: parseCancelDeleteReply(reply) }).toEqual({
        kase,
        parsed: reply
      })
    }
  })

  it('fails closed to a refusal that keeps every file', () =>
    expectFailsClosed(
      parseCancelDeleteReply,
      { status: 'refused', reason: 'unreadable reply' },
      [
        { status: 'refused' },
        { status: 'gone' },
        { status: 'refused', reason: 1 }
      ]
    ))
})

describe('parseUpdateStates', () => {
  it('reads recorded detection passes, reasons, pending and estimates included', () => {
    for (const kase of [
      'bridge-and-registered-one-pass',
      'bridge-branch-password-gated',
      'pics-timeout-keeps-prior',
      'registered-acf-update-pending',
      'record-estimate-survives-a-pass'
    ]) {
      const states = goldenMember(
        'update_detect',
        kase,
        'detectSteamUpdates',
        'states'
      )
      expect(Array.isArray(states) && states.length > 0).toBe(true)
      expect({ kase, parsed: parseUpdateStates(states) }).toEqual({
        kase,
        parsed: states
      })
    }
  })

  it('fails closed to no states, one bad state included', () => {
    const good = {
      appId: '440',
      kind: 'bridge',
      state: 'stale',
      installedBuild: '100',
      branch: 'public',
      checkedAt: 1
    }
    return expectFailsClosed(
      parseUpdateStates,
      [],
      [
        [good, { ...good, state: 'old' }],
        [{ ...good, kind: 'native' }],
        [{ ...good, reason: 'because' }],
        [{ ...good, pending: { bytesToDownload: 1 } }],
        [{ ...good, estimate: { targetBuild: '2' } }],
        [{ ...good, checkedAt: '1' }]
      ]
    )
  })
})

describe('parseUpdatePromptPlan', () => {
  /** The members Rust answers for each kind (the TS recording also carries the dialog it showed, which Rust does not). */
  const RUST_MEMBERS: Record<string, readonly string[]> = {
    launch: ['kind'],
    ask: ['kind', 'messageKey', 'title', 'message', 'targetBuild'],
    'abort-notice': ['kind', 'messageKey', 'title', 'body']
  }

  it('reads recorded ask, abort-notice and launch decisions', () => {
    for (const kase of [
      'prompt-aborted-in-flight-ignored',
      'prompt-partial-ledger',
      'prompt-acf-bit4-cleared',
      'prompt-update-queued-queue-running',
      'prompt-current-launches'
    ]) {
      const decision = goldenMember(
        'update_detect',
        kase,
        'gateBridgeLaunchOnUpdate',
        'decision'
      ) as Record<string, unknown>
      const wire = Object.fromEntries(
        (RUST_MEMBERS[String(decision.kind)] ?? []).map((k) => [k, decision[k]])
      )
      expect({ kase, parsed: parseUpdatePromptPlan(decision) }).toEqual({
        kase,
        parsed: wire
      })
    }
    expect(parseUpdatePromptPlan({ kind: 'invalid-args' })).toEqual({
      kind: 'invalid-args'
    })
  })

  it("fails closed to launch, the gate's no-update answer", () =>
    expectFailsClosed(parseUpdatePromptPlan, { kind: 'launch' }, [
      { kind: 'ask', messageKey: 'k', title: 't', message: 'm' },
      { kind: 'abort-notice', messageKey: 'k', title: 't' },
      { kind: 'queue-update' }
    ]))
})

describe('parseUpdatePromptAnswer', () => {
  it('reads the two answers Rust gives', () => {
    expect(parseUpdatePromptAnswer({ kind: 'queue-update' })).toEqual({
      kind: 'queue-update'
    })
    expect(parseUpdatePromptAnswer({ kind: 'launch' })).toEqual({
      kind: 'launch'
    })
  })

  it('fails closed to launch', () =>
    expectFailsClosed(parseUpdatePromptAnswer, { kind: 'launch' }, [
      { kind: 'ask' },
      { kind: 'QUEUE-UPDATE' }
    ]))
})

describe('parseExecReply', () => {
  it('reads recorded uninstall and validate ExecResults', () => {
    for (const [family, kase, op] of [
      ['uninstall', 'delegate-steam-uninstall', 'uninstallNative'],
      ['uninstall', 'gamelib-refused-protected-root', 'uninstallNative'],
      ['uninstall', 'gamelib-remove-failed-part-way', 'uninstallNative'],
      ['validate', 'aborted-while-waiting', 'validateRegistered']
    ] as const) {
      const reply = goldenMember(family, kase, op, 'result')
      expect({ kase, parsed: parseExecReply(reply) }).toEqual({
        kase,
        parsed: reply
      })
    }
  })

  it("keeps Rust's clear-pending-adoption flag", () => {
    expect(
      parseExecReply({ stdout: '', stderr: '', clearPendingAdoption: true })
    ).toEqual({ stdout: '', stderr: '', clearPendingAdoption: true })
  })

  it('fails closed to failed, neither a clean removal nor a refusal that changed nothing', () =>
    expectFailsClosed(
      parseExecReply,
      { stdout: '', stderr: UNREADABLE, error: UNREADABLE, failed: true },
      [
        { stdout: '' },
        { stdout: '', stderr: 1 },
        { stdout: '', stderr: '', refused: 'yes' },
        { stdout: '', stderr: '', error: false }
      ]
    ))
})

describe('parseInstallAppOutcome', () => {
  it('reads recorded InstallApp outcomes', () => {
    for (const kase of [
      'install-ok',
      'install-error',
      'install-unavailable',
      'install-helper-missing'
    ]) {
      const outcome = goldenMember(
        'helper',
        kase,
        'requestSteamInstallApp',
        'outcome'
      )
      expect({ kase, parsed: parseInstallAppOutcome(outcome) }).toEqual({
        kase,
        parsed: outcome
      })
    }
  })

  it('fails closed to unavailable', () =>
    expectFailsClosed(
      parseInstallAppOutcome,
      { kind: 'unavailable', reason: 'unreadable-reply' },
      [{ kind: 'ok' }, { kind: 'error', code: '8' }, { kind: 'done' }]
    ))
})

describe('parseMoveAppOutcome', () => {
  it('reads recorded MoveApp outcomes', () => {
    for (const kase of [
      'move-error-stage',
      'move-not-settled',
      'move-wait-ok-add-library',
      'move-refused',
      'move-non-numeric-appid'
    ]) {
      const outcome = goldenMember(
        'helper',
        kase,
        'requestSteamMoveApp',
        'outcome'
      )
      expect({ kase, parsed: parseMoveAppOutcome(outcome) }).toEqual({
        kase,
        parsed: outcome
      })
    }
  })

  it('reads addedLibrary false as absent', () => {
    expect(
      parseMoveAppOutcome({
        kind: 'error',
        stage: 'AddLibraryFolder',
        code: 2,
        addedLibrary: false
      })
    ).toEqual({ kind: 'error', stage: 'AddLibraryFolder', code: 2 })
  })

  it('fails closed to unavailable', () =>
    expectFailsClosed(
      parseMoveAppOutcome,
      { kind: 'unavailable', reason: 'unreadable-reply' },
      [
        { kind: 'ok', tracked: true, finished: true, installState: 4 },
        { kind: 'not-settled', reason: 'r', installState: null },
        { kind: 'refused' },
        { kind: 'error', stage: 'MoveApp', code: 18, addedLibrary: 'yes' }
      ]
    ))
})

describe('parseLibraryTargets', () => {
  it('reads recorded library target lists', () => {
    for (const kase of ['library-targets-several', 'library-targets-one']) {
      const targets = golden(
        'install_location',
        kase,
        'listSteamLibraryTargets'
      )
      expect({ kase, parsed: parseLibraryTargets(targets) }).toEqual({
        kase,
        parsed: targets
      })
    }
  })

  it('fails closed to no targets, one bad target included', () =>
    expectFailsClosed(
      parseLibraryTargets,
      [],
      [
        [
          { path: '/a', steamappsDir: '/a/steamapps', isPrimary: true },
          { path: '/b', steamappsDir: '/b/steamapps' }
        ]
      ]
    ))
})

describe('parseAcfInstalldir', () => {
  it('reads recorded installdir reads', () => {
    expect(
      parseAcfInstalldir(
        golden(
          'install_location',
          'acf-installdir-present',
          'readAcfInstalldir'
        )
      )
    ).toBe("Len's Island")
    expect(
      parseAcfInstalldir(
        golden('install_location', 'acf-installdir-absent', 'readAcfInstalldir')
      )
    ).toBeNull()
  })

  it('fails closed to null', async () => {
    for (const bad of [null, undefined, 42, true, [], {}]) {
      expect(parseAcfInstalldir(bad)).toBeNull()
    }
    expect(await rejected(parseAcfInstalldir)).toBeNull()
  })
})

describe('parseAcfInstalledDepotsReply', () => {
  it('reads recorded installed-depot reads, a DLC depot and an empty parse included', () => {
    for (const [family, kase] of [
      ['install_location', 'acf-installed-depots-present'],
      ['install_location', 'acf-installed-depots-malformed'],
      ['plan_select', 'opt-in-dlc-installed-derived']
    ] as const) {
      const reply = golden(family, kase, 'readAcfInstalledDepots')
      expect({ kase, parsed: parseAcfInstalledDepotsReply(reply) }).toEqual({
        kase,
        parsed: reply
      })
    }
    expect(
      parseAcfInstalledDepotsReply({
        installedDepots: [
          { depotId: '1', manifest: '2', size: '3', dlcAppId: '4' }
        ]
      })
    ).toEqual({
      installedDepots: [
        { depotId: '1', manifest: '2', size: '3', dlcAppId: '4' }
      ]
    })
  })

  it('fails closed to null, one bad depot included', () =>
    expectFailsClosed(parseAcfInstalledDepotsReply, null, [
      { buildid: 100, installedDepots: [] },
      { installedDepots: [{ depotId: '1', manifest: '2', size: 3 }] },
      { buildid: '1' }
    ]))
})

describe('parseDepotOutcome', () => {
  it('reads recorded bridge and install job outcomes, a delta included', () => {
    for (const [family, kase, op] of [
      ['bridge_job', 'update-delta', 'downloadSteamDepotsRust'],
      ['bridge_job', 'verify-clean', 'verifyInstalledDepotsRust'],
      ['install_job', 'outcome-error-classified', 'downloadSteamDepotsRust'],
      ['install_job', 'outcome-cancelled', 'downloadSteamDepotsRust'],
      [
        'install_job',
        'skipped-depots-key-and-manifest',
        'downloadSteamDepotsRust'
      ]
    ] as const) {
      const reply = golden(family, kase, op)
      expect({ kase, parsed: parseDepotOutcome(reply) }).toEqual({
        kase,
        parsed: reply
      })
    }
  })

  it('fails closed to the generic error, never a done', () =>
    expectFailsClosed(
      parseDepotOutcome,
      { status: 'error', error: GENERIC, errorAction: 'retry' },
      [
        { status: 'finished' },
        { status: 'done', skippedDepots: [1] },
        { status: 'done', delta: { mode: 'chunk' } },
        { status: 'error', errorAction: 'later' }
      ]
    ))
})

describe('parseSelectFilesReply', () => {
  it('reads recorded select-files replies', () => {
    for (const kase of [
      'select-files-ok',
      'select-files-path-outside-refused'
    ]) {
      const reply = golden('bridge_job', kase, 'downloadSelectedDepotFilesRust')
      expect({ kase, parsed: parseSelectFilesReply(reply) }).toEqual({
        kase,
        parsed: reply
      })
    }
  })

  it('fails closed to an error with no files, one bad file included', () =>
    expectFailsClosed(
      parseSelectFilesReply,
      { status: 'error', files: [], error: GENERIC },
      [
        { status: 'done' },
        { status: 'done', files: [{ filename: 'a', size: '1', sha1: 'x' }] },
        { status: 'later', files: [] }
      ]
    ))
})

describe('parsePrescreenReply', () => {
  it('reads recorded prescreen verdicts', () => {
    for (const kase of ['prescreen-ok-x64', 'prescreen-lease-refused']) {
      const reply = golden('plan_build', kase, 'prescreen')
      expect(parsePrescreenReply(reply)).toBe(reply)
    }
    for (const v of ['none', 'x86', 'x64', 'both', 'unknown']) {
      expect(parsePrescreenReply(v)).toBe(v)
    }
  })

  it('fails closed to unknown', () =>
    expectFailsClosed(parsePrescreenReply, 'unknown', ['X64', 'arm64']))
})

describe('parseSharedRedistReply', () => {
  it('reads recorded shared redist results, entries and an opted-in other included', () => {
    for (const kase of [
      'ok-declared-directx-vcredist',
      'opt-in-other-downloaded',
      'none-declared',
      'skip-two-installscripts'
    ]) {
      const reply = goldenMember(
        'redist',
        kase,
        'downloadSharedRedistDepots',
        'result'
      )
      expect({ kase, parsed: parseSharedRedistReply(reply) }).toEqual({
        kase,
        parsed: reply
      })
    }
  })

  it('fails closed to offline with no depots (deferred, ledger unsettled)', () => {
    const depot = {
      depotId: '228990',
      gid: '9',
      kind: 'directx',
      label: 'DirectX',
      installDirHost: '/cache',
      entries: []
    }
    return expectFailsClosed(
      parseSharedRedistReply,
      { status: 'offline', depots: [], failed: [], skipped: [] },
      [
        { status: 'ok', depots: [], failed: [] },
        {
          status: 'ok',
          depots: [{ ...depot, kind: 'dotnet' }],
          failed: [],
          skipped: []
        },
        {
          status: 'ok',
          depots: [{ ...depot, entries: [{ name: 'x', processes: [] }] }],
          failed: [],
          skipped: []
        },
        { status: 'done', depots: [], failed: [], skipped: [] }
      ]
    )
  })
})

describe('parseEstimateReply', () => {
  it('reads recorded estimates and their errors', () => {
    for (const kase of [
      'estimate-ok',
      'estimate-old-manifest-missing-and-new-depot',
      'estimate-no-bridge-install',
      'estimate-timeout'
    ]) {
      const reply = goldenMember(
        'update_estimate',
        kase,
        'estimateBridgeUpdate',
        'result'
      )
      expect({ kase, parsed: parseEstimateReply(reply) }).toEqual({
        kase,
        parsed: reply
      })
    }
  })

  it('fails closed to { error }', () =>
    expectFailsClosed(parseEstimateReply, { error: UNREADABLE }, [
      { error: 7 },
      { targetBuild: '200', downloadBytes: 1 }
    ]))
})

describe('parseBridgeUpdateContext', () => {
  it('reads a recorded context, its GID pairs back into a Map', () => {
    const reply = golden(
      'update_estimate',
      'context-bridge',
      'resolveBridgeUpdateContext'
    ) as Record<string, unknown>
    const parsed = parseBridgeUpdateContext(reply)
    expect(parsed).toEqual({
      ...reply,
      oldGidByDepot: new Map(reply.oldGidByDepot as Array<[string, string]>)
    })
    expect('error' in parsed ? null : parsed.oldGidByDepot.get('441')).toBe(
      '7234567890123456789'
    )
  })

  it('reads recorded errors, and a repeated depot as new Map(pairs) did', () => {
    for (const kase of [
      'context-registered-has-none',
      'context-manifest-unreadable'
    ]) {
      const reply = golden(
        'update_estimate',
        kase,
        'resolveBridgeUpdateContext'
      )
      expect(parseBridgeUpdateContext(reply)).toEqual(reply)
    }
    const parsed = parseBridgeUpdateContext({
      bridgeBottleName: 'b',
      steamappsDir: '/s',
      installdir: 'i',
      branch: 'public',
      oldGidByDepot: [
        ['1', 'a'],
        ['2', 'b'],
        ['1', 'c']
      ]
    })
    expect('error' in parsed ? null : [...parsed.oldGidByDepot]).toEqual([
      ['1', 'c'],
      ['2', 'b']
    ])
  })

  it('fails closed to { error }', () =>
    expectFailsClosed(parseBridgeUpdateContext, { error: UNREADABLE }, [
      { error: 1 },
      {
        bridgeBottleName: 'b',
        steamappsDir: '/s',
        installdir: 'i',
        branch: 'public',
        oldGidByDepot: [['1']]
      },
      { bridgeBottleName: 'b', steamappsDir: '/s', installdir: 'i' }
    ]))
})
