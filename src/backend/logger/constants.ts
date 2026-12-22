const LogPrefix = {
  General: '',
  Legendary: 'Legendary',
  Gog: 'Gog',
  Nile: 'Nile',
  Steam: 'Steam',
  WineDownloader: 'WineDownloader',
  ToolInstaller: 'ToolInstaller',
  GlobalConfig: 'GlobalConfig',
  GameConfig: 'GameConfig',
  ProtocolHandler: 'ProtocolHandler',
  Frontend: 'Frontend',
  Backend: 'Backend',
  Runtime: 'Runtime',
  Shortcuts: 'Shortcuts',
  WineTricks: 'Winetricks',
  Connection: 'Connection',
  DownloadManager: 'DownloadManager',
  ExtraGameInfo: 'ExtraGameInfo',
  Sideload: 'Sideload',
  LogUploader: 'LogUploader'
}
type LogPrefix = (typeof LogPrefix)[keyof typeof LogPrefix]

const LogLevel = ['DEBUG', 'INFO', 'WARNING', 'ERROR'] as const
type LogLevel = (typeof LogLevel)[number]

export { LogPrefix, LogLevel }
