# Deferred items (96.2)

## Found during 96.2-14

- `src/backend/storeManagers/steam/__tests__/bridgeBottleAdapters.test.ts:443` fails `pnpm lint` with
  `@typescript-eslint/no-unused-vars` (`deps` assigned and never used), the only lint error in the tree. It came in with
  phase 96.1 (`04c440ea17`, `515485b0df`) and is not touched by 96.2-14. Not fixed here (out of scope).
- `src/backend/__tests__/steamBridgeInstallPortComplete.test.ts` "no bare spawn, hand-rolled kill, PR_SET_PDEATHSIG or
  remove_dir_all in the crate source" fails on `src-tauri/crates/gamelib-steambridge/src/session/stop.rs` (`std::process`
  import of `Command`, `Command::new(`). Rust-side code from the 96.2 stop work, not touched by 96.2-14 (TS only). Not
  fixed here (out of scope; whoever owns stop.rs decides between a gamelib-proc spawn and a source-gate exemption).
