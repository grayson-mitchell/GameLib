/**
 * Quick task 260907-juv -- wiring gates for the two-layer helper-process-orphan fix
 * (`.planning/todos/pending/2026-09-01-helper-processes-orphan-on-app-quit-...md`).
 *
 * This file is the ONLY thing that gates Layer B (the Rust process-group spawn + group
 * reap in `src-tauri/src/main.rs`) in CI: this repo's CI runs no `cargo` step, so a
 * `#[cfg(test)]` Rust test would never gate anything here. Every assertion below runs
 * against COMMENT-STRIPPED source -- an unfiltered grep/`toContain` would be satisfied by
 * the very prose that documents the fix (main.rs's own doc comments quote these exact
 * tokens), which is precisely the vacuous-gate shape `tauriShellSource.test.ts` was built
 * to avoid. This file follows that same two-stage strip convention
 * (`stripSourceComments` first, THEN a local trailing-`//`/`stripTrailingLineComment(Ts)`
 * pass) and copies its `extractBracedBlock` brace-matcher, but is authored as a new
 * sibling rather than appended to that 2600+ line file.
 *
 * Also carries a raw-source (unstripped) gate: the target of that one assertion IS a
 * comment, so stripping it away would make the assertion trivially vacuous instead.
 *
 * Hazard respected throughout: `stripSourceComments` eats a leading `*` Rust deref line
 * (project memory `strip-source-comments-eats-rust-deref-lines`) -- no assertion target
 * line below begins with `*`.
 */
import { readTauriShellProductionSource } from 'backend/testUtils/tauriShellSource'
import { readFileSync, readdirSync } from 'node:fs'
import { join } from 'node:path'

import {
  stripSourceComments,
  stripTrailingLineComment,
  stripTrailingLineCommentTs
} from '../testUtils/stripSourceComments'

const CARGO_TOML_PATH = join(
  __dirname,
  '..',
  '..',
  '..',
  'src-tauri',
  'Cargo.toml'
)

const COMET_RS_PATH = join(
  __dirname,
  '..',
  '..',
  '..',
  'src-tauri',
  'crates',
  'gamelib-gog',
  'src',
  'launch',
  'comet.rs'
)

const BACKEND_SRC_DIR = join(__dirname, '..')

const KILL_TREE_RS_PATH = join(
  __dirname,
  '..',
  '..',
  '..',
  'src-tauri',
  'crates',
  'gamelib-proc',
  'src',
  'kill_tree.rs'
)

/** Mirrors `tauriShellSource.test.ts`'s `loadMainRsCode` two-stage strip verbatim. */
function loadMainRsCode(): string {
  const raw = readTauriShellProductionSource()
  return stripSourceComments(raw)
    .split('\n')
    .filter((line) => !line.trim().startsWith('//'))
    .map(stripTrailingLineComment)
    .join('\n')
}

/**
 * gamelib-proc's `kill_tree.rs` cut at its indented `#[cfg(test)]` module (the tests there spawn
 * `/bin/sh` and quote the very tokens under assertion; `stripRustTestModules` only sees column-0
 * modules, and this one sits inside `mod unix`), then comment-stripped by the same two-stage
 * convention as `loadMainRsCode`.
 */
function loadKillTreeRsCode(): string {
  let raw = readFileSync(KILL_TREE_RS_PATH, 'utf-8').replace(/\r\n/g, '\n')
  // Drop every `#[cfg(test)]` module, wherever it sits: kill_tree.rs has nested
  // test modules ahead of `terminate_group` (88.2-27), so cutting at the first one
  // would lose production code.
  let removed = 0
  for (;;) {
    const attr = raw.indexOf('#[cfg(test)]')
    if (attr === -1) break
    const open = raw.indexOf('{', attr)
    expect(open).toBeGreaterThan(-1)
    let depth = 0
    let end = open
    for (; end < raw.length; end++) {
      if (raw[end] === '{') depth++
      else if (raw[end] === '}' && --depth === 0) break
    }
    raw = raw.slice(0, attr) + raw.slice(end + 1)
    removed++
  }
  expect(removed).toBeGreaterThan(0)
  return stripSourceComments(raw)
    .split('\n')
    .filter((line) => !line.trim().startsWith('//'))
    .map(stripTrailingLineComment)
    .join('\n')
}

/**
 * gamelib-gog's `launch/comet.rs` (the comet spawn site since 92.1-16 deleted `gog/games.ts`), cut at its
 * `#[cfg(test)]` module (the tests there plant token literals) and comment-stripped by the same two-stage convention.
 */
function loadCometRsCode(): string {
  const raw = readFileSync(COMET_RS_PATH, 'utf-8').replace(/\r\n/g, '\n')
  const cut = raw.indexOf('#[cfg(test)]')
  expect(cut).toBeGreaterThan(-1)
  return stripSourceComments(raw.slice(0, cut))
    .split('\n')
    .filter((line) => !line.trim().startsWith('//'))
    .map(stripTrailingLineComment)
    .join('\n')
}

/**
 * Extracts a braced block starting at the first `{` found after `openMarker`, tracking
 * brace depth so a nested block does not terminate the match early. Copied from
 * `tauriShellSource.test.ts:1086` (the project's established convention for this shape) --
 * intentionally not imported from there, since that file is a describe-scoped local
 * helper, not an exported util.
 */
function extractBracedBlock(code: string, openMarker: string): string {
  const markerIdx = code.indexOf(openMarker)
  expect(markerIdx).toBeGreaterThan(-1)
  const braceStart = code.indexOf('{', markerIdx)
  expect(braceStart).toBeGreaterThan(-1)
  let depth = 0
  let i = braceStart
  for (; i < code.length; i++) {
    if (code[i] === '{') depth++
    else if (code[i] === '}') {
      depth--
      if (depth === 0) break
    }
  }
  expect(depth).toBe(0)
  return code.slice(markerIdx, i + 1)
}

function listTsFilesRecursive(dir: string): string[] {
  const entries = readdirSync(dir, { withFileTypes: true })
  const files: string[] = []
  for (const entry of entries) {
    if (entry.name === 'node_modules') continue
    const fullPath = join(dir, entry.name)
    if (entry.isDirectory()) {
      files.push(...listTsFilesRecursive(fullPath))
    } else if (entry.isFile() && entry.name.endsWith('.ts')) {
      files.push(fullPath)
    }
  }
  return files
}

describe('Layer B -- Rust process-group spawn + group reap (quick 260907-juv)', () => {
  test('C1: configure_sidecar_process_group is defined in main.rs', () => {
    const code = loadMainRsCode()
    expect(code).toContain('fn configure_sidecar_process_group')
  })

  test('C2: BOTH sidecar spawn sites call configure_sidecar_process_group (parity)', () => {
    const code = loadMainRsCode()
    const devBody = extractBracedBlock(code, 'fn spawn_sidecar_dev(')
    const packagedBody = extractBracedBlock(code, 'fn spawn_sidecar_packaged(')
    expect(devBody).toContain('configure_sidecar_process_group(')
    expect(packagedBody).toContain('configure_sidecar_process_group(')
  })

  test('C3: the known .spawn() call-site count is pinned -- a THIRD SIDECAR spawn site must extend C2, not bump this number', () => {
    const code = loadMainRsCode()
    const matches = code.match(/\.spawn\(\)/g) ?? []
    // Measured at HEAD (32324f6ec): 3 occurrences --
    //   1. spawn_sidecar_dev's Command::new(&node)....spawn()
    //   2. spawn_sidecar_packaged's std_command....spawn()
    //   3. linux_wake_lock::acquire's Command::new("systemd-inhibit")....spawn(),
    //      #[cfg(target_os = "linux")] -- an UNRELATED wake-lock helper, not a
    //      descendant of the sidecar's process tree and not in scope for this fix.
    // If this count changes, the new occurrence must be triaged: if it is a THIRD
    // SIDECAR spawn site, C2 must be extended to assert parity on it too -- do not
    // just bump this number to make the test pass again.
    expect(matches.length).toBe(3)
  })

  test('C4: shutdown_child skips a reaped tree and delegates the group stop to gamelib-proc terminate_group', () => {
    const code = loadMainRsCode()
    const body = extractBracedBlock(code, 'fn shutdown_child(')
    // Phase 83: the SIGTERM -> try_wait -> SIGKILL -> wait sequence moved into gamelib-proc
    // (C4b pins it there); the shell keeps the tree_reaped guard and the delegation.
    expect(body).toContain('tree_reaped.load(')
    expect(body).toContain('terminate_group(')
    expect(body.indexOf('tree_reaped.load(')).toBeLessThan(
      body.indexOf('terminate_group(')
    )
    // The group's leader pid is the pgid, and the leader is handed over unreaped.
    expect(body).toContain('child.id() as i32')
    expect(body).toMatch(/terminate_group\(\s*pgid,\s*&mut child,\s*grace\s*\)/)
    // No inline signalling left behind to drift from the shared implementation.
    expect(body).not.toContain('libc::kill(')
    expect(body).toContain('child.wait()')
  })

  test('C4b: gamelib-proc terminate_group is SIGTERM to the negated pgid -> bounded try_wait -> SIGKILL -> wait()', () => {
    const code = loadKillTreeRsCode()
    const term = extractBracedBlock(code, 'pub fn terminate_group(')
    const sigterm = term.indexOf('libc::SIGTERM')
    const poll = term.indexOf('try_wait()')
    const sigkill = term.indexOf('kill_process_group(pgid)')
    const reap = term.indexOf('child.wait()')
    for (const at of [sigterm, poll, sigkill, reap]) {
      expect(at).toBeGreaterThan(-1)
    }
    expect(sigterm).toBeLessThan(poll)
    expect(poll).toBeLessThan(sigkill)
    expect(sigkill).toBeLessThan(reap)
    // The signal itself: a negated pgid (the whole group, never one pid) with the 1-or-less
    // refusal that keeps kill(-1) and kill(0) out of reach.
    const signal = extractBracedBlock(code, 'fn signal_group(')
    expect(signal).toMatch(/libc::kill\(\s*-pgid/)
    expect(signal).toContain('pgid <= 1')
    // The SIGKILL half goes through the same negated-pgid signal.
    const kill = extractBracedBlock(code, 'pub fn kill_process_group(')
    expect(kill).toContain('signal_group(pgid, libc::SIGKILL)')
  })

  test('C5: the Windows arm still calls child.kill() (Layer B degrades, never regresses)', () => {
    const code = loadMainRsCode()
    const body = extractBracedBlock(code, 'fn shutdown_child(')
    expect(body).toContain('#[cfg(not(unix))]')
    const nonUnixArm = body.slice(body.indexOf('#[cfg(not(unix))]'))
    expect(nonUnixArm).toContain('child.kill()')
  })

  test('C6: libc is declared as a unix-only direct dependency in Cargo.toml', () => {
    const raw = readFileSync(CARGO_TOML_PATH, 'utf-8')
    const unixSectionMatch = raw.match(
      /\[target\.'cfg\(unix\)'\.dependencies\]([\s\S]*?)(\n\[|$)/
    )
    expect(unixSectionMatch).not.toBeNull()
    expect(unixSectionMatch?.[1] ?? '').toMatch(/libc\s*=/)
  })
})

describe('Layer A -- comet registration on the process runner teardown registry (quick 260907-juv)', () => {
  test("C7: the comet spawn site (gamelib-gog's launch/comet.rs) holds a gog-comet shutdown Registrant and spawns a Helper, so quit teardown reaches it", () => {
    // 92.1-16 moved comet's spawn into Rust: the `gog-comet` id is the abort-table key and the shutdown registrant's name,
    // and quit's one budget drains the registrant. quick 261110-vdk: comet is in token mode because `--from-heroic`
    // hard-codes Heroic's config dir.
    const code = loadCometRsCode()
    expect(code).toMatch(/COMET_ABORT_ID:\s*&str\s*=\s*"gog-comet"/)
    const idx = code.indexOf('"--access-token"')
    expect(idx).toBeGreaterThan(-1)
    expect(code).toMatch(/spawn_class:\s*SpawnClassArg::Helper/)
    expect(code).toMatch(/shutdown\(\)\s*\.register\(COMET_ABORT_ID\)/)
    expect(code).not.toContain('registerLongLivedChild(')
    expect(code).not.toContain('"--from-heroic"')
  })
})

describe('Quit handler reads and ends the Rust running-game registry (88.2-19, D-27)', () => {
  test('bootstrap binds isGameRunning to gamesRunning and killTrackedRust to trackedKillAll in the quit handler deps', () => {
    const raw = readFileSync(
      join(__dirname, '..', 'sidecar', 'bootstrap.ts'),
      'utf-8'
    )
    const code = stripSourceComments(raw)
      .split('\n')
      .filter((line) => !line.trim().startsWith('//'))
      .map(stripTrailingLineCommentTs)
      .join('\n')
    const deps = extractBracedBlock(code, 'createQuitHandler(')
    expect(deps).toMatch(/isGameRunning:\s*\(\)\s*=>\s*gamesRunning\(/)
    expect(deps).toMatch(/killTrackedRust:\s*\(\)\s*=>\s*trackedKillAll\(/)
  })

  test('bootstrap binds isBridgeHosting to steambridgeHelperHosting narrowed by parseHelperHostingReply, never the TS registry (96-17, SC3)', () => {
    const raw = readFileSync(
      join(__dirname, '..', 'sidecar', 'bootstrap.ts'),
      'utf-8'
    )
    const code = stripSourceComments(raw)
      .split('\n')
      .filter((line) => !line.trim().startsWith('//'))
      .map(stripTrailingLineCommentTs)
      .join('\n')
    const deps = extractBracedBlock(code, 'createQuitHandler(')
    expect(deps).toMatch(
      /isBridgeHosting:\s*\(\)\s*=>\s*steambridgeHelperHosting\(/
    )
    expect(deps).toContain('parseHelperHostingReply')
    expect(deps).not.toContain('hasLive')
  })

  test('bootstrap binds logError to the backend logger and the handler logs a failed kill through it (88.2-30, WR-08)', () => {
    const strip = (relative: string) =>
      stripSourceComments(
        readFileSync(join(__dirname, '..', relative), 'utf-8')
      )
        .split('\n')
        .filter((line) => !line.trim().startsWith('//'))
        .map(stripTrailingLineCommentTs)
        .join('\n')
    const deps = extractBracedBlock(
      strip('sidecar/bootstrap.ts'),
      'createQuitHandler('
    )
    expect(deps).toMatch(
      /logError:\s*\(message\)\s*=>\s*logError\(message,\s*LogPrefix\.Backend\)/
    )
    expect(strip('quitHandler.ts')).toMatch(/deps\.logError\(/)
  })

  test('bootstrap binds runningGames to gamesList and gameTitle to the library managers (quick 261204-l6w)', () => {
    const raw = readFileSync(
      join(__dirname, '..', 'sidecar', 'bootstrap.ts'),
      'utf-8'
    )
    const code = stripSourceComments(raw)
      .split('\n')
      .filter((line) => !line.trim().startsWith('//'))
      .map(stripTrailingLineCommentTs)
      .join('\n')
    const deps = extractBracedBlock(code, 'createQuitHandler(')
    expect(deps).toMatch(/runningGames:\s*\(\)\s*=>\s*gamesList\(/)
    expect(deps).toMatch(
      /gameTitle:\s*\(runner,\s*key\)\s*=>[\s\S]*?managers\.library\[runner\]/
    )
    expect(deps).toMatch(/isGameRunning:\s*\(\)\s*=>\s*gamesRunning\(/)
    expect(deps).toMatch(/killTrackedRust:\s*\(\)\s*=>\s*trackedKillAll\(/)
    expect(deps).toMatch(/t:\s*tOrFallback\b/)
  })
})

describe("The GOG presence delete at quit is Rust's exit drain (92.1-11, D-17)", () => {
  test('handle_exit drains gog-presence through presence_exit_drain with the bound it is handed, and holds the drain open on an overrun', () => {
    const code = loadMainRsCode()
    const body = extractBracedBlock(code, 'fn handle_exit(')
    const name = body.indexOf('"gog-presence"')
    expect(name).toBeGreaterThan(-1)
    const call = body.indexOf('gog_dispatch::presence_exit_drain(bound)')
    expect(call).toBeGreaterThan(name)
    expect(body.slice(call, body.indexOf('}),', call))).toContain(
      'hold_exit_drain_open()'
    )
    // A drain that ends after the children stage began would delete after the sidecar was signalled.
    expect(call).toBeLessThan(body.indexOf('let children = |grace'))
  })

  test('the TS quit teardown has no deletePresence dep and bootstrap no longer imports the GOG presence module', () => {
    const strip = (relative: string) =>
      stripSourceComments(
        readFileSync(join(__dirname, '..', relative), 'utf-8')
      )
        .split('\n')
        .filter((line) => !line.trim().startsWith('//'))
        .map(stripTrailingLineCommentTs)
        .join('\n')
    expect(strip('quitHandler.ts')).not.toMatch(/deletePresence/)
    const bootstrap = strip('sidecar/bootstrap.ts')
    expect(bootstrap).not.toMatch(/deletePresence/)
    expect(bootstrap).not.toMatch(/storeManagers\/gog\/presence'/)
    expect(bootstrap).not.toMatch(/gogPresenceDeps/)
  })
})

describe('No stale main.ts before-quit claim survives in src/backend (quick 260907-juv)', () => {
  test('C8: raw source -- the exact phrase does not appear outside a line documenting its own supersession', () => {
    // Raw (UNSTRIPPED) on purpose: the subject under assertion here IS a comment, so
    // running this through the comment stripper would make the assertion vacuous by
    // construction. Scoped narrowly to the exact phrase the todo named, exempting only
    // lines that already document the claim is false (`deleted` / `no longer exists`).
    const TARGET = '`main.ts` before-quit'
    // Excludes THIS file: it necessarily quotes the target phrase in its own source
    // (the TARGET constant above), which would otherwise self-flag as an offender.
    const files = listTsFilesRecursive(BACKEND_SRC_DIR).filter(
      (file) => file !== __filename
    )
    const offenders: string[] = []
    for (const file of files) {
      const raw = readFileSync(file, 'utf-8')
      const lines = raw.split('\n')
      lines.forEach((line, i) => {
        if (line.includes(TARGET) && !/deleted|no longer exists/.test(line)) {
          offenders.push(`${file}:${i + 1}: ${line.trim()}`)
        }
      })
    }
    expect(offenders).toEqual([])
  })
})
