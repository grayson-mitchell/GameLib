import type { InvokeFns } from './schemaTypes'

export const runnerMiscAsyncArgs = {
  // Phase 98.1 (98.1-11, 98.1-14): `getLegendaryVersion`, `getAchievements` and `syncSaves` are native `app-shell`
  // channels and `callTool` is a native `wine` channel (`nativeChannels.json`); the Rust decode checks their arguments
  // before anything runs.
  // Phase 92.1 (92.1-09, D-21): `syncGOGSaves` is a native `gog` channel (`nativeChannels.json`); its four-word direction bound lives in
  // the Rust decode, checked before anything runs.
  // Phase 87 (87-17, 87-18, D-14): `isRuntimeInstalled` and `downloadRuntime` are native `wine`
  // channels (`nativeChannels.json`); their enum bound lives in the Rust decode.
  // Phase 92.3 (92.3-11): `getDefaultSavePath` is a native `app-shell` channel (`nativeChannels.json`); the Rust decode checks its three
  // arguments before anything runs.
}

type RunnerMiscAsyncReturns = Record<never, never>

export type RunnerMiscAsync = InvokeFns<
  typeof runnerMiscAsyncArgs,
  RunnerMiscAsyncReturns
>
