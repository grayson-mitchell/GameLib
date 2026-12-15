/**
 * The sideload uninstall oracle (92.2-12, D-13, T-92.2-24): what `SideloadGame.uninstall` does with and without
 * `deleteFiles`, through the safety check, recorded as `golden/uninstall/<case>.json` in the `gamelib-sideload` fixtures.
 *
 * Every case drives the real `SideloadGame.uninstall` over the rig of `nileOracle/sideloadRig.ts` (a fake HOME profile, the
 * real `sideloadedStore`, no module mocked). The verdicts of `gamelib-safety` are Rust's, so each case SCRIPTS the two
 * safety channels (`safety_check_removal`, `safety_remove_tree`) with a typed reply labelled synthetic (D-05) and the golden
 * pins what the TypeScript does with it: the request it builds (`rust[].args[0]`: the folder target, `knownInstalls`,
 * `selfKey`, `protectedRoots`), the refusal notice it pushes, whether the library entry is touched, and the result. The
 * Rust crate takes the `knownInstalls` list as an input (the census is built in 92.2-21 and wired in 92.3), so every golden
 * that reaches the check records the list the TypeScript passed.
 *
 * Golden shape: the library oracle's (`library.oracle.test.ts`), `state` = `{ library, notified }` (the store's `games`
 * after, the notifications shown), `emits` = every frame sent to the renderer (`gameStatusUpdate`, `removalRefusedNotice`).
 *
 * `GAMELIB_WRITE_NILE_GOLDEN=1` writes the goldens and the manifest; the default compares.
 */
import { mkdirSync, symlinkSync } from 'fs'
import { join } from 'path'
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  withNileOracleProfile,
  writeOrCompareGolden,
  type NileOracleProfile,
  type OraclePlatform
} from 'backend/testUtils/nileOracle/harness'
import { nileGolden, settle } from 'backend/testUtils/nileOracle/scriptedRunner'
import {
  createSideloadCaseRig,
  sideloadEntry,
  SIDELOAD_APP,
  writeSideloadExecutable,
  type OtherStoreGame,
  type SideloadSpec
} from 'backend/testUtils/nileOracle/sideloadRig'
import type {
  SafetyReason,
  SafetyRequest,
  SafetyVerdict
} from 'common/types/safety'
import {
  RUST_INFO_RECENT_REMOVE,
  RUST_SAFETY_CHECK_REMOVAL,
  RUST_SAFETY_REMOVE_TREE,
  RUST_SHORTCUTS_REMOVE,
  RUST_SHORTCUTS_STEAM_REMOVE
} from 'common/types/sidecarTransport'

const FAMILY = 'uninstall'
const CRATE = 'gamelib-sideload' as const
/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const CASE_FLOOR = 30

const PLATFORMS: readonly OraclePlatform[] = ['darwin', 'linux', 'win32']

const VERDICT_NOTE =
  'synthetic: the verdict is gamelib-safety' +
  "'s (Rust); the case scripts the reply so what is pinned is the request and what the TypeScript does with it (D-05)"

/** One scripted reply of a safety channel. */
type Scripted =
  | {
      reply: SafetyVerdict
      reason?: SafetyReason
      otherKey?: string
      isLink?: boolean
      absent?: boolean
    }
  | 'rejects'
  | 'malformed'
  | 'wrong-overall'

/** What the remove channel answers. */
type Removal =
  | { outcome: 'removed' }
  | {
      outcome: 'refused' | 'failed'
      reason: SafetyReason
      verdict?: SafetyVerdict
    }
  | 'rejects'
  | 'malformed'
  | 'removed-but-not-yes'

interface UninstallCase {
  id: string
  platform: OraclePlatform
  /** `{ deleteFiles }` of the call. */
  deleteFiles: boolean
  spec?: SideloadSpec
  /** The replies of `safety_check_removal`, one per call in order (the last repeats). */
  checks?: Scripted[]
  remove?: Removal
  others?: (profile: NileOracleProfile) => OtherStoreGame[]
  throwingStore?: OtherStoreGame['runner']
  /** A real symlink at the game's folder, pointing outside the profile. */
  symlinkedFolder?: boolean
  /** Channels that reject with this text, by name. */
  rejecting?: string[]
  /** The executable folder is this path under the profile's home (default `Games/Oracle Game`). */
  folder?: string
  noExecutable?: boolean
  quirk?: string
}

const YES: Scripted = { reply: 'yes', reason: 'ok' }

const itemsFor = (req: SafetyRequest, scripted: Extract<Scripted, object>) => {
  const items = req.targets.map((target) => ({
    id: target.id,
    verdict: scripted.reply,
    reason:
      scripted.reason ??
      (scripted.reply === 'yes' ? 'ok' : 'folder-looks-shared'),
    ...(scripted.otherKey ? { otherKey: scripted.otherKey } : {}),
    isLink: scripted.isLink ?? false,
    absent: scripted.absent ?? false
  }))
  return { overall: scripted.reply, items }
}

const scriptedCheck = (req: SafetyRequest, scripted: Scripted): unknown => {
  if (scripted === 'rejects')
    throw new Error('synthetic: safety check rejected')
  if (scripted === 'malformed') return { not: 'a reply' }
  if (scripted === 'wrong-overall') {
    return {
      ...itemsFor(req, { reply: 'no', reason: 'folder-looks-shared' }),
      overall: 'yes'
    }
  }
  return itemsFor(req, scripted)
}

const scriptedRemove = (req: SafetyRequest, removal: Removal): unknown => {
  if (removal === 'rejects')
    throw new Error('synthetic: safety remove rejected')
  if (removal === 'malformed') return { not: 'a reply' }
  if (removal === 'removed-but-not-yes') {
    return {
      ...itemsFor(req, { reply: 'no', reason: 'folder-looks-shared' }),
      outcome: 'removed'
    }
  }
  if (removal.outcome === 'removed') {
    return { ...itemsFor(req, YES as never), outcome: 'removed' }
  }
  return {
    ...itemsFor(req, {
      reply:
        removal.verdict ?? (removal.outcome === 'failed' ? 'unknown' : 'no'),
      reason: removal.reason
    }),
    outcome: removal.outcome
  }
}

const GOG_OTHER = (profile: NileOracleProfile): OtherStoreGame[] => [
  {
    runner: 'gog',
    appName: 'g1',
    title: 'Other Game',
    installPath: join(profile.home, 'Games', 'Oracle Game', 'gog-game')
  }
]

const SIBLINGS = (profile: NileOracleProfile): OtherStoreGame[] => [
  {
    runner: 'gog',
    appName: 'g1',
    title: 'Other Game',
    installPath: join(profile.home, 'Games', 'Elsewhere', 'gog-game')
  },
  {
    runner: 'nile',
    appName: 'amzn1.adg.product.sibling',
    title: 'Amazon Sibling',
    installPath: join(profile.home, 'Games', 'Amazon Sibling')
  }
]

const everywhere = (
  variant: string,
  body: Omit<UninstallCase, 'id' | 'platform'>
): UninstallCase[] =>
  PLATFORMS.map((platform) => ({
    id: `${variant}--${platform}`,
    platform,
    ...body
  }))

const refused = (
  variant: string,
  platform: OraclePlatform,
  scripted: Scripted,
  more: Partial<UninstallCase> = {}
): UninstallCase => ({
  id: `uninstall-refused-${variant}--${platform}`,
  platform,
  deleteFiles: true,
  checks: [scripted],
  others: SIBLINGS,
  ...more
})

const CASES: UninstallCase[] = [
  // Keep the files: no safety call, the entry is dropped and the three bookkeeping calls go to Rust.
  ...everywhere('uninstall-keep-files', { deleteFiles: false }),
  // Delete the files: the folder goes through the check, then the delete, then the entry is dropped.
  ...everywhere('uninstall-delete-files', {
    deleteFiles: true,
    checks: [YES],
    remove: { outcome: 'removed' },
    others: SIBLINGS
  }),
  ...everywhere('uninstall-delete-files-no-siblings', {
    deleteFiles: true,
    checks: [YES],
    remove: { outcome: 'removed' }
  }),
  // A game with no executable: there is no folder to delete, so the files flag asks Rust nothing.
  {
    id: 'uninstall-delete-files-no-executable--darwin',
    platform: 'darwin',
    deleteFiles: true,
    noExecutable: true,
    spec: { platform: 'Browser', browserUrl: 'https://example.invalid/play' }
  },
  // The refusals: every reason the check can answer and every way it can fail.
  refused('check-rejects', 'darwin', 'rejects'),
  refused('check-malformed', 'linux', 'malformed'),
  refused('check-overall-disagrees', 'win32', 'wrong-overall'),
  refused('shared-folder', 'darwin', {
    reply: 'no',
    reason: 'folder-looks-shared'
  }),
  refused(
    'nested-known-install',
    'linux',
    { reply: 'no', reason: 'nested-known-install', otherKey: 'gog:g1' },
    { others: GOG_OTHER }
  ),
  refused('inside-known-install', 'win32', {
    reply: 'no',
    reason: 'inside-known-install',
    otherKey: 'nile:amzn1.adg.product.sibling'
  }),
  refused(
    'protected-root',
    'darwin',
    { reply: 'no', reason: 'is-protected-root' },
    {
      folder: 'Documents'
    }
  ),
  refused(
    'home-folder',
    'linux',
    { reply: 'no', reason: 'is-protected-root' },
    {
      folder: '.'
    }
  ),
  refused(
    'symlink-escape',
    'darwin',
    { reply: 'unknown', reason: 'canonicalize-failed', isLink: true },
    { symlinkedFolder: true }
  ),
  refused('not-absolute', 'linux', {
    reply: 'unknown',
    reason: 'not-absolute'
  }),
  refused('dot-segment', 'win32', { reply: 'no', reason: 'dot-segment' }),
  refused('nul-byte', 'darwin', { reply: 'no', reason: 'nul-byte' }),
  refused('known-installs-unreadable', 'linux', {
    reply: 'unknown',
    reason: 'known-installs-unreadable'
  }),
  // The census answers null when a store's list cannot be read: the request carries `knownInstalls: null`.
  {
    id: 'uninstall-census-null--darwin',
    platform: 'darwin',
    deleteFiles: true,
    throwingStore: 'gog',
    checks: [{ reply: 'unknown', reason: 'known-installs-unreadable' }]
  },
  {
    id: 'uninstall-census-null--linux',
    platform: 'linux',
    deleteFiles: true,
    throwingStore: 'steam',
    checks: [{ reply: 'unknown', reason: 'known-installs-unreadable' }]
  },
  // The verdict changes between the two Rust calls: a refusal, not a failure; nothing was deleted.
  {
    id: 'uninstall-second-check-refuses--linux',
    platform: 'linux',
    deleteFiles: true,
    others: SIBLINGS,
    checks: [YES, { reply: 'no', reason: 'folder-looks-shared' }]
  },
  {
    id: 'uninstall-second-check-nested--darwin',
    platform: 'darwin',
    deleteFiles: true,
    others: GOG_OTHER,
    checks: [
      YES,
      { reply: 'no', reason: 'nested-known-install', otherKey: 'gog:g1' }
    ]
  },
  // The delete ran or its effect is unconfirmed: the entry is kept.
  {
    id: 'uninstall-remove-rejects--darwin',
    platform: 'darwin',
    deleteFiles: true,
    checks: [YES],
    remove: 'rejects'
  },
  {
    id: 'uninstall-remove-failed--linux',
    platform: 'linux',
    deleteFiles: true,
    checks: [YES],
    remove: { outcome: 'failed', reason: 'delete-failed' }
  },
  {
    id: 'uninstall-remove-malformed--win32',
    platform: 'win32',
    deleteFiles: true,
    checks: [YES],
    remove: 'malformed'
  },
  {
    id: 'uninstall-remove-outcome-disagrees--linux',
    platform: 'linux',
    deleteFiles: true,
    checks: [YES],
    remove: 'removed-but-not-yes'
  },
  // The bookkeeping that follows a good uninstall never turns it into a failure.
  {
    id: 'uninstall-shortcuts-reject--linux',
    platform: 'linux',
    deleteFiles: false,
    rejecting: [
      RUST_SHORTCUTS_REMOVE,
      RUST_SHORTCUTS_STEAM_REMOVE,
      RUST_INFO_RECENT_REMOVE
    ]
  },
  {
    id: 'uninstall-shortcuts-remove-rejects--darwin',
    platform: 'darwin',
    deleteFiles: false,
    rejecting: [RUST_SHORTCUTS_REMOVE]
  },
  {
    id: 'uninstall-recent-remove-rejects--win32',
    platform: 'win32',
    deleteFiles: false,
    rejecting: [RUST_INFO_RECENT_REMOVE]
  },
  {
    id: 'uninstall-steam-remove-rejects--linux',
    platform: 'linux',
    deleteFiles: false,
    rejecting: [RUST_SHORTCUTS_STEAM_REMOVE]
  }
]

const caseIds = CASES.map((c) => c.id)

describe('golden/uninstall', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    await withNileOracleProfile(
      async (profile) => {
        const spec: SideloadSpec = {
          platform:
            c.platform === 'darwin'
              ? 'Mac'
              : c.platform === 'linux'
                ? 'linux'
                : 'Windows',
          executable: join(
            c.folder ?? 'Games/Oracle Game',
            c.platform === 'win32' ? 'game.exe' : 'game'
          ),
          mode: 0o755,
          ...c.spec
        }
        const { entry, executable } = sideloadEntry(profile, spec)
        if (c.noExecutable) delete entry.install.executable
        if (executable !== undefined && !c.noExecutable) {
          if (c.symlinkedFolder) {
            const outside = join(profile.home, 'Elsewhere', 'real-folder')
            mkdirSync(outside, { recursive: true })
            mkdirSync(join(profile.home, 'Games'), { recursive: true })
            symlinkSync(outside, join(profile.home, 'Games', 'Oracle Game'))
          } else {
            writeSideloadExecutable(executable, spec)
          }
        }
        const checks = c.checks ?? []
        let checkCall = 0
        const rejecting = new Set(c.rejecting ?? [])
        const answer = (channel: string, value: unknown) => () => {
          if (rejecting.has(channel)) {
            throw new Error(`synthetic: ${channel} rejected`)
          }
          return value
        }
        const rig = await createSideloadCaseRig(profile, {
          library: [entry],
          others: c.others?.(profile),
          throwingStore: c.throwingStore,
          channels: {
            [RUST_SAFETY_CHECK_REMOVAL]: (args) => {
              const script = checks[Math.min(checkCall, checks.length - 1)]
              checkCall += 1
              if (!script) throw new Error('unscripted safety check')
              return scriptedCheck((args as [SafetyRequest])[0], script)
            },
            [RUST_SAFETY_REMOVE_TREE]: (args) => {
              if (!c.remove) throw new Error('unscripted safety remove')
              return scriptedRemove((args as [SafetyRequest])[0], c.remove)
            },
            [RUST_INFO_RECENT_REMOVE]: answer(RUST_INFO_RECENT_REMOVE, null),
            [RUST_SHORTCUTS_REMOVE]: answer(RUST_SHORTCUTS_REMOVE, {
              removed: [],
              refused: false,
              existsAfter: false
            }),
            [RUST_SHORTCUTS_STEAM_REMOVE]: answer(
              RUST_SHORTCUTS_STEAM_REMOVE,
              null
            )
          }
        })
        try {
          const result = await settle(() =>
            rig.manager.getGame(SIDELOAD_APP).uninstall({
              shouldRemovePrefix: false,
              deleteFiles: c.deleteFiles
            })
          )
          await rig.settle()
          const observed = rig.observed() as {
            notified: unknown[]
            logs: Array<{ level: string; prefix: string | null; text: string }>
          }
          writeOrCompareGolden(
            FAMILY,
            c.id,
            nileGolden(
              profile,
              rig.caseRig,
              {
                family: FAMILY,
                caseId: c.id,
                entry: 'SideloadGame.uninstall',
                input: {
                  appName: SIDELOAD_APP,
                  args: {
                    shouldRemovePrefix: false,
                    deleteFiles: c.deleteFiles
                  },
                  library: [entry],
                  others: c.others?.(profile) ?? [],
                  ...(c.throwingStore
                    ? { throwingStore: c.throwingStore }
                    : {}),
                  ...(c.symlinkedFolder ? { symlinkedFolder: true } : {}),
                  ...(c.rejecting ? { rejecting: c.rejecting } : {}),
                  safety: {
                    checks,
                    ...(c.remove ? { remove: c.remove } : {})
                  },
                  replyNote: VERDICT_NOTE,
                  ...(c.quirk ? { quirk: c.quirk } : {})
                }
              },
              result,
              {
                emits: true,
                state: { library: rig.library(), notified: observed.notified },
                log: observed.logs.map(
                  (l) =>
                    `${l.level.toUpperCase()} ${l.prefix ?? '-'}: ${l.text}`
                )
              }
            ),
            { crate: CRATE }
          )
        } finally {
          rig.restore()
        }
      },
      { platform: c.platform }
    )
  })

  it('records the manifest and holds one golden per case', () => {
    syncManifest(FAMILY, caseIds, CASE_FLOOR, {}, { crate: CRATE })
    assertManifest(FAMILY, caseIds, CASE_FLOOR, { crate: CRATE })
  })

  it('an empty case list fails the floor guard', () => {
    expectEmptyCasesToFail(FAMILY, CASE_FLOOR)
  })
})
