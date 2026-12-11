/**
 * The name of the bridge cfg file the shim reads at `SteamAPI_Init()` time (Phase 51, D-51-01).
 *
 * Rust's session cfg writer (`gamelib-steambridge`'s `session::cfg`, 96.2) is the only writer: it writes the file beside
 * the game's own `.exe` with the helper's port and the per-spawn secret, neither of which ever reaches TypeScript. What is
 * left here is the name, which the DRM restore reads to know a cfg is a stale one to remove.
 */

/**
 * Matches `meta/gen_vtables.ts`'s `BRIDGE_CONFIG_FILENAME` define in the
 * regenerated shim template byte-for-byte -- the single shared filename
 * both sides agree on. Never a second/divergent name.
 */
export const BRIDGE_CONFIG_FILENAME = 'gamelib_bridge.cfg'
