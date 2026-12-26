# The Shiv proof plan

Every rule this repository follows exists because a bug happened here. This
plan does the same for performance: Shiv will not be "as fast as" the webview
managers — it will be measurably faster by a margin, and every performance,
memory, dependency, or architecture decision has a proof that it is the best
available one. (See `docs/engineering-core.md` for the reusable core rules and
`docs/blood-best-practices.md` for Blood `v0.0.23` patterns.)

## The three laws of a decision

1. **A performance or architecture decision without a measurement is an
   opinion.** Before a design is accepted, alternative candidates are named and
   the measurement or benchmark that picked the winner is committed beside the
   code. Obvious choices say so in one line.
2. **The proof lives in the repository.** A claim like "this avoids the
   allocation" is a comment away from being wrong; a `@budget(max_heap_allocs: 0)`
   test, a `pkg/verify` invariant proof, a static guard, or a benchmark is not.
3. **The target is the gap, not the tie.** Each measured dimension names the
   competitor number and the margin Shiv holds over it (idle RSS/PSS, cold
   start, scroll frame budget, catalog search latency), and a regression that
   closes the margin fails the build.

## What "best" means, measured

| Dimension | Metric | Blood Instrument | Target / Margin to hold |
| --- | --- | --- | --- |
| Memory (idle) | PSS / RSS / `anon_kb` after catalog load | `shiv_platform.self_memory_stats()` (`/proc/self/smaps_rollup`) | Hold **< 150 MB** PSS loaded (pending Wave 4 `perf-bench`; Rust baseline `~140–156 MB` PSS vs DMM `752 MB` / Grimoire `594 MB`) |
| Memory (work) | `vm_hwm_kb` and post-`malloc_trim_zero()` RSS/PSS | `shiv_platform.self_memory_stats()` | Scrolling may not leak: post-scroll within **10 %** of loaded; Repair releases back |
| Start-up | cold/warm start → first mapped window | Wave 4 `perf-bench` on `lea` | **< 1.5 s** cold, **< 600 ms** warm (Rust baseline `45 ms` vs DMM `203 ms` / Grimoire `529 ms`) |
| Scroll | frame budget while flinging virtualized lists | `ui.Scene` + live frame probe on `lea` | **no frame > 16 ms** at 144 Hz (pending Wave 4) |
| Search | 14,000-mod filter/sort latency | `shiv_api` SoA `CatalogIndex` `--release` test | **`< 0.2 ms`** — **verified `0.021–0.032 ms`** in Wave 1 (`7fb60e9`) |
| Install | wall clock for bounded archive extraction & cancel | `shiv_platform` + `shiv_core` tests | Streaming single-pass write; zero double-writes; cancel **< 50 ms** |
| Binary | stripped binary size & Nix closure | `ls` / `nix build` | Pending Wave 4 Blood build (no optional codecs linked) |
| Battery | idle CPU over 60 s | cgroup `cpu.stat` on `lea` | Near-zero idle CPU; no polling loops or idle `< 10 s` wake timers |

Historical Rust/Rune, DMM, and Grimoire baselines are recorded in
`docs/perf-results.md` (with older baselines in `docs/perf-history.md`). Full
Blood `v0.0.23` hardware measurements on **lea** are pending Wave 4
(`perf-bench`).

## The proof obligations, by area

### Type checking, lints & capabilities (`blood`)

- **Zero warnings and zero suppressions.** Proof: `nix develop -c blood check`
  and `nix develop -c blood lint ...` with `blood-lint.json` pinned at
  `"allow": []`.
- **Minimal capabilities & FFI confinement.** Proof: `package.blood` declares
  only needed `caps`; `kv_parser` (`caps: []`), `vpk_parser`, `source2`, and
  `shiv_api` are pure Blood (zero FFI). `shiv_platform` isolates all C FFI
  (`platform_shim.c`) and requires `allow_ffi: true` on every dependent.

### Zero-alloc & invariants (`blood test` + `pkg/verify`)

- **Hot helpers do not allocate.** Proof: `@budget(max_heap_allocs: 0)` tests
  across core/API/overlay hot paths.
- **Wave 1 verified (`69/69` tests):**
  - `kv_parser`: `27/27` (tokenizer limits, Valve conditions, comment/order
    roundtrip, diff engine, `gameinfo.gi`).
  - `vpk_parser`: `8/8` (v1/v2 parsing, CRC32/XXH64/SHA-256, extraction).
  - `source2`: `8/8` (pure-Blood `std.compress.zstd` + `pkg/lz4` KV3 v1–v5,
    `Resource`, `pack_directory`, `material_repair`, `VpkArchive`).
  - `shiv_platform`: `11/11` (bounded `libarchive` traversal/symlink/zip-bomb
    rejection, `open_url` scheme allowlist, atomic write, `reflink_or_copy`,
    `AF_UNIX` IPC + Discord framing, `self_memory_stats`, Omarchy parser).
  - `shiv_api`: `15/15` (Minisign + raw Ed25519 + NIST SHA-256 vectors, URL
    userinfo/downgrade/hop-cap/byte-ceiling security tests, streaming catalog
    roundtrip, 14k-mod SoA `CatalogIndex` correctness + `0.021–0.032 ms`
    latency, GameBanana, native `ComponentPlan`, GitHub Releases, Deadlock
    assets, Deadlocker, crosshair codes).
- **Hermetic filesystem tests.** Proof: tests create and clean up their own
  temp directories via `std.r#test.TempDir` (never shared fixed paths or live
  user config directories).

### UI thread & visual verification (`shiv_ui` + `pkg/ui`)

- **Nothing blocks the UI event loop.** Proof: `shiv_tool guards` *(planned
  Wave 4)* scans `shiv_ui` view/widget/theme modules for filesystem, process,
  HTTP/TLS, archive, C FFI, and `sleep` calls.
- **Virtualized rows stay O(1) and wake-free at rest.** Proof: memoized lists
  (`v.col_rev` / `v.list`) over shared `CatalogIndex` slabs; decorative
  animations settle to a zero-wake resting state.
- **UI correctness without a display server.** Proof: headless `ui.Scene`
  tests and `./target/shiv --scene <name> --headless-render <png>` captures
  (see `docs/screenshots.md`).

### Trust boundaries & signatures

- **Archives & local paths:** `shiv_platform/archive.blood` + `platform_shim.c`
  reject `..`, absolute/drive paths, control chars, symlinks, hardlinks, FIFOs,
  devices, sockets, oversize entry counts, and oversize streamed bytes.
- **HTTP/TLS & redirects:** `shiv_api/http.blood` disables unsafe redirects
  (`MAX_REDIRECTS = 5`), enforces explicit byte ceilings on every buffered and
  streaming read loop, rejects userinfo (`user:pass@`), and rejects HTTPS→HTTP
  downgrades.
- **Cryptographic verification:** `shiv_api/signature.blood` verifies Minisign
  (`std.crypto.ed25519` + `std.crypto.blake2b`), raw Ed25519, and SHA-256
  before accepting release binaries or CompLock pack data.
- **Pak slots & `InstallPermit`:** `shiv_core/pak_slot.blood` keeps raw
  file-only listing private; `InstallGuard` mints `InstallPermit` required for
  pak renames and slot allocations.

### Justified native dependencies

- **`libarchive` + `zlib`** (`blood/shiv_platform/package.blood`): needed for
  `.7z`, `.rar`, `.rar5`, `.tar`, and raw-DEFLATE CompLock parts with bounded
  streaming extraction.
- **Pure-Blood `std.compress.zstd` + `std.hash.crc32` + `pkg/lz4`**: eliminated
  any `libzstd` C dependency from `blood/source2`.
- **Optional Mod Foundry codecs excluded:** `symphonia`, `bcdec_rs`,
  `intel_tex_2`, `meshopt`, and `texture2ddecoder` are not linked into shipped
  Shiv.
- **`vdata-history.bin.lzma2`** (~5.4 MiB): downloaded on demand from the
  rolling `repair-data` release, Minisign-verified against `UPDATE_PUBLIC_KEY`,
  and cached locally rather than embedded in the binary.

## The review protocol

1. **Naming pass.** Queries and constructors name what they return;
   side-effecting functions carry a verb; types name the concept.
2. **Comment pass.** No "what" inline comments, section banners, or
   commented-out code. Inline comments are restricted to 1–2 lines of
   non-obvious **why**. Doc comments state contracts on public items.
3. **Outcome & purpose pass.** Minimal visibility, early returns for refusals,
   nesting `<= 3` deep, explicit `enum` state machines, no magic numbers.
4. **Proof & boundary pass.** Performance/architecture choices cite
   alternatives and measurements; trust boundaries have explicit hermetic
   tests.
5. **Rules pass.** `blood check`, `blood lint` (`"allow": []`), `blood test`,
   and (Wave 4) `shiv_tool guards` all exit green inside `nix develop`.

## Verification & PR notes

Keep PR notes concise and signal-only: list the concrete proof or checks that
ran (tests, guards, headless renders, or measurements). Include speed, memory,
or binary-size numbers only when the change affects hot paths, dependencies,
memory, or build profiles.
