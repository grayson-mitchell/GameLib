import { z } from 'zod'

import {
  nonEmptyString,
  optionalArg,
  runnerArg,
  type InvokeFns
} from './schemaTypes'

// Shape only (D-05): bounded, NUL-free. Absoluteness and containment stay with the handler and
// the runner CLI (a save path can legitimately be empty or relative to a GOG variable).
const pathString = z
  .string()
  .max(4096)
  .refine((p) => !p.includes(String.fromCharCode(0)), 'NUL byte')

// The tool names the callTool handler dispatches on (its switch), nothing else.
const toolName = z.enum(['winecfg', 'runExe'])

export const runnerMiscAsyncArgs = {
  // Phase 87 (87-36, D-23): `callTool` is a scheduled resolver (`sidecar/engineWineResolvers.ts`) over the Rust
  // `wine_tool_call` op; the sidecar still receives it as a renderer invoke, so this strict decode stays.
  callTool: z.tuple([
    z.strictObject({
      tool: toolName,
      exe: optionalArg(pathString),
      appName: nonEmptyString(),
      runner: runnerArg()
    })
  ])
  // Phase 98.1 (98.1-11): `getLegendaryVersion`, `getAchievements` and `syncSaves` are native `app-shell` channels
  // (`nativeChannels.json`); the Rust decode checks their arguments before anything runs.
  // Phase 92.1 (92.1-09, D-21): `syncGOGSaves` is a native `gog` channel (`nativeChannels.json`); its four-word direction bound lives in
  // the Rust decode, checked before anything runs.
  // Phase 87 (87-17, 87-18, D-14): `isRuntimeInstalled` and `downloadRuntime` are native `wine`
  // channels (`nativeChannels.json`); their enum bound lives in the Rust decode.
  // Phase 92.3 (92.3-11): `getDefaultSavePath` is a native `app-shell` channel (`nativeChannels.json`); the Rust decode checks its three
  // arguments before anything runs.
}

interface RunnerMiscAsyncReturns {
  callTool: Promise<void>
}

export type RunnerMiscAsync = InvokeFns<
  typeof runnerMiscAsyncArgs,
  RunnerMiscAsyncReturns
>
