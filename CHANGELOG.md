# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]
## [0.34.0](https://github.com/baxter-society/shiv/compare/v0.33.1...v0.34.0) - 2026-12-24

### Features
- *(registry)* support sources/add, sources/install, and component plans ([#175](https://github.com/baxter-society/shiv/pull/175))
## [0.33.1](https://github.com/baxter-society/shiv/compare/v0.33.0...v0.33.1) - 2026-12-23

### Fixes
- *(complock)* disable mods, remove gameinfo.gi convars, and show toast on option toggle ([#171](https://github.com/baxter-society/shiv/pull/171))
## [0.33.0](https://github.com/baxter-society/shiv/compare/v0.32.2...v0.33.0) - 2026-12-21

### Features
- *(showcase)* add fframes 3D feature showcase & fix reorder truncation ([#140](https://github.com/baxter-society/shiv/pull/140))
- *(complock)* verify Ed25519 signatures, full part SHA-256, and monotonic revision ([#163](https://github.com/baxter-society/shiv/pull/163))
- *(settings)* reorganize Settings into 7 balanced tabs ([#165](https://github.com/baxter-society/shiv/pull/165))
- *(shiv-rune)* adopt anomaly-rune-ui, bump rune, and use rune::single_instance ([#167](https://github.com/baxter-society/shiv/pull/167))
## [0.32.2](https://github.com/baxter-society/shiv/compare/v0.32.1...v0.32.2) - 2026-12-15

### Fixes
- *(shiv-rune)* enable x11 feature ([#149](https://github.com/baxter-society/shiv/pull/149))
## [0.32.1](https://github.com/baxter-society/shiv/compare/v0.32.0...v0.32.1) - 2026-12-15

### Fixes
- *(complock)* persist Enhanced HUD++ selection and detect installed variant ([#146](https://github.com/baxter-society/shiv/pull/146))
## [0.32.0](https://github.com/baxter-society/shiv/compare/v0.31.0...v0.32.0) - 2026-12-15

### Features
- *(browse)* add WIPs section backed by GameBanana /Wip/Index ([#136](https://github.com/baxter-society/shiv/pull/136))
- *(installed)* add Open addons folder button to Installed header
- *(settings)* add Danger Zone to delete all mods or reset configs
- *(complock)* declutter Pack Studio into a single-column layout

### Fixes
- *(complock)* focus Shiv window when a hitsound builder upload arrives
- *(browse)* use generic "Open online" label for non-GameBanana mod links
## [0.31.0](https://github.com/baxter-society/shiv/compare/v0.30.0...v0.31.0) - 2026-12-13

### Features
- *(ui)* add modal/popover springs and reorder drag handle ([#108](https://github.com/baxter-society/shiv/pull/108))
- *(launch)* manage -condebug via Steam LaunchOptions ([#110](https://github.com/baxter-society/shiv/pull/110))
- *(screenshots,site)* automate release screenshots, themed showcase, and header theme picker
- add one-line installers, experimental macOS support, and expanded shiv CLI

### Fixes
- *(launch,rpc)* RPC-aware Launch Options sync and Discord IPC discovery ([#111](https://github.com/baxter-society/shiv/pull/111))
- *(ipc,linux)* focus existing window on second launch (closes #99) ([#114](https://github.com/baxter-society/shiv/pull/114))
- *(crosshair)* match Grimoire/Panorama 1:1 rasterization and game defaults ([#115](https://github.com/baxter-society/shiv/pull/115))
- *(ui)* improve contrast, accessibility, and hierarchy from UI/UX audit ([#126](https://github.com/baxter-society/shiv/pull/126))

### Performance
- *(memory)* trim catalog/thumbnail residency, wire Rune active trim, and expand Rust/memory guidelines ([#113](https://github.com/baxter-society/shiv/pull/113))
- catalog query prefilter, streaming parse, and hot-path allocation cuts ([#129](https://github.com/baxter-society/shiv/pull/129))
## [0.30.0](https://github.com/baxter-society/shiv/compare/v0.29.1...v0.30.0) - 2026-12-12

### Features
- *(ui,cli)* support mp1 share codes, .modprofile.json export/import, and vault stats

### Fixes
- *(ui)* key thumbnail placeholder and overlay elements in mod cards
## [0.29.1](https://github.com/baxter-society/shiv/compare/v0.29.0...v0.29.1) - 2026-12-11

### Fixes
- *(gameinfo)* align SearchPaths with Grimoire and DMM ([#94](https://github.com/baxter-society/shiv/pull/94))
## [0.29.0](https://github.com/baxter-society/shiv/compare/v0.28.0...v0.29.0) - 2026-12-11

### Features
- *(crosshair,repair)* port Grimoire studio, fix TopBar labels, and sign on-demand VData history ([#91](https://github.com/baxter-society/shiv/pull/91))
- *(config)* unify Config section with Gameinfo.gi, Autoexec.cfg, and Launch Options ([#93](https://github.com/baxter-society/shiv/pull/93))
## [0.28.0](https://github.com/baxter-society/shiv/compare/v0.27.1...v0.28.0) - 2026-12-11

### Features
- *(crosshair)* add selectable zoom levels and zoom backdrop with reticle
- *(ui)* add blinking Deadlock launch emblem, folder override hint, and macOS bundle
- upgrade Rune to 7415d795 and pre-1.0 codebase overhaul ([#88](https://github.com/baxter-society/shiv/pull/88))
## [0.27.1](https://github.com/baxter-society/shiv/compare/v0.27.0...v0.27.1) - 2026-12-11

### Fixes
- *(ui)* set minimum window size and add icon-only/responsive topbar
- *(ui)* polish sidebar width/height responsiveness and collapsed indicators
## [0.27.0](https://github.com/baxter-society/shiv/compare/v0.26.0...v0.27.0) - 2026-12-11

### Features
- *(updater,api,app)* add ETag checks, swap retries, cleanup, cancellation, and post-update notes

### Fixes
- *(crosshair)* pre-scale and WebP-compress embedded backdrops to stay under 25 MiB AppImage gate
## [0.26.0](https://github.com/baxter-society/shiv/compare/v0.25.0...v0.26.0) - 2026-12-11

### Features
- *(ui,core,app)* polish UI/settings, integrate changelog, persist CompLock previews, and improve profiles/IPC
## [0.25.0](https://github.com/baxter-society/shiv/compare/v0.24.1...v0.25.0) - 2026-12-11

### Features
- *(ui,core,api)* add design system, Settings kit, modal state machines, and workspace audit

### Fixes
- *(ui)* avoid unused ThemeId/FontChoice imports on non-Linux targets
## [0.24.1](https://github.com/baxter-society/shiv/compare/v0.24.0...v0.24.1) - 2026-12-10

### Fixes
- *(reorder)* keep relocated mods at their new position when locked
## [0.24.0](https://github.com/baxter-society/shiv/compare/v0.23.0...v0.24.0) - 2026-12-10

### Features
- *(complock)* use baxter-society/complock mirror with GitHub Releases fallback and PR-based watch
- *(complock)* point mirror endpoints to GitHub Pages and releases for .z downloads
## [0.23.0](https://github.com/baxter-society/shiv/compare/v0.22.0...v0.23.0) - 2026-12-10

### Features
- *(ui)* adopt 47 OpenCode themes, searchable theme picker, and font/Omarchy selector
- *(complock)* expand previews by default with prominent toggle bar and clearer wording
- *(installed)* unify store layout, drag-and-drop reorder dialog, position locks, filters, bulk actions, and GameBanana linking
- *(profiles,repair)* overhaul profiles and repair workflows with diffs, per-mod toggles, selective bulk actions, and conflict value previews
- *(sources)* sync safe descriptor updates and prompt user to review new origins

### Fixes
- *(main)* drop accidental unstaged sync_descriptor hunk from branch
## [0.22.0](https://github.com/baxter-society/shiv/compare/v0.21.0...v0.22.0) - 2026-12-10

### Features
- *(rpc,browse)* native Discord Rich Presence, Browse hero head icons, and screenshot fixes

### Fixes
- *(complock)* concurrent BuilderBridge, confirmation dialog, and restorable builder backups
