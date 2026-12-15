import type { GameInfoCore, InstalledInfo } from 'common/types'
import { LaunchOption } from 'common/types'

export type GogInstallPlatform = 'windows' | 'osx' | 'linux'

// Output of `legendary info AppName --json`
export interface GogInstallInfo {
  game: GameInstallInfo
  manifest: GameManifest
}

interface GameInstallInfo {
  app_name: string
  launch_options: Array<LaunchOption>
  owned_dlc: Array<DLCInfo>
  title: string
  version: string
  branches: Array<string | null>
  buildId: string
}

type PerLanguageSize = {
  '*': { download_size: number; disk_size: number }
  [key: string]: { download_size: number; disk_size: number }
}

export interface DLCInfo {
  app_name: string
  title: string
  perLangSize: PerLanguageSize
}

interface GameManifest {
  app_name: string
  disk_size: number
  download_size: number
  perLangSize: PerLanguageSize
  languages: string[]
  versionEtag: string
  dependencies: string[]
  builds?: BuildItem[]
}

export interface GOGCloudSavesLocation {
  name: string
  location: string
}

// Assembled in gog/user.ts from https://users.gog.com/users/{user_id} (a small
// fixed-size document) plus the credential's own user_id -- NOT a passthrough
// of that endpoint's response body. Deliberately narrowed to the only three
// fields the codebase actually reads (see the blast-radius sweep in
// .planning/quick/260821-o34-switch-the-gog-user-api-off-embed-gog-co/) --
// this used to be a passthrough of GOG's old "embed" userData endpoint, which
// embeds the account's entire wishlist/friends/checksum payload and fails
// outright for accounts with large wishlists.
export interface UserData {
  userId: string
  username: string
  galaxyUserId: string
}

interface MultiLanguageDataObject {
  id: string
  name: LanguageMapper<string>
  slug: string
}
// Might need this later
// eslint-disable-next-line @typescript-eslint/no-unused-vars
type MultiLanguageDataObjectWithoutId = Omit<MultiLanguageDataObject, 'id'>

type LanguageMapper<T> = {
  '*': T
  'en-US': T
  [code: string]: T | undefined
}

// One item from https://content-system.gog.com/products/GAMEID/os/windows/builds?generation=2 endpoint
export interface BuildItem {
  build_id: string
  product_id: string
  os: 'windows' | 'osx' | 'linux' // Linux is not yet supported but it's good to have it here
  branch: string | null
  version_name: string
  tags: string[]
  public: boolean
  date_published: string
  generation: number
  link?: string
  // Visible only with _version=2 parameter
  urls?: {
    endpoint_name: string
    url: string
    url_format: string
    parameters: string
    fallback_only: boolean
    max_fails: number
    priority: number
  }[]
}

interface ProductsEndpointFile {
  id: string
  size: number
  downlink: string
}

interface ProductsEndpointBonusContent {
  id: number
  name: string
  type: string
  count: number
  total_size: number
  files: Array<ProductsEndpointFile>
}

interface ProductsEndpointInstaller {
  id: string
  name: string
  os: 'windows' | 'osx' | 'linux'
  language: string
  language_full: string
  version: string
  total_size: number
  files: Array<ProductsEndpointFile>
}

export interface ProductsEndpointData {
  id: number
  title: string
  purchase_link: string
  slug: string
  content_system_compatibility: {
    windows: boolean
    osx: boolean
    linux: boolean
  }
  languages: { [key: string]: string }
  links: {
    purchase_link: string
    product_card: string
    support: string
    forum: string
  }
  in_development: {
    active: boolean
    until: number | null
  }
  is_secret: boolean
  is_installable: boolean
  game_type: 'game' | 'dlc' | 'pack'
  is_pre_order: boolean
  release_date: string
  images: {
    background: string
    logo: string
    logo2x: string
    icon: string
    sidebarIcon: string
    sidebarIcon2x: string
    menuNotificationAv: string
    menuNotificationAv2: string
  }
  dlcs: {
    products: Array<{
      id: number
      link: string
      expanded_link: string
    }>
    all_products_url: string
    expanded_all_products_url: string
  }
  // Requires expanded description
  description?: {
    lead: string
    full: string
    whats_cool_about_it: string
  }
  // Requires downloads
  downloads?: {
    installers: Array<ProductsEndpointInstaller>
    patches: Array<ProductsEndpointInstaller>
    language_packs: Array<ProductsEndpointInstaller>
    bonus_content: Array<ProductsEndpointBonusContent>
  }
  changelog?: string
}

export interface GogInstalledInfo extends InstalledInfo {
  isDosbox?: boolean
  dosboxConf?: string[]
  installedWithDLCs?: boolean // OLD DLC boolean (all dlcs installed)
  installedDLCs?: string[] // New installed GOG DLCs array
  versionEtag?: string // Checksum for checking GOG updates
  buildId?: string // For verifing and version pinning of GOG games
  // Whether to skip update check for this title (currently only used for GOG as it is the only platform actively supporting version rollback)
  pinnedVersion?: boolean
  cyberpunk?: {
    // Cyberpunk compatibility options
    modsEnabled: boolean
    modsToLoad: string[] // If this is empty redmod will load mods in alphabetic order
  }
}

/** Phase 70 (D-01, D-13): a GOG library entry. */
export interface GogGameInfo extends GameInfoCore {
  runner: 'gog'
  install: Partial<GogInstalledInfo>
  gog_save_location?: GOGCloudSavesLocation[]
}

export type GOGAchievement = {
  achievement_id: string
  achievement_key: string
  visible: boolean
  name: string
  description: string
  image_url_unlocked: string
  image_url_locked: string
  rarity: number
  date_unlocked: string | null
  rarity_level_description: string
  rarity_level_slug: string
}

export type GameAchievement = GOGAchievement

export interface GOGLoginData {
  expires_in: number
  access_token: string
  refresh_token: string
  user_id: string
  loginTime: number
  error?: boolean
}
