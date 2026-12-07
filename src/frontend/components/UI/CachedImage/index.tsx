import React, { useState } from 'react'
import classNames from 'classnames'
import { convertFileSrc } from '@tauri-apps/api/core'

// The shell's offline art cache scheme (quick 261204-pn0, src-tauri/src/art_scheme.rs). Pinned to the
// shell's ART_SCHEME, its registration and the CSP's img-src by tauriConf.test.ts.
const ART_SCHEME = 'gamelib-art'

type TauriInternalsHost = {
  window?: { __TAURI_INTERNALS__?: { convertFileSrc?: unknown } }
}

// An https source as a gamelib-art URL, so the shell serves it from (and stores it in) its art cache.
// Anything else (the bundled placeholder, a data: URL) and any non-Tauri environment (jest, a plain
// browser) gets the source as given.
function throughArtCache(source: string): string {
  if (!source.startsWith('https://')) {
    return source
  }
  const internals = (globalThis as TauriInternalsHost).window
    ?.__TAURI_INTERNALS__
  if (typeof internals?.convertFileSrc !== 'function') {
    return source
  }
  return convertFileSrc(source, ART_SCHEME)
}

interface CachedImageProps {
  src: string
  // A single string keeps the historical one-level fallback; a string[] is an
  // ordered chain tried left-to-right (e.g. portrait capsule -> header art ->
  // generic placeholder).
  fallback?: string | string[]
  className?: string
  onLoad?: (e: React.SyntheticEvent<HTMLImageElement, Event>) => void
  onError?: (e: React.SyntheticEvent<HTMLImageElement, Event>) => void
  // Route an https source (the primary or a fallback entry) through the shell's art cache, so art
  // that loaded once still shows offline. Opt-in: transient art (discounts, store search, the
  // SteamGridDB picker) never fills the disk.
  offlineCache?: boolean
}

type Props = React.ImgHTMLAttributes<HTMLImageElement> & CachedImageProps

const CachedImage = (props: Props) => {
  // Kept off the <img>: React would warn about an unknown DOM attribute.
  const { offlineCache, ...imgProps } = props
  // Normalize the fallback prop to an ordered array so a single string and a
  // string[] share one code path. Undefined -> [].
  const fallbacks = Array.isArray(props.fallback)
    ? props.fallback
    : props.fallback !== undefined
      ? [props.fallback]
      : []

  const [loaded, setLoaded] = useState(false)
  // -1 means "showing the primary src"; 0..n-1 indexes into `fallbacks`.
  const [fallbackIndex, setFallbackIndex] = useState(-1)
  const [stateSrc, setStateSrc] = useState(props.src)

  // Reset per-src state DURING render, not in an effect. A tile that is
  // reused with a new src (the recently-played row reorders and the same
  // CachedImage instance flips between cover and justPlayed art) would
  // otherwise commit the new src with `loaded` still true, and a passive
  // effect resetting it afterwards can run AFTER the new image's load event
  // already fired -- leaving `loaded` false forever (opacity 0, black tile).
  if (stateSrc !== props.src) {
    setStateSrc(props.src)
    setLoaded(false)
    setFallbackIndex(-1)
  }

  const onError = (e: React.SyntheticEvent<HTMLImageElement, Event>) => {
    // Advance to the next fallback in the chain (bounded: stops at the last
    // entry, never loops).
    const nextIndex = fallbackIndex + 1
    if (nextIndex < fallbacks.length) {
      setFallbackIndex(nextIndex)
    }
    props.onError?.(e)
  }

  const handleLoad = (e: React.SyntheticEvent<HTMLImageElement, Event>) => {
    setLoaded(true)
    props.onLoad?.(e)
  }

  const chosen = fallbackIndex < 0 ? props.src : fallbacks[fallbackIndex]
  const src =
    offlineCache && chosen !== undefined ? throughArtCache(chosen) : chosen

  return (
    <img
      loading="lazy"
      {...imgProps}
      src={src}
      onLoad={handleLoad}
      onError={onError}
      className={classNames(props.className, {
        loaded,
        loading: !loaded,
        // Lets callers style placeholder/fallback art differently from real
        // cover art (e.g. fit-to-tile instead of crop-to-fill).
        usingFallback: fallbackIndex >= 0
      })}
    />
  )
}

export default CachedImage
