/**
 * Types, consts and pure helpers; no work at import.
 *
 * Mirrors the result structs of the `gamelib-steamfiles` crate (serde camelCase; `Option` fields
 * serialise as null) and the args each op takes. Args are strings, string arrays
 * or a typed mutation, never bytes (63 D-08).
 */
/** @public Equal to the crate's `OPS`, sorted; kept as the TS mirror of the Rust op list. */
export const STEAMFILES_OPS = [
  'steamfiles_discover_root',
  'steamfiles_find_acf',
  'steamfiles_parse_valve_manifest',
  'steamfiles_read_acf',
  'steamfiles_read_installscript',
  'steamfiles_read_library_folders',
  'steamfiles_read_localconfig_beta_key',
  'steamfiles_read_loginusers_offline_mode',
  'steamfiles_read_running_app_id',
  'steamfiles_scan_acfs',
  'steamfiles_shortcuts_apply',
  'steamfiles_shortcuts_read',
  'steamfiles_shortcuts_roundtrip'
] as const

/** @public Ops the sidecar bridge does not expose (CLI only); mirror of the crate op list. */
export const CLI_ONLY_STEAMFILES_OPS = [
  'steamfiles_discover_root',
  'steamfiles_shortcuts_roundtrip'
] as const

interface AcfDepot {
  depotId: string
  manifest: string
  size: string
  dlcAppId: string | null
}

export interface AcfRecord {
  appid: string | null
  name: string | null
  installdir: string | null
  stateFlags: number | null
  stateFlagsRaw: string | null
  sizeOnDisk: string | null
  buildid: string | null
  lastOwner: string | null
  bytesDownloaded: string | null
  bytesToDownload: string | null
  bytesStaged: string | null
  bytesToStage: string | null
  targetBuildId: string | null
  scheduledAutoUpdate: string | null
  betaKey: string | null
  installedDepots: AcfDepot[]
}

export interface AcfReadResult {
  exists: boolean
  parsed: boolean
  readError: string | null
  record: AcfRecord | null
}

export interface ScannedAcf {
  steamappsDir: string
  fileName: string
  record: AcfRecord
}

interface SkippedAcf {
  steamappsDir: string
  fileName: string
  reason: string
}

export interface ScanResult {
  records: ScannedAcf[]
  skipped: SkippedAcf[]
  missingDirs: string[]
}

interface FindAcfResult {
  found: boolean
  steamappsDir: string | null
  record: AcfRecord | null
}

export interface LibraryFoldersResult {
  exists: boolean
  parsed: boolean
  readError: string | null
  paths: string[]
}

interface RunningAppIdResult {
  runningAppId: number
}

interface LocalConfigBetaKeyResult {
  betaKey: string | null
}

interface ValvePackage {
  manifestVersion: string
  file: string
  sha2: string
  size: number
}

interface ValveManifestResult {
  ok: boolean
  reason: string | null
  pkg: ValvePackage | null
}

interface InstallScriptProcess {
  process: string
  command: string | null
}

interface InstallScriptEntry {
  name: string
  hasRunKey: string | null
  minimumHasRunValue: number
  processes: InstallScriptProcess[]
  requirementOs: { is64BitWindows: string | null; osType: string | null } | null
}

interface InstallScriptResult {
  exists: boolean
  entries: InstallScriptEntry[] | null
}

interface ShortcutEntrySummary {
  indexKey: string
  appName: string | null
  exe: string | null
  launchOptions: string | null
  hasAppName: boolean
  hasExe: boolean
  hasLaunchOptions: boolean
}

interface ShortcutsReadResult {
  exists: boolean
  parsed: boolean
  readError: string | null
  hasShortcutsRoot: boolean
  rootIsList: boolean
  entries: ShortcutEntrySummary[]
}

interface ShortcutsApplyResult {
  written: boolean
  readError: string | null
  alreadyPresent: boolean
  matched: boolean
  indexKey: string | null
  removedExe: string | null
  removedAppName: string | null
}

type EntryField =
  | { kind: 'string'; key: string; value: string }
  | { kind: 'int32'; key: string; value: number }

type ShortcutsMutation =
  | { op: 'add'; entry: EntryField[]; createIfMissing: boolean }
  | { op: 'update'; appName: string; fields: EntryField[] }
  | { op: 'remove'; appName: string }

interface PathArgs {
  path: string
}

interface SteamFilesShapes {
  steamfiles_find_acf: {
    args: { steamappsDirs: string[]; appId: string }
    result: FindAcfResult
  }
  steamfiles_parse_valve_manifest: {
    args: PathArgs
    result: ValveManifestResult
  }
  steamfiles_read_acf: { args: PathArgs; result: AcfReadResult }
  steamfiles_read_installscript: {
    args: PathArgs
    result: InstallScriptResult
  }
  steamfiles_read_library_folders: {
    args: PathArgs
    result: LibraryFoldersResult
  }
  steamfiles_read_localconfig_beta_key: {
    args: { path: string; appId: string }
    result: LocalConfigBetaKeyResult
  }
  steamfiles_read_running_app_id: {
    args: PathArgs
    result: RunningAppIdResult
  }
  steamfiles_scan_acfs: {
    args: { steamappsDirs: string[] }
    result: ScanResult
  }
  steamfiles_shortcuts_apply: {
    args: { path: string; mutation: ShortcutsMutation }
    result: ShortcutsApplyResult
  }
  steamfiles_shortcuts_read: {
    args: PathArgs
    result: ShortcutsReadResult
  }
}

export type SteamFilesArgsFor<C extends keyof SteamFilesShapes> =
  SteamFilesShapes[C]['args']
export type SteamFilesResultFor<C extends keyof SteamFilesShapes> =
  SteamFilesShapes[C]['result']
