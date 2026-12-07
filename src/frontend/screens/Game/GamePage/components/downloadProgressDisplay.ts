/**
 * quick/261207-h4c: render-side rounding of producer-formatted download
 * progress for the game-page status line. The backend producers keep their
 * decimals ("42.57", "123.45MB"); only what the user sees is whole-number.
 *
 * Both helpers floor, so the line never reads further along than it is.
 */

/** Whole-number percent digits (no % sign); undefined/NaN/negative give "0". */
export function formatProgressPercent(percent: number | undefined): string {
  if (percent === undefined || !Number.isFinite(percent) || percent <= 0) {
    return '0'
  }
  return String(Math.floor(percent))
}

// number, optional whitespace (kept), unit. Anchored, no nested quantifiers.
const BYTES_PATTERN = /^(\d+(?:\.\d+)?)(\s*)([A-Za-z]+)$/

// GB/GiB and larger keep the producer's decimals: flooring "1.97 GiB" would
// freeze the visible number for a whole GiB of download.
const WHOLE_NUMBER_UNITS = new Set(['B', 'kB', 'KB', 'KiB', 'MB', 'MiB'])

/** "123.45MB" -> "123MB", "123.45 MiB" -> "123 MiB"; others unchanged. */
export function formatProgressBytes(bytes: string): string {
  const match = BYTES_PATTERN.exec(bytes.trim())
  if (!match) return bytes
  const [, amount = '', separator = '', unit = ''] = match
  if (!WHOLE_NUMBER_UNITS.has(unit)) return bytes
  return `${Math.floor(Number(amount))}${separator}${unit}`
}
