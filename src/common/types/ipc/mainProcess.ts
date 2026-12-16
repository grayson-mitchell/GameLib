import { z } from 'zod'

import type { ConnectivitySnapshot } from '../../types'
import type { InvokeFns, SendFns } from './schemaTypes'

const noArgs = z.tuple([])

export const mainProcessSyncArgs = {
  'set-connectivity-online': noArgs
}

export const mainProcessAsyncArgs = {
  'get-connectivity-status': noArgs
  // Phase 92.3 (92.3-14): `getSignInProbeOutcomes` (the read-only pull of this launch's sign-in probe outcomes, Phase 49 D-08) is a
  // native `signin` channel (`nativeChannels.json`); the shell's sign-in owner answers it.
}

interface MainProcessAsyncReturns {
  'get-connectivity-status': ConnectivitySnapshot
}

export type MainProcessSync = SendFns<typeof mainProcessSyncArgs>
export type MainProcessAsync = InvokeFns<
  typeof mainProcessAsyncArgs,
  MainProcessAsyncReturns
>
