import { getCometBin, getLegendaryBin } from 'backend/utils'
import { join } from 'path'
import type { ManagerDeps } from 'backend/services/types'
import type { AppPaths } from 'backend/process/context'
import type { GlobalConfigSlice } from 'backend/config'
import type { ProbeDeps } from '../os/processes'

/** R1 slice: the runner managers the version probes ask. */
export type VersionProbeDeps = Pick<ManagerDeps, 'libraryManagers'>

const COMET_VERSION_TIMEOUT_MS = 5000
const LEGENDARY_VERSION_TIMEOUT_MS = 5000

/** What the legendary version probe reads: the binary's location and the runner that runs it (the same slice as comet's). */
type LegendaryVersionDeps = ProbeDeps & {
  config: Pick<GlobalConfigSlice, 'getSettings'>
  paths: Pick<AppPaths, 'publicDir'>
}

/**
 * `legendary --version`, run directly: the Epic library manager is the Rust-fed router (91.2-11), which has no command runner, so
 * the probe no longer goes through it. `--version` is answered before legendary reads or creates any config, so it needs no
 * `LEGENDARY_CONFIG_PATH`. Bounded like comet's probe.
 */
async function getLegendaryVersion(
  deps: LegendaryVersionDeps
): Promise<string> {
  const { dir, bin } = getLegendaryBin(deps)
  let result
  try {
    result = await deps.runner.run(join(dir, bin), ['--version'], {
      timeoutMs: LEGENDARY_VERSION_TIMEOUT_MS,
      stdin: ''
    })
  } catch {
    return 'invalid'
  }

  if (result.timedOut || result.code !== 0) return 'invalid'

  // Sample output:
  // legendary version "0.20.33", codename "Undue Alarm"
  // 1st capturing group matches the version, 2nd the codename
  const matches = result.stdout.match(/"([\d.]*)".*"(.*)"$/m)
  const version = matches?.[1]
  const codename = matches?.[2]
  if (!version || !codename) return 'invalid'
  return `${version} ${codename}`
}

async function getGogdlVersion(deps: VersionProbeDeps): Promise<string> {
  const { stdout, error } = await deps.libraryManagers['gog'].runRunnerCommand(
    ['--version'],
    {
      abortId: 'gogdl-version'
    }
  )

  if (error) return 'invalid'

  return stdout
}

async function getCometVersion(
  deps: ProbeDeps & {
    config: Pick<GlobalConfigSlice, 'getSettings'>
    paths: Pick<AppPaths, 'publicDir'>
  }
): Promise<string> {
  const path = getCometBin(deps)
  // Bounded: a hung comet must not stall the System Information dump.
  let result
  try {
    result = await deps.runner.run(join(path.dir, path.bin), ['--version'], {
      timeoutMs: COMET_VERSION_TIMEOUT_MS,
      stdin: ''
    })
  } catch {
    return 'invalid'
  }

  if (result.timedOut) return 'invalid'

  return result.stdout.trimEnd()
}

async function getNileVersion(deps: VersionProbeDeps): Promise<string> {
  const { stdout, error } = await deps.libraryManagers['nile'].runRunnerCommand(
    ['--version'],
    {
      abortId: 'nile-version'
    }
  )

  if (error) return 'invalid'

  return stdout
}

export { getLegendaryVersion, getGogdlVersion, getNileVersion, getCometVersion }
