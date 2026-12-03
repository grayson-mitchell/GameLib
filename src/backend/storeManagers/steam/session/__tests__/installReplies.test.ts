/**
 * The steaminstall reply narrowers (Phase 90.1, 90.1-21, T-90.1-63): each reads a recorded golden reply (the TS
 * recording the Rust replays are held to, `gamelib-steaminstall/tests/fixtures/golden`) into the same value, and turns a
 * malformed reply or a rejection into the op's plain refusal or error result, never a half-built value or a throw.
 */
import { REPO_ROOT } from 'backend/testUtils/infoPortGate'
import { readFileSync } from 'fs'
import i18next from 'i18next'
import { join } from 'path'
import { parseInstallReply } from '../installReplies'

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

const rejection = new Error('steaminstall:not-ready')

/** The generic install copy as this test's i18next renders it (the same key and default the TS classifier used). */
const GENERIC = i18next.t(
  'gamelib:steam.download.error.genericV2',
  'The Steam download failed.'
)

describe('parseInstallReply', () => {
  const failed = {
    result: {
      status: 'error',
      error: GENERIC,
      errorAction: 'retry'
    }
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

  it('turns a malformed reply into the generic install error, with no handoff', () => {
    for (const bad of [
      null,
      undefined,
      'done',
      42,
      [],
      {},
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
    ]) {
      expect({ bad, parsed: parseInstallReply(bad) }).toEqual({
        bad,
        parsed: failed
      })
    }
  })

  it('turns a rejection into the generic install error', async () => {
    const parsed = await Promise.reject(rejection).then(
      parseInstallReply,
      parseInstallReply
    )
    expect(parsed).toEqual(failed)
  })
})
