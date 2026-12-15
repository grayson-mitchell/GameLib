/**
 * The release-asset id the steamclient-layer archive build packages (56-10), one per allowlisted CrossOver build. What is
 * left of the DRM mode's on-disk layout module: the TS DRM mode (its path builder, trace-file name and launch id) is
 * deleted (97.3-14); the one importer is `meta/buildSteamClientLayerArchive.ts` (97.3-15 re-homes this function).
 */
const CROSSOVER_BUILD_RE = /^[0-9]{1,4}(\.[0-9]{1,6}){2,4}$/

export function steamclientLayerComponentId(
  crossoverBuild: string
): string | null {
  return typeof crossoverBuild === 'string' &&
    CROSSOVER_BUILD_RE.test(crossoverBuild)
    ? 'steamclient-layer-cx' + crossoverBuild
    : null
}
