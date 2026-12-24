# How the renderer talks to the shell

A channel is a named message between the React renderer and the Rust shell. It is one of three
kinds: invoke (request and answer), send (no answer) or push (shell to renderer).

## Declaring a channel

- Invoke and send: the TypeScript signature goes in `src/common/types/ipc/native.ts`. The channel
  also gets an entry in `src/common/types/ipc/nativeChannels.json`: its kind, its slice, its
  arguments and the argument lists that must be accepted or refused.
- Push: the channel is typed in a domain file beside `native.ts`, for example
  `src/common/types/ipc/logger.ts`. `src/common/types/ipc/index.ts` joins the domain types into
  `FrontendMessages`.
- `meta/__tests__/ipcDomainCensus.test.ts` checks that each channel is declared in one place.

## Generating the contract

Run `pnpm gen:ipc-contract`. `meta/genIpcContract.ts` reads the manifest, the schemas in
`src/common/types/ipc/channelSchemas.ts` and `src/common/types/sidecarTransport.ts`, and writes
`src-tauri/src/ipc_contract.rs` (the renderer allow-list and the channel sets) and
`src/common/types/ipc/ipcSchemaSnapshot.json`. Both are committed. `pnpm check:ipc-contract` fails
in CI and in the pre-commit hook when either is stale.

## Calling it from the renderer

The factories in `src/preload/ipc.ts` make one function per channel. The files in `src/preload/api`
use them, and `src/preload/tauriAttach.ts` publishes the result as `window.api`.
`src/preload/tauriTransport.ts` carries each call to the Tauri command `sidecar_invoke` or
`sidecar_send`. The two names are historical.

## Answering it in Rust

`src-tauri/src/relay_commands.rs` refuses a name that is not on the allow-list, then hands the call
to the router in `src-tauri/src/native_router.rs`. Register the handler there. The handler decodes
its own arguments. Sends run in order on one queue per slice. A router test fails when its handlers
and the manifest differ.

## Pushing to the renderer

Rust code calls `emit(channel, args)` on the `FrontendEmitter` trait
(`src-tauri/crates/gamelib-core/src/emitter.rs`). The shell implements it in
`src-tauri/src/steampoll_dispatch.rs`, which emits one Tauri event, `frontend_message`, carrying the
channel and its arguments. `frontendListenerSlot` in `src/preload/ipc.ts` subscribes to it and
filters by channel.
