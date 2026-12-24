# GameLib: Copilot instructions

**Read `CLAUDE.md` at the repository root for the rules.** This file is only a pointer.

GameLib is a desktop game launcher for Linux, Windows and macOS, derived from Heroic Games
Launcher. It manages Epic Games, GOG, Amazon and Steam libraries in one place. The app is one Rust
program (a Tauri shell) that hosts a React and TypeScript renderer. Node.js is a build tool only.

## Source trees

- `src/frontend`: the React renderer (screens, components, Zustand stores).
- `src/preload`: builds `window.api`, the renderer's only way to reach the shell.
- `src/common`: types and helpers shared by the renderer and the build scripts.
- `src-tauri`: the shell and the Rust crates it is built from (`src-tauri/crates/README.md`).

Build and release scripts are in `meta`. How a channel reaches Rust is in `doc/ipc.md`.

## Testing

```bash
pnpm install
pnpm download-helper-binaries
pnpm codecheck   # TypeScript, both projects
pnpm lint
pnpm test        # Jest
pnpm exec vite build                               # the shell crate needs the renderer output
cargo test --manifest-path src-tauri/Cargo.toml --workspace
```

Run the app in development with `pnpm tauri:dev`.
