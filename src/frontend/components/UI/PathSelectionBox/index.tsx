import TextInputWithIconField from '../TextInputWithIconField'
import Backspace from '@mui/icons-material/Backspace'
import Folder from '@mui/icons-material/Folder'
import { ReactNode, useState, useEffect, useRef } from 'react'
import { useTranslation } from 'react-i18next'
import type { FileFilter } from 'common/types/hostTypes'
import useOpenDialog from 'frontend/hooks/useOpenDialog'
import './index.css'

interface Props {
  htmlId: string
  // Whether the selected item should be a directory or a file
  type: 'file' | 'directory'
  // Called when a new path is selected. Note that this function also has to
  // store the new path (for example with a `useState`)
  onPathChange: (path: string) => void
  // The path to display
  path: string
  // The "placeholder" attribute of the <input> element
  placeholder?: string
  // The window title of the file/directory chooser
  pathDialogTitle: string
  pathDialogDefaultPath?: string
  pathDialogFilters?: FileFilter[]
  // Dictates if the user can manually edit the path
  canEditPath?: boolean
  // Disables the Backspace/Delete button, always opening the file picker
  // when the user clicks the icon
  noDeleteButton?: boolean
  label?: string
  labelHelp?: ReactNode
  afterInput?: ReactNode
  disabled?: boolean
}

const PathSelectionBox = ({
  onPathChange,
  path,
  placeholder,
  pathDialogTitle,
  pathDialogDefaultPath,
  pathDialogFilters,
  type,
  canEditPath = true,
  noDeleteButton = false,
  htmlId,
  label,
  labelHelp,
  afterInput,
  disabled = false
}: Props) => {
  const { t } = useTranslation()
  // REQ-34.17-03: the commit-hint row's two fixed strings live only in the
  // fork-owned gamelib namespace, never translation.json. Explicit
  // `gamelib:` prefix kept even though the hook is already namespace-scoped
  // -- belt-and-suspenders convention from RedeemSteamKeyDialog/copy.ts.
  const { t: tGamelib } = useTranslation('gamelib')
  const openDialog = useOpenDialog()
  // We only send `onPathChange` updates when the user is done editing, so we
  // have to store the partially-edited path *somewhere*
  const [tmpPath, setTmpPath] = useState(path)

  useEffect(() => setTmpPath(path), [path])

  // REQ-34.17-03: true for ~2000ms once the `path` prop arrives carrying a
  // value this box committed (never after a commit suppressed by guard G1,
  // nor after one the consumer rejected -- nothing was saved, so nothing
  // should flash a confirmation).
  const [justSaved, setJustSaved] = useState(false)

  // Self-clearing pulse. The early return when `justSaved` is false is
  // load-bearing, not defensive style: this test harness's useEffect mock
  // runs effects eagerly on every render, so an unconditional setTimeout
  // here would arm a fresh, never-cleared timer on every single render of
  // every mounted PathSelectionBox in the suite.
  useEffect(() => {
    if (!justSaved) return
    const timer = setTimeout(() => setJustSaved(false), 2000)
    return () => clearTimeout(timer)
  }, [justSaved])

  // The value most recently handed to onPathChange, until the `path` prop
  // comes back carrying it. Calling onPathChange is not the same as saving:
  // EgsSettings commits asynchronously and can reject the value (egsSync
  // resolves 'Error' and egsPath is reset to ''), so the pulse waits for the
  // consumer to actually adopt the value rather than starting on the call.
  const pendingCommitRef = useRef<string | null>(null)

  useEffect(() => {
    if (pendingCommitRef.current === null) return
    if (path === pendingCommitRef.current) setJustSaved(true)
    pendingCommitRef.current = null
  }, [path])

  // Derived, not stored: the edit buffer diverges from the committed path.
  const isUnsaved = tmpPath !== path

  // Holds the exact string the most recent Enter keystroke committed, and is
  // armed for exactly one subsequent blur. See commitFromEnter/commitFromBlur.
  const enterCommittedRef = useRef<string | null>(null)

  // The single funnel every commit route goes through.
  //
  // Two guards, not one, because neither alone is sufficient:
  //
  // Guard G1 (below): never re-commit a value already equal to the
  // committed `path` prop. This is what suppresses a redundant commit at
  // 12 of this component's 13 call sites. It is NOT enough on its own —
  // 34.17-RESEARCH.md recommends this comparison alone, but at
  // EgsSettings.tsx the `path` prop (`egsPath`) is only updated AFTER
  // `window.api.egsSync` resolves, so during an Enter-then-Tab in the same
  // tick `path` is still the OLD value, G1 does not fire, and `egsSync`
  // runs twice.
  //
  // Guard G2 (in commitFromBlur): one-shot, value-scoped suppression of the
  // blur that immediately follows an Enter commit of the same string. This
  // is what actually closes REQ-34.17-02 at EgsSettings. G2 alone would
  // leave the unchanged-value blur firing `egsSync` on every focus change
  // at the other 12 sites, so G1 is still needed there. Neither guard
  // subsumes the other.
  function commitPath(next: string) {
    enterCommittedRef.current = null
    if (next === path) {
      // Guard G1
      return
    }
    // REQ-34.17-03: only this branch can save anything, so only this branch
    // arms the "Saved" pulse -- which then starts in the [path] effect above
    // once the consumer has actually adopted `next`.
    pendingCommitRef.current = next
    onPathChange(next)
  }

  // A typed or pasted path loses the whitespace around it: with a space in front it is no longer
  // absolute. A value already saved is left alone, so focusing a box never rewrites a path the
  // file picker returned.
  function cleanTypedPath(typed: string) {
    if (typed === path) return typed
    const cleaned = typed.trim()
    if (cleaned !== typed) setTmpPath(cleaned)
    return cleaned
  }

  function commitFromEnter(typed: string) {
    const next = cleanTypedPath(typed)
    commitPath(next)
    // Must be set AFTER commitPath, which unconditionally clears the ref.
    enterCommittedRef.current = next
  }

  function commitFromBlur(typed: string) {
    const next = cleanTypedPath(typed)
    if (enterCommittedRef.current === next) {
      // Guard G2. One-shot and value-scoped rather than a blanket "ignore
      // the next blur": if the parent rejects the commit (egsSync fails,
      // egsPath stays as it was), the user must still be able to retry —
      // pressing Enter again re-enters commitFromEnter, and G1 compares
      // against the still-stale `path` and lets the retry through. A
      // flag-based "skip next blur" that ignored the value would also
      // swallow a genuine edit made between the Enter and the blur.
      enterCommittedRef.current = null
      return
    }
    commitPath(next)
  }

  function handleIconClick() {
    if (!noDeleteButton && path) {
      // "Backspace" icon was pressed
      commitPath('')
      setTmpPath(path)
      return
    }

    // "Folder" icon was pressed.
    //
    // `void` rather than a `.catch()`: `useOpenDialog` is total -- it handles its own failure
    // (logs it, shows the user an error dialog) and resolves `false`, so there is no rejection
    // left for a handler here to catch. This retires a pre-existing no-floating-promises
    // warning that the old bare `window.api.openDialog(...).then(...)` carried.
    void openDialog({
      buttonLabel: t('box.choose'),
      properties: type === 'directory' ? ['openDirectory'] : ['openFile'],
      title: pathDialogTitle,
      filters: pathDialogFilters,
      defaultPath: pathDialogDefaultPath
    }).then((selectedPath) => {
      if (selectedPath) {
        commitPath(selectedPath)
        setTmpPath(path)
      }
    })
  }

  // REQ-34.17-03: `justSaved` wins over `isUnsaved`. It only ever starts
  // once `path` equals the committed value, so the two cannot honestly
  // disagree; between a commit firing and the consumer adopting it, the
  // value is genuinely not saved yet and the "unsaved" hint says so.
  const hintClassName = justSaved
    ? 'pathSelectionBoxCommitHint pathSelectionBoxCommitHint--saved'
    : isUnsaved
      ? 'pathSelectionBoxCommitHint pathSelectionBoxCommitHint--unsaved'
      : 'pathSelectionBoxCommitHint'
  const hintText = justSaved
    ? tGamelib('gamelib:pathSelectionBox.saved', 'Saved')
    : isUnsaved
      ? tGamelib(
          'gamelib:pathSelectionBox.unsaved',
          'Not saved yet — press Enter'
        )
      : ''

  return (
    <TextInputWithIconField
      value={tmpPath}
      onChange={(newVal) => setTmpPath(newVal)}
      onBlur={(e) => commitFromBlur(e.target.value)}
      onKeyDown={(e) => {
        if (
          e.key !== 'Enter' ||
          e.repeat ||
          e.nativeEvent.isComposing ||
          e.keyCode === 229
        ) {
          return
        }
        // Bail on auto-repeat: a held Enter key auto-repeats at roughly
        // 30ms intervals, and at EgsSettings each repeat would be a real
        // egsSync IPC that G1 cannot suppress (path is stale for the whole
        // duration of the commit).
        //
        // Bail on IME composition: in WebKit (both Tauri webviews)
        // compositionend fires before keydown, so the Enter that confirms
        // a candidate arrives here as key === 'Enter' with isComposing set
        // (keyCode 229 on engines that report it that way instead).
        // Committing it would save a half-typed path.
        //
        // Read e.currentTarget.value, not tmpPath: this mirrors what
        // onBlur already does with e.target.value and reads the live DOM
        // value, which matters because TextInputField drives the input
        // through a hand-wired addEventListener('input', ...) rather than
        // React's onChange, so tmpPath can lag the DOM by a render.
        commitFromEnter(e.currentTarget.value)
      }}
      onIconClick={handleIconClick}
      placeholder={placeholder}
      icon={!noDeleteButton && path ? <Backspace /> : <Folder />}
      disabled={!canEditPath || disabled}
      htmlId={htmlId}
      label={label}
      labelHelp={labelHelp}
      afterInput={
        <>
          <span className={hintClassName} role="status">
            {hintText}
          </span>
          {afterInput}
        </>
      }
    />
  )
}

export default PathSelectionBox
