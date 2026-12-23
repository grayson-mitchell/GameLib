/**
 * Quick task `261001-p0s` (closes
 * `.planning/todos/pending/2026-10-01-keyring-rpc-arms-are-success-silent-and-eprintln-based.md`):
 * pins that every keyring diagnostic goes through `shell_log()` or `shell_log_detail()` rather than
 * a bare `eprintln!`, and that each read, write and delete carries a success-path line naming a
 * closed-set `outcome=` token.
 *
 * Phase 98.5 deleted the `keyring_get`, `keyring_set` and `keyring_delete` rustInvoke arms with the
 * sidecar. Their diagnostics live on in the shared core `info_secrets.rs` runs for the info and
 * Humble secrets (`keyring_read_account`, `keyring_write_account`, `keyring_delete_account`), so the
 * pins read those three bodies and the surviving `rpc_keyring_available` handler.
 *
 * Modeled directly on `shellDiagPersistence.test.ts`'s structure (same self-test, same
 * comment-stripping discipline, same counted-not-`toContain`-ed assertions) — this project's CI
 * runs no cargo step at all, so this file is the part that actually runs on every push.
 *
 * `rpc_keyring_available` gets the `shell_log()` routing but NEVER a success-token emission,
 * because its probe account is never a real slot-scoped outcome worth a `KeyringOutcome` token.
 * That asymmetry is pinned below (its sub-slice must carry zero `keyring_outcome_message(` calls).
 *
 * LOCKED, never re-openable here: nothing in this file, and nothing it pins in the shell, may log
 * a secret or a Keychain-retrieved value. The channel, the allowlisted account, and a closed-set
 * `outcome=` token are the only things a keyring diagnostic line may carry.
 *
 * COMMENT-STRIPPED for every assertion below, same reasoning as the sibling gate: the doc
 * comments on these functions quote the exact shapes this gate matches, so an unfiltered
 * match would pass on explanatory prose alone even if the real call sites were reverted.
 */
import {
  readHandlerBody,
  readTauriShellProductionSource,
  readTopLevelFnBody
} from '../testUtils/tauriShellSource'
import { stripSourceComments } from '../../src/common/testUtils/stripSourceComments'

function loadMainRsRaw(): string {
  return readTauriShellProductionSource()
}

/** Comment-stripped main.rs, via the shared stripper — never a hand-rolled pass. */
function loadMainRsCode(source?: string): string {
  return stripSourceComments(source ?? loadMainRsRaw())
}

/** The shared core `info_secrets.rs` runs for every keyring read, write and delete. */
const KEYRING_CORE_FNS = [
  'keyring_read_account',
  'keyring_write_account',
  'keyring_delete_account'
] as const

/**
 * The concatenation of the three core bodies and the `rpc_keyring_available` body, read from the
 * comment-stripped source. `readTopLevelFnBody` throws on a missing, duplicated or empty body, so a
 * region built from a name that moved cannot silently slice the wrong span.
 */
function extractKeyringArmRegion(code: string): string {
  return [
    ...KEYRING_CORE_FNS.map((name) => readTopLevelFnBody(code, name)),
    readHandlerBody(code, 'keyring_available')
  ].join('\n')
}

function extractKeyringAvailableBody(code: string): string {
  return readHandlerBody(code, 'keyring_available', 10)
}

describe('comment-stripping is real for this gate (self-test)', () => {
  // A doc-comment phrase on `keyring_read_account`, present ONLY inside that comment, never in code.
  const PHRASE = "the signed binary's ACL sees the same items"

  test('the rationale phrase is present in RAW source but absent after stripping', () => {
    // Presence precondition FIRST — see shellDiagPersistence.test.ts's identical reasoning.
    expect(loadMainRsRaw()).toContain(PHRASE)
    expect(loadMainRsCode()).not.toContain(PHRASE)
  })
})

describe('keyring region: zero bare eprintln!, 11 shell_log(, 5 keyring_outcome_message(', () => {
  test('no bare eprintln! remains in the keyring arm region', () => {
    const region = extractKeyringArmRegion(loadMainRsCode())

    const occurrences = region.match(/eprintln!/g)
    expect(occurrences).toBeNull()
  })

  test('shell_log( and shell_log_detail( occur exactly 11 times together — COUNTED, not toContain-ed', () => {
    const region = extractKeyringArmRegion(loadMainRsCode())

    // WR-02 / 84-17: failure lines go through `shell_log_detail(`, which keeps the error text on
    // stderr. Six plain lines (five outcomes and the probe warning), five with a detail.
    expect(region.match(/shell_log(?:_detail)?\(/g)).toHaveLength(11)
    expect(region.match(/shell_log\(/g)).toHaveLength(6)
    expect(region.match(/shell_log_detail\(/g)).toHaveLength(5)
  })

  test('keyring_outcome_message( occurs exactly 5 times — COUNTED, not toContain-ed', () => {
    const region = extractKeyringArmRegion(loadMainRsCode())

    const occurrences = region.match(/keyring_outcome_message\(/g)
    expect(occurrences).toHaveLength(5)
  })

  test('all four bodies are present in the region, each with a diagnostic', () => {
    const code = loadMainRsCode()
    for (const name of KEYRING_CORE_FNS) {
      expect(readTopLevelFnBody(code, name)).toMatch(/shell_log(?:_detail)?\(/)
    }
    expect(extractKeyringAvailableBody(code)).toMatch(/shell_log(?:_detail)?\(/)
  })
})

describe('keyring_available gets conversion only — never a success-token emission', () => {
  test('the keyring_available sub-slice carries zero keyring_outcome_message( calls', () => {
    const availableSubSlice = extractKeyringAvailableBody(loadMainRsCode())
    const occurrences = availableSubSlice.match(/keyring_outcome_message\(/g)
    expect(occurrences).toBeNull()
  })

  test('the keyring_available sub-slice still routes through shell_log at least once', () => {
    // Non-vacuity control for the assertion above: a sub-slice extraction bug that silently
    // returned an empty string would also report zero keyring_outcome_message( calls, for the
    // wrong reason entirely.
    const availableSubSlice = extractKeyringAvailableBody(loadMainRsCode())

    const occurrences = availableSubSlice.match(/shell_log\(/g)
    expect(occurrences).not.toBeNull()
    expect(occurrences!.length).toBeGreaterThan(0)
  })
})

describe('byte-stability of the shared failure/warning message literals', () => {
  test('the "keyring {channel}" literal prefix occurs exactly 6 times', () => {
    const region = extractKeyringArmRegion(loadMainRsCode())

    const occurrences = region.match(/keyring \{channel\}/g)
    expect(occurrences).toHaveLength(6)
  })

  test('the failure and warning message literals are exactly these', () => {
    const region = extractKeyringArmRegion(loadMainRsCode())

    // WR-02 / 84-17: a failure line carries a category (`kind`: the keyring::Error variant, or the
    // class of the classified `keyring:<class>:...` string, `timeout` among them), never the error
    // text. The error text is the stderr-only detail of `shell_log_detail`.
    expect(
      region.match(
        /keyring \{channel\} account=\{account\} failed \(\{kind\}\)/g
      )
    ).toHaveLength(3)
    expect(
      region.match(/keyring \{channel\} failed \(\{kind\}\)/g)
    ).toHaveLength(2)
    expect(region).not.toMatch(/failed: \{e/)
    // the keyring_available WARNING message (1x)
    expect(
      region.match(/keyring \{channel\}: WARNING -- a value exists/g)
    ).toHaveLength(1)
  })
})

describe('double-prefix guard: no shell_log call in the keyring region passes a literal beginning with [shell] ', () => {
  const DOUBLE_PREFIX_RE =
    /shell_log(?:_detail)?\(\s*(?:&format!\(\s*)?"\[shell\]/

  test('the guard passes against the real keyring arm region', () => {
    const region = extractKeyringArmRegion(loadMainRsCode())

    expect(region).not.toMatch(DOUBLE_PREFIX_RE)
  })

  test('the guard is non-vacuous: a synthetic positive control DOES match', () => {
    expect('shell_log(&format!("[shell] doubled"))').toMatch(DOUBLE_PREFIX_RE)
    expect('shell_log_detail(&format!("[shell] doubled"), &e)').toMatch(
      DOUBLE_PREFIX_RE
    )
  })
})

describe('leak-shape guard: no shell_log call carries a secret-bearing identifier', () => {
  // Scans each shell_log( call site's own argument list (up to its balancing close paren) for
  // the two identifiers that denote a real secret/value payload in this file: `secret` (the
  // caller-supplied plaintext in keyring_set) and `get_password` (the raw Keychain read call).
  // A call site carrying either would mean a secret-shaped value reached a log line.
  function shellDiagArgSlices(region: string): string[] {
    const slices: string[] = []
    const callRe = /shell_log(?:_detail)?\(/g
    let match: RegExpExecArray | null
    while ((match = callRe.exec(region)) !== null) {
      const openIdx = match.index + match[0].length - 1
      let depth = 1
      let i = openIdx + 1
      while (i < region.length && depth > 0) {
        if (region[i] === '(') depth++
        if (region[i] === ')') depth--
        i++
      }
      slices.push(region.slice(openIdx + 1, i - 1))
    }
    return slices
  }

  test('every shell_log( call site in the keyring region is free of `secret` and `get_password`', () => {
    const region = extractKeyringArmRegion(loadMainRsCode())
    const slices = shellDiagArgSlices(region)

    // Non-vacuity precondition: there really are 11 call sites to scan (plain and detail),
    // matching the count pinned above, so an extraction bug that silently returned zero slices is caught here
    // rather than passing the forbidden-identifier check for the wrong reason.
    expect(slices).toHaveLength(11)

    for (const slice of slices) {
      expect(slice).not.toMatch(/\bsecret\b/)
      expect(slice).not.toMatch(/\bget_password\b/)
    }
  })

  test('non-vacuity control: the scanner DOES flag a synthetic call site carrying `secret`', () => {
    const synthetic =
      'shell_log(&format!("keyring {channel} leaked: {secret}"));'
    const slices = shellDiagArgSlices(synthetic)

    expect(slices).toHaveLength(1)
    expect(slices[0]).toMatch(/\bsecret\b/)
  })

  test('non-vacuity control: the scanner DOES flag a shell_log_detail call site carrying `secret`', () => {
    const synthetic =
      'shell_log_detail(&format!("keyring {channel} failed ({kind})"), &secret);'
    const slices = shellDiagArgSlices(synthetic)

    expect(slices).toHaveLength(1)
    expect(slices[0]).toMatch(/\bsecret\b/)
  })
})

describe("KeyringOutcome and its two pure helpers' contracts", () => {
  test('the KeyringOutcome enum carries exactly the four closed variants', () => {
    const code = loadMainRsCode()

    expect(code).toMatch(
      /enum KeyringOutcome\s*\{\s*Found,\s*Absent,\s*Stored,\s*Deleted,\s*\}/
    )
  })

  test('keyring_outcome_message signature is pinned', () => {
    const code = loadMainRsCode()

    expect(code).toMatch(
      /fn keyring_outcome_message\(\s*channel: &str,\s*account: &'static str,\s*outcome: KeyringOutcome,\s*\) -> String/
    )
  })

  test("each outcome's token literal is pinned", () => {
    const code = loadMainRsCode()

    expect(code).toContain('KeyringOutcome::Found => "found"')
    expect(code).toContain('KeyringOutcome::Absent => "absent"')
    expect(code).toContain('KeyringOutcome::Stored => "stored"')
    expect(code).toContain('KeyringOutcome::Deleted => "deleted"')
  })
})

describe('RED-proof: this gate fails against pre-Task-1 source', () => {
  test('the pre-Task-1 keyring_get arm (bare eprintln!, no outcome helpers) fails every count assertion', () => {
    // A hand-reconstructed slice of the pre-Task-1 `keyring_get` arm, byte-identical to the form
    // the originating todo measured (`src-tauri/src/main.rs:6471-6488` at `5485e0200`) — not a
    // live git-stash round-trip, since this file did not exist before Task 1 to stash against.
    const preTask1Region = `
        RustInvokeChannel::KeyringGet => {
            let account = keyring_account(keyring_slot_arg(args, 0))?;
            let result = bounded_keyring_read(KEYRING_READ_TIMEOUT, move || {
                let outcome =
                    Entry::new(KEYRING_SERVICE, account).and_then(|entry| entry.get_password());
                keyring_get_result(outcome)
            });
            if let Err(ref e) = result {
                if e == "keyring:timeout" {
                    eprintln!(
                        "[shell] keyring {channel} timed out after {KEYRING_READ_TIMEOUT:?} (worker thread abandoned, not cancelled -- see KEYRING_READ_TIMEOUT's doc comment)"
                    );
                } else {
                    eprintln!("[shell] keyring {channel} failed: {e}");
                }
            }
            result
        }
        RustInvokeChannel::DialogOpen => {`

    const eprintlnOccurrences = preTask1Region.match(/eprintln!/g)
    const shellDiagOccurrences = preTask1Region.match(/shell_log\(/g)
    const outcomeMessageOccurrences = preTask1Region.match(
      /keyring_outcome_message\(/g
    )

    expect(eprintlnOccurrences).not.toBeNull()
    expect(eprintlnOccurrences!.length).toBe(2)
    expect(shellDiagOccurrences).toBeNull()
    expect(outcomeMessageOccurrences).toBeNull()

    // Explicitly: none of these match what the live gates above require (0 / 11 / 5).
    expect(eprintlnOccurrences!.length).not.toBe(0)
    expect(shellDiagOccurrences?.length ?? 0).not.toBe(11)
    expect(outcomeMessageOccurrences?.length ?? 0).not.toBe(5)
  })
})
