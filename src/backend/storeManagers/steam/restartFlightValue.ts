/**
 * Phase 81 D-02 and quick 261128-dtg: the value "Restart Steam now" settles the shared Steam launch
 * flight with.
 *
 * A Play pressed during the restart joins that flight, so its own launch never runs while Steam
 * restarts (T-81-28), and it receives this value. No launch settles it (a launch settles a boolean),
 * so the Steam dispatch can tell a restart leader from a launch leader and enter the flight again
 * for the Play's own launch, rather than answering the Play with a launch's `false`.
 *
 * It crosses the Rust table verbatim: `launch_flight_end` takes any JSON `result` and
 * `launch_flight_wait` answers it unchanged. Its shape is not the glue's rejected marker
 * (`{ rejected: true }` in `launchrust/flights.ts`).
 *
 * Exit contract: no imports, no handles, no work at import.
 */

/** What Restart Steam now settles the Steam flight with. */
export const STEAM_RESTART_FLIGHT_VALUE = { steamRestart: true } as const

export type SteamRestartFlightValue = typeof STEAM_RESTART_FLIGHT_VALUE

/**
 * Whether a flight answer is the restart's. True only for a non-null, non-array object whose own keys
 * are exactly `steamRestart`, set to `true`: a copy that crossed JSON still matches, and no other
 * value does.
 */
export function isSteamRestartFlightValue(
  value: unknown
): value is SteamRestartFlightValue {
  return (
    typeof value === 'object' &&
    value !== null &&
    !Array.isArray(value) &&
    Object.keys(value).length === 1 &&
    (value as { steamRestart?: unknown }).steamRestart === true
  )
}
