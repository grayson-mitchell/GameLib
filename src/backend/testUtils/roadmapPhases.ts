/**
 * Roadmap-declared sub-phases for the survivor schedule tests (92-02, D-20).
 *
 * A schedule row's `deletedBy` is a phase number. Phase 92 split into 92, 92.1 and 92.2, so three
 * schedule tests that listed only integers (humbleShortcuts, info, launchPortComplete) need to accept
 * a sub-phase the ROADMAP declares. One reader of the `### Phase N.M:` headings serves all three; the
 * engineWine and steamLib schedules keep their own local copies.
 *
 * Pure: no timers, no handles, no module-level state.
 */
import { REPO_ROOT } from 'backend/testUtils/infoPortGate'
import { existsSync, readFileSync } from 'fs'
import { join } from 'path'

const ROADMAP_FILE = '.planning/ROADMAP.md'

/** The text of `.planning/ROADMAP.md` from the repo root, or `''` when the file is missing. */
export function roadmapText(): string {
  const file = join(REPO_ROOT, ROADMAP_FILE)
  return existsSync(file) ? readFileSync(file, 'utf8') : ''
}

/**
 * `base` plus every `N.M` that `roadmap` declares with a `### Phase N.M:` heading whose N is an integer in
 * `base`. A decimal the roadmap does not declare, and a decimal of an integer outside `base`, are not
 * added, so the set stays as narrow as the list it wraps. A missing roadmap (`''`) adds nothing.
 */
export function withDeclaredSubphases(
  base: readonly number[],
  roadmap: string
): ReadonlySet<number> {
  const allowed = new Set<number>(base)
  for (const m of roadmap.matchAll(/^### Phase (\d+)\.(\d+):/gm)) {
    if (base.includes(Number(m[1]))) allowed.add(Number(`${m[1]}.${m[2]}`))
  }
  return allowed
}
