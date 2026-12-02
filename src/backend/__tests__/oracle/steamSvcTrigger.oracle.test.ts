/**
 * The Steam auth-trigger oracle (90-01, D-14, T-90-03): the origin allowlist, the keyring latch and
 * the one-shot refresh logon grant, recorded from the real `createSteamAuthTrigger()` before the Rust
 * trigger (90-07) ports them. The allowlist and the grant decide whether a Refresh logs on, so the
 * Rust port must not widen either: a renderer origin outside the allowlist maps to `startup`, a
 * named non-Steam runner never arms and never unlocks (T-d61-03), and `boot-probe` is reachable only
 * from the backend.
 *
 * One fresh trigger per case, driven through a sequence of calls. Each step records the call, its
 * return (the grant for `consume`), `currentTriggerLabel()` and `isSteamAuthUnlocked()`.
 *
 * `GAMELIB_WRITE_STEAMSVC_GOLDEN=1` writes the goldens (TS only, never from Rust); the default
 * compares. A wrong-looking recorded behaviour is recorded as it is and listed as a D-18 candidate in
 * the plan's SUMMARY; it is never fixed inside a golden diff.
 */
import { readFileSync } from 'fs'
import { join } from 'path'
import { createSteamAuthTrigger } from 'backend/storeManagers/steam/authTrigger'
import {
  assertManifest,
  expectEmptyCasesToFail,
  recordStep,
  retiredCases,
  steamSvcGoldenMode,
  syncManifest,
  withSteamSvcOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type GoldenCase,
  type GoldenStep
} from 'backend/testUtils/steamServicesOracle/harness'

const FAMILY = 'trigger'
const MODE = steamSvcGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor.
 */
export const TRIGGER_FLOOR = 40

// ---------------------------------------------------------------------------------------------
// The case model
// ---------------------------------------------------------------------------------------------

type TriggerOp =
  | { op: 'noteRefreshTrigger'; runner: unknown; origin?: unknown }
  | { op: 'noteSteamAuthTrigger'; trigger: string }
  | { op: 'consume' }
  | { op: 'reset' }

interface TriggerCase {
  id: string
  tag: GateTag
  steps: TriggerOp[]
}

const caseOf = (id: string, tag: GateTag, steps: TriggerOp[]): TriggerCase => ({
  id: `trigger--${id}`,
  tag,
  steps
})

const note = (runner: unknown, origin?: unknown): TriggerOp => ({
  op: 'noteRefreshTrigger',
  runner,
  ...(origin !== undefined ? { origin } : {})
})
const direct = (trigger: string): TriggerOp => ({
  op: 'noteSteamAuthTrigger',
  trigger
})
const consume: TriggerOp = { op: 'consume' }
const reset: TriggerOp = { op: 'reset' }

/** The origins `ORIGIN_TO_TRIGGER` lists; a source-scan test below keeps this list complete. */
const MAPPED_ORIGINS = [
  'action-icons-refresh-button',
  'redeem-steam-key',
  'steam-sync-notice-retry',
  'clear-cache',
  'steam-store-exit',
  'login-success',
  'steam-login'
] as const

/** The deliberate triggers (every `SteamAuthTrigger` but `startup`). */
const DELIBERATE = [
  'user-refresh',
  'game-page',
  'user-install',
  'user-play',
  'login',
  'boot-probe'
] as const

const GRANT = 'refresh-during-install' as const
const LATCH = 'sign-in' as const
const REFRESH = 'action-icons-refresh-button'

// ---------------------------------------------------------------------------------------------
// The case list
// ---------------------------------------------------------------------------------------------

function triggerCases(): TriggerCase[] {
  return [
    // Every mapped origin, noted by a Steam-inclusive runner, then consumed.
    ...MAPPED_ORIGINS.map((origin) =>
      caseOf(`origin-${origin}`, GRANT, [note('steam', origin), consume])
    ),
    // Origins that are deliberately unmapped: browsing and play never log on.
    caseOf('origins-unmapped-stay-startup', GRANT, [
      note('steam', 'game-status'),
      consume,
      note('steam', 'nav-tabs-games-tab'),
      consume,
      note('steam', 'login-screen'),
      consume
    ]),
    // The 'store-exit' origin arms the non-escalating grant, never 'user-refresh'.
    caseOf('store-exit-arms-store-exit-never-user-refresh', GRANT, [
      note('steam', 'steam-store-exit'),
      consume,
      note('steam', REFRESH),
      consume
    ]),

    // The three shapes that already include Steam in the fan-out, and the named Steam runner.
    caseOf('runner-undefined-arms', GRANT, [
      { op: 'noteRefreshTrigger', runner: undefined, origin: REFRESH },
      consume
    ]),
    caseOf('runner-null-arms', GRANT, [note(null, REFRESH), consume]),
    caseOf('runner-all-arms', GRANT, [note('all', REFRESH), consume]),
    caseOf('runner-steam-arms', GRANT, [note('steam', REFRESH), consume]),
    // A named non-Steam runner never arms and never unlocks (T-d61-03).
    caseOf('runner-gog-never-arms', GRANT, [
      note('gog', REFRESH),
      consume,
      note('gog', 'login-success'),
      consume
    ]),
    caseOf('runner-legendary-never-arms', GRANT, [
      note('legendary', REFRESH),
      consume
    ]),
    caseOf('runner-other-named-never-arm', GRANT, [
      note('nile', REFRESH),
      note('sideload', REFRESH),
      note('humble', REFRESH),
      consume
    ]),
    caseOf('runner-match-is-case-sensitive', GRANT, [
      note('Steam', REFRESH),
      note('ALL', REFRESH),
      consume
    ]),

    // A renderer-supplied origin outside the allowlist is `startup`, whatever it is.
    ...['__proto__', 'constructor', 'mount', 'push', ''].map((origin) =>
      caseOf(`origin-${origin === '' ? 'empty' : origin}-is-startup`, GRANT, [
        note('steam', origin),
        consume
      ])
    ),
    caseOf('origin-non-string-is-startup', GRANT, [
      note('steam', 42),
      note('steam', null),
      note('steam', {}),
      note('steam', ['action-icons-refresh-button']),
      note('steam', true),
      consume
    ]),
    caseOf('origin-proto-chain-names-are-startup', GRANT, [
      note('steam', 'toString'),
      note('steam', 'hasOwnProperty'),
      note('steam', 'valueOf'),
      note('steam', '__defineGetter__'),
      consume
    ]),

    // The one-shot grant.
    caseOf('consume-twice-grant-then-null', GRANT, [
      note('steam', REFRESH),
      consume,
      consume
    ]),
    caseOf('consume-with-nothing-armed-is-null', GRANT, [consume]),
    caseOf('grant-last-note-wins', GRANT, [
      note('steam', REFRESH),
      note('steam', 'login-success'),
      consume
    ]),
    caseOf('grant-survives-a-later-startup-note', GRANT, [
      note('steam', REFRESH),
      note('steam', 'mount'),
      consume
    ]),
    caseOf('reset-clears-grant-label-and-latch', GRANT, [
      note('steam', REFRESH),
      reset,
      consume
    ]),

    // The keyring latch: sticky once a deliberate trigger is noted.
    caseOf('boot-probe-unlocks-and-stays-unlocked', LATCH, [
      direct('boot-probe'),
      direct('startup'),
      consume
    ]),
    caseOf('second-deliberate-note-returns-false', LATCH, [
      direct('user-refresh'),
      direct('login')
    ]),
    caseOf('startup-note-never-unlocks', LATCH, [
      direct('startup'),
      direct('startup')
    ]),
    ...DELIBERATE.map((trigger) =>
      caseOf(`note-${trigger}-unlocks`, LATCH, [
        direct(trigger),
        direct(trigger)
      ])
    ),
    caseOf('latch-unlock-does-not-grant-logon', LATCH, [
      direct('boot-probe'),
      consume
    ]),
    caseOf('reset-relocks-latch', LATCH, [direct('login'), reset])
  ]
}

// ---------------------------------------------------------------------------------------------
// The runner
// ---------------------------------------------------------------------------------------------

/** The recorded call: an `undefined` argument is a flag, since JSON has no undefined. */
function inputOf(op: TriggerOp): unknown {
  if (op.op !== 'noteRefreshTrigger') return op
  return {
    op: op.op,
    ...(op.runner === undefined
      ? { runnerUndefined: true }
      : { runner: op.runner }),
    ...(op.origin === undefined
      ? { originUndefined: true }
      : { origin: op.origin })
  }
}

async function runCase(c: TriggerCase): Promise<GoldenCase> {
  return withSteamSvcOracleProfile((p) => {
    const trigger = createSteamAuthTrigger()
    const steps: GoldenStep[] = []
    for (const op of c.steps) {
      let returned: unknown = null
      switch (op.op) {
        case 'noteRefreshTrigger':
          trigger.noteRefreshTrigger(op.runner as never, op.origin as never)
          break
        case 'noteSteamAuthTrigger':
          returned = trigger.noteSteamAuthTrigger(op.trigger as never)
          break
        case 'consume':
          returned = trigger.consumeSteamRefreshLogonGrant()
          break
        case 'reset':
          trigger.resetSteamAuthTrigger()
          break
      }
      steps.push(
        recordStep(p, op.op, inputOf(op), {
          returned,
          label: trigger.currentTriggerLabel(),
          unlocked: trigger.isSteamAuthUnlocked()
        })
      )
    }
    return {
      family: FAMILY,
      case: c.id,
      tag: c.tag,
      platform: p.platform,
      seed: { config: null, metadata: null, files: {} },
      steps
    }
  })
}

/** The keys of `ORIGIN_TO_TRIGGER` in the source, read from the text (the map is not exported). */
function sourceOrigins(): string[] {
  const source = readFileSync(
    join(__dirname, '..', '..', 'storeManagers', 'steam', 'authTrigger.ts'),
    'utf8'
  )
  const start = source.indexOf('const ORIGIN_TO_TRIGGER')
  const end = source.indexOf('\n}\n', start)
  const block = source.slice(start, end)
  return block
    .split('\n')
    .filter((line) => !line.trim().startsWith('//'))
    .flatMap((line) => {
      const match = /^\s*'([^']+)':\s*'[^']+'/.exec(line)
      return match?.[1] ? [match[1]] : []
    })
}

// ---------------------------------------------------------------------------------------------
// The oracle
// ---------------------------------------------------------------------------------------------

describe('steam services oracle: trigger', () => {
  const cases = triggerCases()
  const retired = retiredCases(FAMILY, [], MODE)

  it.each(
    cases.filter((c) => !retired.has(c.id)).map((c) => [c.id, c] as const)
  )('%s', async (_id, c) => {
    const golden = await runCase(c)
    writeOrCompareGolden(FAMILY, c.id, golden, MODE)
  })

  it('lists every origin ORIGIN_TO_TRIGGER maps, so the oracle cannot miss a new one', () => {
    const scanned = sourceOrigins()
    expect(scanned.length).toBeGreaterThanOrEqual(MAPPED_ORIGINS.length)
    expect([...scanned].sort()).toEqual([...MAPPED_ORIGINS].sort())
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    const ids = cases.map((c) => c.id)
    syncManifest(FAMILY, ids, TRIGGER_FLOOR, MODE)
    assertManifest(FAMILY, ids, TRIGGER_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, TRIGGER_FLOOR)
  })
})
