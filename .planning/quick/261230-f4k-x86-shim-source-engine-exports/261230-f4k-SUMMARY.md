---
phase: quick-261230-f4k
plan: 01
status: complete
live_gate: passed
---

# Summary: Source engine exports on the 32-bit shim

Portal's nine importing files needed eight names the x86 shim lacked: `SteamAPI_InitSafe`, `SteamAPI_GetSteamInstallPath`,
`SteamAPI_SetTryCatchCallbacks`, `SteamAPI_SetBreakpadAppID`, `SteamAPI_SetMiniDumpComment`,
`SteamAPI_UseBreakpadCrashHandler`, `SteamAPI_WriteMiniDump` and `SteamGameServer_GetIPCCallCount`. `SteamAPI_InitSafe`
connects to the bridge; the rest are safe no-ops. The built DLL (77 exports) now covers every import in all nine files.

The export-set value moved from `0fcaab82ed7d` to `c1118e1117ca`. Fixtures that used `SteamAPI_InitSafe` or
`SteamAPI_GetSteamInstallPath` as an x64-only example now use `SteamAPI_ReleaseCurrentThreadMemory`.

Live check: Play Portal through the bridge; it reaches its menu.

Still open: the scan listed these names as a miss before launch, and GameLib launched the game anyway.
`genI18nGateScope` A-17 fails on `ScriptsCard.tsx`, a file this change does not touch.

Passed live 2026-12-30: Portal (400) loaded past the crash and reached its menu.
