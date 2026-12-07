/**
 * The steampoll registry as Rust answers it when no poll is running. The polls run on the Rust side, so any TS path
 * that reads the registry makes one extra call a test answers with this.
 */

import type { PollStatus } from '../storeManagers/steam/pollRust/steamPollTypes'

export const EMPTY_POLL_STATUS: PollStatus = {
  installs: [],
  uninstalls: []
}
