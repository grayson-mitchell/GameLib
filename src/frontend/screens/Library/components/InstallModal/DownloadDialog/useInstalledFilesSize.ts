import { useEffect, useState } from 'react'

/**
 * The bytes already on disk under `<installPath>/<folderName>` (quick 261220-gt0), or null when
 * there is nothing to show: no path or folder, an empty, missing or refused folder, or a failed
 * measurement. A new path or folder clears the value at once, and a late answer for an old one is
 * dropped.
 */
export function useInstalledFilesSize(
  installPath: string,
  folderName: string | undefined
): number | null {
  const [installedBytes, setInstalledBytes] = useState<number | null>(null)

  useEffect(() => {
    setInstalledBytes(null)
    if (!installPath || !folderName) {
      return
    }
    let live = true
    window.api.getInstallFolderSize(installPath, folderName).then(
      (bytes) => {
        if (live && typeof bytes === 'number' && bytes > 0) {
          setInstalledBytes(bytes)
        }
      },
      () => {
        if (live) {
          setInstalledBytes(null)
        }
      }
    )
    return () => {
      live = false
    }
  }, [installPath, folderName])

  return installedBytes
}
