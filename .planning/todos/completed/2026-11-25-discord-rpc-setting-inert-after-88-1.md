---
created: 2026-11-26T12:00:00.000Z
title: "The DiscordRPC settings toggle does nothing now that Discord presence is gone"
area: settings
files:
  - src/frontend/screens/Settings/components/DiscordRPC.tsx (the toggle, bound to the `discordRPC` setting)
  - src/frontend/screens/Settings/components/index.ts:19 (its export)
  - src/frontend/screens/Settings/sections/GeneralSettings/index.tsx:8,50 (where it renders)
  - src/common/types.ts:155 (`discordRPC` on the app settings)
  - src/common/types/ipc/settingsSchema.ts:160 (`discordRPC: z.boolean()`)
severity: minor
platform: any
ready: code
---

## Problem

Discord presence was dropped by the operator decision of 2026-11-17 (the 82 amendment): 88.1 deleted
`constructAndUpdateRPC` and did not port it, and 88.1-19 removed the `@xhayper/discord-rpc` package once nothing
imported it. The Settings toggle for it (`DiscordRPC.tsx`, bound to the `discordRPC` setting) is still rendered, so a
user can switch it on and nothing happens.

## Solution

Remove or hide the toggle with the settings UI: delete `DiscordRPC.tsx` and its two references, then decide whether
the `discordRPC` key leaves `AppSettings` and `settingsSchema.ts` (it is persisted in existing `config.json` files and
is in the generated IPC schema snapshot, so a removal regenerates `ipcSchemaSnapshot.json` and needs the settings
parity test, `settingsParity.test.ts`, updated). The translation key for the label goes with it.

## Resolution

Closed by quick 261128-tpe.

1. The toggle, its barrel export and its use in General settings were removed (`d855667eb`), together with the i18n
   gate-scope entries. The two fork-owned English strings (`settings.discordPresence`, `settings.discordPresenceHelp`)
   were dropped from `public/locales/en/gamelib.json` and the gamelib presence baseline was re-recorded by its writer,
   22416 -> 22320 pairs (`4bce14f54`).
2. The `discordRPC` key stays declared in `AppSettings` and `appSettingsSchema` (commented as retired, `76ed12fb7`):
   dropping it would make the Rust v1 -> v2 strip delete it from older configs, which would then stop matching the
   recorded TS-oracle outputs in `tests/fixtures/corpus-expected` that carry the key and cannot be re-recorded.
3. The Heroic-era upstream `discordRPC` string in `public/locales/*/translation.json` was left in place, per the
   i18n churn guard and D-03 `keepRemoved: true`.
