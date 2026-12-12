# Systems-Rust & Memory Best Practices

Engineering reference companion to [`AGENTS.md`](../AGENTS.md) and [`docs/engineering-core.md`](engineering-core.md) (`Exemplar`). Apply across all first-party crates (`shiv-rune`, `shiv-app`, `shiv-core`, `shiv-api`, and Shiv-owned modules in `shiv-repair`).

## 1. Compile speed, codegen & binary size

- **De-monomorphize generic entrypoints (`momo` inner-function split):** Keep `pub fn` generic wrappers (`impl Into<String>`, `impl AsRef<Path>`, `impl Into<Box<str>>`) to a 1–3 line `#[inline]` shell that converts arguments up front and delegates to a private non-generic function whenever the body is `>= 15` lines. Conversely, mark tiny non-generic cross-crate leaf getters `#[inline]`.
- **Erase chunked I/O sinks and non-SIMD visitors (`&mut dyn Read` / `&mut dyn Write` / `&mut dyn FnMut`):** Delegate generic `<R: io::Read, W: io::Write>` readers/writers and tree walkers to `&mut dyn io::Read`, `&mut dyn io::Write`, or `&mut dyn FnMut(...)` over buffered chunks (`>= 64 B`). Keep tight per-pixel or per-byte SIMD loops monomorphic.
- **Outline cold paths (`#[cold] #[inline(never)]`) and restrain `#[inline(always)]`:** Move error construction, formatting, cache misses, and slow fallbacks into `#[cold] #[inline(never)]` helpers so hot fast paths keep compact prologues. Reserve `#[inline(always)]` for tiny leaf primitives (`<= 10` lines, zero formatting/allocation).
- **Propagate panic blame with `#[track_caller]`:** Annotate invariant helpers and custom indexers with `#[track_caller]` so precondition failures cite the caller site.

## 2. Memory layout, DST freezing & ownership

- **Keep hot `Result<T, E>` `<= 16 B` and struct layouts tight:** Box cold multi-field error variants (`ModProfileError`, `InstallError`, etc.) and lock hot DTO/row types with compile-time `#[cfg(target_pointer_width = "64")] const _: () = assert!(std::mem::size_of::<T>() <= N);` assertions (`ModDto`, `Sidecar`, `RowMeta`).
- **Freeze immutable tails to single-allocation DSTs (`Box<str>`, `Box<[T]>`, `Arc<[T]>`) and pack inline values:** Avoid `Arc<Vec<T>>` / `Arc<String>` double-allocations and dead capacity words on read-only catalog/index structures (`CatalogBundle::mods: Arc<[ModDto]>`, `id_order: Arc<[u32]>`). Pack short bounded display strings inline (`ShortDate` `[u8; 15]` vs 14,044 heap `Box<str>`s) and use `Option<NonZeroU32>` where 4-byte niches save padding.
- **Reuse workhorse buffers (`clone_from` / `clone_into`) with `shrink_to` hysteresis:** Avoid dropping warm capacity on repeated refreshes; instead reuse existing capacity via `clone_from` / `clone_into` and release oversized transient spikes back to a sensible floor (`shrink_index_scratch` / `shrink_to`).
- **Steal ownership (`std::mem::take` / `swap`) and compact in place:** Drain vectors/queues in `O(1)` with `std::mem::take`, compact `&mut Vec<T>` in place with `Vec::retain`, use `VecDeque` instead of `Vec::remove(0)`, and split disjoint borrows instead of cloning collections.
- **Defer allocating fallbacks with `_else` combinators:** Prefer `.unwrap_or_else(...)`, `.ok_or_else(...)`, `.map_or_else(...)`, and `.or_else(...)` whenever the fallback allocates, formats, or scans.
- **Derive repeatable values when cheap:** Do not duplicate thousands of strings onto long-lived row metadata (`thumb_url`) when zero-copy `Cow<'_, str>` derivation (`thumb_url_cow`) borrows the already-resident string on the common case.

## 3. Strings, UTF-8 & Serde

- **Bypass `format!` on lookup keys and hot builders:** Key maps/caches with tuples `(a, b)` or pre-reserved strings (`push_str`) rather than `format!("{a}:{b}")`, and use tiny stack `Display` adapters or inline `[u8; N]` buffers where output bounds are static.
- **Use ASCII fast paths (`is_ascii` / `eq_ignore_ascii_case`) with exact Unicode parity:** Branch on `is_ascii()` when human text needs case-insensitive matching (`shiv_api::query`) rather than calling `.to_lowercase()` unconditionally, and skip lowercased copies of non-ASCII text that contains no Unicode case-folding characters (`DESC_UTF8_ASCII_CASE`).
- **Single-scan `Cow<'_, str>` over chained `.replace()` and `.split().collect()`:** Return `Cow::Borrowed` when no substitution is needed; use `split_once`, `strip_prefix`, and byte-index slices instead of `.split().collect::<Vec<_>>()`.
- **Stream Serde I/O:** Use `serde_json::to_writer` into `BufWriter` (with explicit `.flush()?`) for catalog/profile writes and `T::deserialize(&val)` instead of `serde_json::from_value(val.clone())`. Only use `#[serde(borrow)]` on transient parsers that do not retain references across multi-MB buffers.

## 4. Loops, hashing, concurrency & I/O

- **Eliminate inner bounds checks:** Rebind slice prefixes before hot loops or iterate via `.chunks_exact(...)` / iterators instead of repeated `buf[i]` indexing.
- **Choose hashers intentionally:** Use `rustc_hash::{FxHashMap, FxHashSet}` (or sorted `Arc<[u32]>` binary search for read-only IDs) for trusted internal maps, and standard `HashMap` (`SipHash 1-3`) for untrusted network/JSON/CLI keys. Prefer `.entry(...)` single-probe lookups over `contains_key` + `insert`.
- **Use `sort_unstable*` and `select_nth_unstable*` on total orders:** Stable `sort*` allocates `O(N)` scratch; use `sort_unstable*` with explicit tie-breakers (`a.id.cmp(&b.id)` -> `a_idx.cmp(&b_idx)`) and `O(N)` `select_nth_unstable*` for top-`K`/LRU evictions (`ThumbPixels::retain_recent`).
- **Hoist launch flags and static tables:** Cache immutable `std::env::var_os` probes in `OnceLock` and keep fixed lookup tables as `const` slices or sorted arrays.
- **Rust 2024 lock discipline & off-UI heavy drops:** Always bind `.lock()` / `.read()` / `.write()` into standalone `let` statements outside `if let` / `while let` / `match` headers so temporaries drop at `;`. Never run I/O or multi-MB `Drop` cascades under locks or on the UI thread; swap out and pass heavy retired bundles/pixel caches to `crate::drop_off_ui`.
- **Zero-stat directory scans:** Use `DirEntry::file_type()` in `fs::read_dir` and enforce untrusted path/symlink boundaries (`shiv_core::fs_util`). Note `write!(...).ok()` is required instead of `let _ = write!(...)` (`scripts/check_guards.py`).

## 5. Unsafe & strict pointer provenance

- **Keep `unsafe` strictly confined and documented:** Every `unsafe` block carries a concise 1–2 line `// SAFETY:` invariant proof (`unsafe_op_in_unsafe_fn = "deny"`, `undocumented_unsafe_blocks = "deny"`).
- **Preserve pointer provenance:** Never cast pointers through `usize`. Use `.addr()`, `.with_addr()`, `.wrapping_byte_add()`, `ptr::from_ref`, `ptr::from_mut`, `ptr::null_mut()`, and `&raw const` / `&raw mut` place projections for `MaybeUninit`/FFI slots; read packed/unaligned wire data with `ptr::read_unaligned`; use `*mut u8` rather than `*mut bool` for C bool out-params; wrap OS descriptors (`OwnedFd`) in RAII immediately before any fallible call.

## 6. Rune memory, lifecycle & layers

- **Wire Rune's 3-tier memory reclaim cadence:**
  1. `App::on_active_trim` (~30 s sustained active drawing): shed stale off-screen caches, trim `ThumbPixels::retain_recent`, and trim front-end C/OS heaps off the UI thread (`spawn_background`).
  2. `App::on_rest` (10 s idle, or immediate `GiveBackAll` when hidden/occluded): drop inactive screen caches, trim thumbnails aggressively (`REST_VISIBLE_THUMB_KEEP` / `REST_HIDDEN_THUMB_KEEP`), and compact backend heaps off the UI thread (`compact_heap_at_rest`: `HeapOptimizeResources` + `HeapCompact(GetProcessHeap(), 0)` on Windows via `SegmentHeap` manifest, `malloc_trim(0)` on glibc).
  3. `App::on_memory_warning` + `Tx::request_cold_trim`: immediate emergency shed.
  Pair with `rune::task::on_idle(release_freed_memory)` and `drop_off_ui` (`rune::task::queue("bg-drop", ...)`) so large frees never stall UI frames or leave worker arenas un-trimmed.
- **Budget idle timers:** Never leave an unbounded recurring `tx.wake_after(< 10s)` timer running on an idle foreground window (it blocks Rune's `REST_AFTER = 10 s` timer indefinitely). Gate decorative timers to a finite count per focus/screen visit and enter a zero-wake resting state cleanly (`EyeBlink::Resting`).
- **Minimize offscreen GPU passes & verify accounting:** Avoid zero-radius `.clip_rounded(0.0)` (use `.clip_soft(0.0)`), redundant outer `.clip_rounded(...)` intersecting inner rounded clips, container `.opacity(...)` on single-ink controls, and persistent `.backdrop_blur()`. Track retained Rust-heap caches with `procwatch::Gauge::heap` (never `Gauge::new` for Rust heap bytes) and verify real savings with OS-native private memory (`RssAnon` + `AnonHugePages` on Linux, `Private WS` on Windows, `phys_footprint` on macOS).
