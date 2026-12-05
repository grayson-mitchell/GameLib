import type { GameInfoCore } from 'common/types'
import { LaunchOption } from 'common/types'

interface GameManifest {
  download_size: number
  disk_size: number
}

interface DLCInfo {
  app_name: string
  title: string
}

interface GameInstallInfo {
  id: string
  version: string
  path: string
  app_name: string
  cloud_save_folder?: string
  cloud_save_folder_mac?: string
  cloud_saves_supported: boolean
  external_activation: string
  is_dlc: boolean
  launch_options: Array<LaunchOption>
  owned_dlc: Array<DLCInfo>
  platform_versions: Record<NileInstallPlatform, string>
  title: string
}

export interface NileInstallMetadataInfo {
  id: string
  version: string
  path: string
  size?: number
}

export interface NileInstallInfo {
  manifest: GameManifest
  game: GameInstallInfo
}

// Amazon Games only supports Windows games
export type NileInstallPlatform = 'Windows'

export interface NileLibraryEntry {
  id: string
  product: NileGameProduct
}

interface NileGameProduct {
  id: string
  // For some reason, some games might not have a title
  title?: string
  productDetail: NileGameProductDetails
}

interface NileGameProductDetails {
  iconUrl: string
  details: {
    backgroundUrl1: string
    backgroundUrl2: string
    developer: string
    esrbRatins: string
    gameModes: string[]
    genres: string[]
    keywords: string[]
    legacyProductIds: string[]
    logoUrl: string
    otherDevelopers: string[]
    pegiRating: string
    pgCrownImageUrl: string
    publisher: string
    releaseDate: string
    screenshots: string[]
    shortDescription: string
    trailerImageUrl: string
    uskRating: string
    videos: string[]
    websites: {
      official: string | null
      steam: string | null
      support: string | null
      gog: string | null
    }
  }
}

interface FuelPostInstall {
  Command: string
  Args: string[]
  /**
   * The publisher's success exit codes, honoured as written when it holds an integer; otherwise
   * 0, 1638, 1641 and 3010. A program that did not start fails whatever it lists. See
   * backend/storeManagers/nile/windowsPostInstall.ts (quick 261203-nwx).
   */
  ValidReturns?: number[]
  /**
   * Read nowhere, on purpose: setup runs only after an install and runs every action every time,
   * and no public definition of the field exists. See nile/windowsPostInstall.ts (quick 261203-nwx).
   */
  AlwaysRun?: boolean
  /**
   * `true` (the boolean only) starts the program with `-WindowStyle Hidden` on Windows. See
   * nile/windowsPostInstall.ts (quick 261203-nwx).
   */
  HideWindow?: boolean
}

export interface FuelSchema {
  SchemaVersion: string
  PostInstall: FuelPostInstall[]
  Main: {
    Command: string
    Args: string[]
  }
}

export interface NileUserData {
  user_id: string
  name: string
}

export interface NileLoginData {
  url: string
  code_verifier: string
  serial: string
  client_id: string
}

export interface NileRegisterData {
  code: string
  code_verifier: string
  serial: string
  client_id: string
}

export interface NileGameDownloadInfo {
  download_size: number
}

/** Phase 70 (D-01, D-13): an Amazon (nile) library entry. No store-only top-level fields today. */
export interface NileGameInfo extends GameInfoCore {
  runner: 'nile'
}
