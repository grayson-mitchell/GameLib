/**
 * @jest-environment jsdom
 */
import { readFileSync } from 'fs'
import { join } from 'path'
import { act, renderHook, waitFor } from '@testing-library/react'
import { stripSourceComments } from 'backend/testUtils/stripSourceComments'
import { useInstalledFilesSize } from '../useInstalledFilesSize'

/**
 * quick 261220-gt0: the install dialog's "Installed" figure is what is on disk under the chosen
 * install path, asked of the shell, never stale for a path the dialog has moved away from.
 */

const getInstallFolderSize = jest.fn<Promise<number | null>, [string, string]>()

beforeEach(() => {
  Object.defineProperty(window, 'api', {
    configurable: true,
    value: { getInstallFolderSize }
  })
})

function deferred() {
  let resolve!: (value: number | null) => void
  const promise = new Promise<number | null>((done) => {
    resolve = done
  })
  return { promise, resolve }
}

function answer(call: ReturnType<typeof deferred>, bytes: number) {
  return act(() => {
    call.resolve(bytes)
    return call.promise.then(() => undefined)
  })
}

function render(installPath: string, folderName: string | undefined) {
  return renderHook(
    (props: { installPath: string; folderName: string | undefined }) =>
      useInstalledFilesSize(props.installPath, props.folderName),
    { initialProps: { installPath, folderName } }
  )
}

describe('useInstalledFilesSize', () => {
  it('asks once per path and folder and returns a positive byte count', async () => {
    getInstallFolderSize.mockResolvedValue(1234)

    const { result, rerender } = render('/games', 'Alan Wake')
    await waitFor(() => expect(result.current).toBe(1234))
    rerender({ installPath: '/games', folderName: 'Alan Wake' })

    expect(getInstallFolderSize.mock.calls).toEqual([['/games', 'Alan Wake']])
  })

  it.each([0, null])('returns null for an answer of %p', async (answer) => {
    getInstallFolderSize.mockResolvedValue(answer)

    const { result } = render('/games', 'Game')
    await act(async () => {})

    expect(getInstallFolderSize).toHaveBeenCalledTimes(1)
    expect(result.current).toBeNull()
  })

  it('returns null and does not throw when the call rejects', async () => {
    getInstallFolderSize.mockRejectedValue(new Error('no shell'))

    const { result } = render('/games', 'Game')
    await act(async () => {})

    expect(result.current).toBeNull()
  })

  it.each([
    ['', 'Game'],
    ['/games', ''],
    ['/games', undefined]
  ])('makes no call for path %p and folder %p', async (path, folder) => {
    const { result } = render(path, folder)
    await act(async () => {})

    expect(getInstallFolderSize).not.toHaveBeenCalled()
    expect(result.current).toBeNull()
  })

  it('drops the old value at once and ignores a late answer for an old path', async () => {
    const first = deferred()
    const second = deferred()
    const third = deferred()
    getInstallFolderSize
      .mockReturnValueOnce(first.promise)
      .mockReturnValueOnce(second.promise)
      .mockReturnValueOnce(third.promise)

    const { result, rerender } = render('/first', 'Game')
    await answer(first, 100)
    expect(result.current).toBe(100)

    rerender({ installPath: '/second', folderName: 'Game' })
    expect(result.current).toBeNull()

    rerender({ installPath: '/third', folderName: 'Game' })
    await answer(third, 300)
    await answer(second, 200)

    expect(result.current).toBe(300)
  })
})

describe('the install dialog shows the Installed figure (source gate)', () => {
  const dialog = stripSourceComments(
    readFileSync(join(__dirname, '..', 'index.tsx'), 'utf8')
  )

  it('measures the dialog path and the game folder, and renders the size under its key', () => {
    expect(dialog).toMatch(
      /useInstalledFilesSize\(\s*installPath,\s*gameInfo\.folder_name\s*\)/
    )
    expect(dialog).toContain('size(installedBytes)')
    expect(dialog).toContain('gamelib:installFlows.installedSize')
  })
})
