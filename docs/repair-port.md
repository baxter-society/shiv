# Repair engine port

The repair engine originated in Deadlock Mod Manager (GPL-3.0),
`apps/desktop/src-tauri/src/mod_manager/` at commit `aeca8fa7`, alongside
`packages/source2-model` for decoding compiled Source 2 resources.

In Shiv's workspace:
- **Blood `v0.0.23` rewrite (active on `feat/blood-rewrite`):**
  - `blood/source2/` *(Wave 1 done, `9a9a1f3`, 8/8 tests)* — pure Blood
    (zero FFI) port of the shipped `default-features = false` subset of
    `vpkmanager` + `source2-model`, using `std.compress.zstd`,
    `std.hash.crc32`, and vendored `pkg/lz4`.
  - `blood/shiv_repair/` *(Wave 2 in progress)* — Blood port of
    `crates/shiv-repair/src/**` (`mod_health`, `vdata_history`,
    `localization_overlay`, `repair_backup`, `api`).
- **Rust reference (read-only until Phase 5):** `crates/shiv-repair/` and
  `crates/source2-model/`.

## What was copied from upstream DMM

| Upstream DMM path | Rust reference path | Blood target path |
| --- | --- | --- |
| `mod_manager/mod_health.rs` | `crates/shiv-repair/src/mod_health.rs` | `blood/shiv_repair/` |
| `mod_manager/vdata_history.rs` | `crates/shiv-repair/src/vdata_history.rs` | `blood/shiv_repair/` |
| `mod_manager/localization_overlay.rs` and `localization_overlay/` | `crates/shiv-repair/src/localization_overlay{.rs,/}` | `blood/shiv_repair/` |
| `mod_manager/repair_backup.rs` | `crates/shiv-repair/src/repair_backup.rs` (rewritten) | `blood/shiv_repair/` |
| `src-tauri/assets/vdata-history.bin` | `crates/shiv-repair/assets/vdata-history.bin.lzma2` (packed by `scripts/pack_vdata_history.py`, signed & published to `repair-data`, cached on demand) | On-demand cache via `shiv_api` + `pkg/xz` |
| `src-tauri/assets/localization-history.bin` (+ `.md`), `hero-model-bindings.json` | `crates/shiv-repair/assets/` | `blood/shiv_repair/` data |
| `packages/source2-model` | `crates/source2-model` | `blood/source2/` *(done, pure Blood)* |

## Blood `source2` Wave 1 port notes (`9a9a1f3`)

- **Zero FFI required:** Blood `v0.0.23`'s `std.compress.zstd` (`decompress` +
  `scan_frame` prefix handling trailing `0xFFEEDD00` after v5 ZSTD blob frames),
  `std.hash.crc32`, and vendored `pkg/lz4` (`decompress_block_slice_at`) cover
  everything shipped Shiv needs without linking `libzstd`.
- **Included modules:** `error`, `bytes_util`, `kv3_types`, `kv3_reader`,
  `kv3_writer`, `kv3_rewrap`, `kv3_patch`, `resource`, `resource_id`, `pack`
  (`pack_directory`), `material_repair`, `mesh_edit` (`hide_draw_calls`),
  `audio` (`VsndParams`, `is_mp3`, `mp3_params`), `preview_report`, and
  `vpk_extract` (`VpkArchive`).
- **Intentionally omitted optional features:** `audio-edit` (`symphonia`),
  `texture-edit` (`bcdec_rs`, `intel_tex_2`, `rayon`, `image`), and
  `source2-model/full` (`meshopt`, `texture2ddecoder`).

## Key Rust-port adaptations (preserved in Blood)

- `ts-rs` derives and Tauri progress events removed; progress flows via explicit
  callbacks.
- `RepairError` keeps only the variants the engine uses (`Io`, `ModInvalid`,
  `InvalidInput`, `BackupCreationFailed`, `BackupRestoreFailed`) with honest
  messages.
- `repair_backup` targets Shiv's addons layout with bare VPK names (paths
  rejected) and rollback of created files.
- Issue #24 repair false-positive fixes preserved: editor-only
  `AttachmentCameraData` treated as optional at runtime when
  `CitadelCameraSettings_t` and required camera attachment points are present;
  missing legacy `.vnmgraph` warnings treated as informational when active NM
  dependency closure resolves cleanly (`HEALTH_RULES_REVISION = 11`,
  `REPAIR_REVISION = 41`).

## Shiv API contract (`analyze` / `apply` / `restore_last`)

- **`analyze(paths, build_id)`** — read-only health scan of every installed
  mod (enabled or disabled) returning `Works`, `Fixable`, `NeedsUpdate`,
  `Fixed`, or `NotChecked`, a summary line, per-repair explanations, and
  remaining problems.
- **`apply(paths, mods)`** — refuses while the game runs; builds one overlay
  package in `game/citadel/shiv_repair/pak01_dir.vpk` with receipt
  (`shiv-repair.json`) and learned data (`observed-history.bin`); inserts
  `Game citadel/shiv_repair` directly before `Game citadel/addons` in
  `gameinfo.gi` without modifying mod VPKs. Backs up replaced/removed files
  under `addons/.shiv/repair-backups/` (`repair.json`, version 2) and rolls
  back on write failure. An empty `mods` list removes the package after backup.
- **`restore_last(paths)`** — refuses while the game runs; restores the most
  recent backup set (bytes, permissions, mtime) and marks it `restored-...` so
  repeated calls walk backward through history.
- **`overlay_state(paths)`** — reports whether the overlay package still
  matches installed mods and game build.

## Staying current

`docs/upstream.json` records the upstream commit and copied paths. After
porting upstream changes, update `commit` (and re-run
`scripts/pack_vdata_history.py` if `vdata-history.bin` changed; pushing the
updated `vdata-history.bin.lzma2` to `main` triggers
`.github/workflows/vdata-history.yml` to Minisign and publish it to the
rolling `repair-data` release).
