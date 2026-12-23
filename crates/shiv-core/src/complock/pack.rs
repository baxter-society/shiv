//! Live CompLock pack loading, mirror/artifact verification, disk cache, and baked fallback.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::perf::ConfigEntry;

use super::inspect::{
    InstalledHudVariant, identify_hud_revision_in, last_slot_in, published_for_title_in,
    published_in, release_for_in, updated_date_in,
};
use super::types::{
    Choice, EnhancedHud, EstScale, Fov, GameinfoCard, Group, Hud, PackOption, Pak, Part,
    PreviewPic, PreviewShot, RawArtifact, RawBase, RawChoice, RawDoc, RawEstScale, RawGroup,
    RawOption, RawPak, baked_model,
};
use super::unpack::sha_hex;
use super::watch::named_paks_from;
use super::{
    ARTIFACT_ENHANCED_HUD_URL, ARTIFACT_META_URL, ARTIFACT_PACK_URL, ARTIFACT_SCHEMA,
    ARTIFACT_SIG_URL, ENHANCED_CACHE_FILE, ENHANCED_HUD_URL, GAMEINFO, HUD_ID, MAX_ENHANCED_BYTES,
    MAX_META_BYTES, MAX_PACK_BYTES, MAX_SIG_BYTES, MIRROR_META_URL, MIRROR_PACK_URL,
    MIRROR_SIG_URL, MOD_PREFIX, MODEL_LEVEL, OPTIONS, PACK_APP_VERSION, PACK_CACHE_FILE,
    PACK_META_CACHE_FILE, PACK_REFRESH, PACK_SIG_CACHE_FILE, UPSTREAM_PUBLIC_KEY_B64, entries_of,
    fetched, game,
};

/// The pack data resolved: the paks an option, choice or base names are
/// looked up in the site's files list.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct PackData {
    pub(super) est_scale: Option<EstScale>,
    pub(super) hud: Option<Hud>,
    pub(super) gameinfo: Option<GameinfoCard>,
    pub(super) groups: Vec<Group>,
    pub(super) options: Vec<PackOption>,
}

pub(super) fn pack_data() -> &'static PackData {
    &baked_pack_cell().data
}

pub(super) fn parse_pack(text: &str) -> Option<PackData> {
    let raw: RawDoc = serde_json::from_str(text).ok()?;
    Some(pack_from_raw(&raw))
}

fn pack_from_raw(raw: &RawDoc) -> PackData {
    build_pack_data(
        raw.est_scale.as_ref(),
        &raw.base,
        &raw.group,
        &raw.option,
        &raw.files,
    )
}

#[allow(
    clippy::too_many_lines,
    reason = "maps raw CompLock artifact tables to typed runtime structs in one pass"
)]
fn build_pack_data(
    raw_est_scale: Option<&RawEstScale>,
    raw_base: &[RawBase],
    raw_group: &[RawGroup],
    raw_option: &[RawOption],
    raw_files: &BTreeMap<String, RawPak>,
) -> PackData {
    let pak = |name: &Option<String>, extra: &[String]| {
        let mut names: Vec<&str> = Vec::new();
        if let Some(n) = name.as_deref() {
            names.push(n);
        }
        for e in extra {
            if !names.contains(&e.as_str()) {
                names.push(e.as_str());
            }
        }
        let mut title: Option<String> = None;
        let mut parts: Vec<Part> = Vec::new();
        let mut seen_parts = BTreeSet::new();
        for n in names {
            let Some(p) = raw_files.get(n) else {
                continue;
            };
            if title.is_none() {
                title = Some(p.title.clone());
            }
            for part in &p.parts {
                if seen_parts.insert(part.name.clone()) {
                    parts.push(Part {
                        name: part.name.clone(),
                        size: part.size,
                        crc: part.crc,
                        csize: part.csize,
                        sha256: part
                            .sha256
                            .as_deref()
                            .map(|s| s.trim().to_ascii_lowercase())
                            .filter(|s| !s.is_empty()),
                        urls: part.url.clone(),
                    });
                }
            }
        }
        title.map(|t| Pak { title: t, parts })
    };
    let choice = |c: &RawChoice| Choice {
        id: c.id.clone(),
        title: c.title.clone(),
        text: c.text.clone(),
        warn: c.warn.clone(),
        avg: c.avg.clone(),
        low: c.low.clone(),
        est_avg: c.est_avg.clone(),
        est_low: c.est_low.clone(),
        poster: c.clip.as_ref().and_then(|clip| clip.poster.clone()),
        clip_webm: c.clip.as_ref().and_then(|clip| clip.webm.clone()),
        clip_mp4: c.clip.as_ref().and_then(|clip| clip.mp4.clone()),
        flag: c.flag.clone(),
        default: c.default,
        pak: pak(&c.pak, &c.paks),
        convars: c.gameinfo.clone(),
        off_convars: c.gameinfo_off.clone(),
    };
    let hud = raw_base.iter().find(|b| !b.choice.is_empty());
    let gameinfo = raw_base.iter().find(|b| b.fov.is_some());
    PackData {
        est_scale: raw_est_scale.map(|s| EstScale {
            n: s.n,
            avg: s.avg,
            low: s.low,
        }),
        hud: hud.map(|h| parse_hud(h, &pak, &choice)),
        gameinfo: gameinfo.map(parse_gameinfo),
        groups: raw_group
            .iter()
            .map(|g| Group {
                id: g.id.clone(),
                title: g.title.clone(),
                text: g.text.clone(),
            })
            .collect(),
        options: raw_option
            .iter()
            .map(|o| PackOption {
                id: o.id.clone(),
                group: o.group.clone(),
                title: o.title.clone(),
                by: o.by.clone(),
                link: o.link.clone(),
                link_text: o.link_text.clone(),
                avg: o.avg.clone(),
                low: o.low.clone(),
                est_avg: o.est_avg.clone(),
                est_low: o.est_low.clone(),
                default_on: o.on,
                text: o.text.clone(),
                how: o.how.clone(),
                warn: o.warn.clone(),
                before: o.before.clone(),
                after: o.after.clone(),
                before_label: o.before_label.clone(),
                after_label: o.after_label.clone(),
                split: o.split,
                pics: o
                    .pics
                    .iter()
                    .map(|p| PreviewPic {
                        src: p.src.clone(),
                        caption: p.caption.clone(),
                        alt: p.alt.clone(),
                    })
                    .collect(),
                updated: o.updated.clone(),
                flag: o.flag.clone(),
                included: o.included.clone(),
                pak: pak(&o.pak, &o.paks),
                convars: o.gameinfo.clone(),
                off_convars: o.gameinfo_else.clone(),
                off_comment_convars: o.gameinfo_off.clone(),
                choices: o.choice.iter().map(&choice).collect(),
            })
            .collect(),
    }
}

type PakLookup<'a> = dyn Fn(&Option<String>, &[String]) -> Option<Pak> + 'a;

fn parse_hud(hud: &RawBase, pak: &PakLookup<'_>, choice: &dyn Fn(&RawChoice) -> Choice) -> Hud {
    Hud {
        id: hud.id.clone(),
        title: hud.title.clone(),
        by: hud.by.clone(),
        link: hud.link.clone(),
        link_text: hud.link_text.clone(),
        text: hud.text.clone(),
        avg: hud.avg.clone(),
        low: hud.low.clone(),
        updated: hud.updated.clone(),
        choice_label: hud.choice_label.clone(),
        default_pak: pak(&hud.pak, &hud.paks),
        variants: hud
            .variants
            .iter()
            .filter_map(|(flag, name)| pak(&Some(name.clone()), &[]).map(|p| (flag.clone(), p)))
            .collect(),
        choices: hud.choice.iter().map(choice).collect(),
        shots: hud
            .shots
            .iter()
            .filter_map(|s| {
                let src = s
                    .src
                    .clone()
                    .or_else(|| s.clip.as_ref().and_then(|c| c.poster.clone()))?;
                Some(PreviewShot {
                    area: s.area.clone(),
                    src,
                    title: s.title.clone(),
                    caption: s.caption.clone(),
                    alt: s.alt.clone(),
                })
            })
            .collect(),
    }
}

fn parse_gameinfo(b: &RawBase) -> GameinfoCard {
    GameinfoCard {
        id: b.id.clone(),
        title: b.title.clone(),
        by: b.by.clone(),
        link: b.link.clone(),
        link_text: b.link_text.clone(),
        text: b.text.clone(),
        avg: b.avg.clone(),
        low: b.low.clone(),
        updated: b.updated.clone(),
        convars: b.gameinfo.clone(),
        fov: b.fov.as_ref().map(|f| Fov {
            cvar: f.cvar.clone(),
            default: f.default.clone().unwrap_or_default(),
            from: f.from,
            to: f.to,
            by: f.by,
            src: f.src.clone(),
            src_at: f.src_at,
            alt: f.alt.clone(),
        }),
    }
}

/// Where a [`PackLoad`] came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackOrigin {
    /// The published artifact, just now.
    Live,
    /// The last adopted artifact, kept in the shiv cache.
    Cache,
    /// The `include_str!` copies shipped with this build.
    Baked,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Compatibility {
    Adopted,
    Waiting { requires_shiv: Option<String> },
    AppMinExceeded,
}

const fn default_artifact_model() -> u64 {
    1
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct ArtifactMeta {
    schema: u64,
    #[serde(default = "default_artifact_model")]
    model: u64,
    #[serde(default)]
    requires_shiv: Option<String>,
    game: String,
    #[serde(default)]
    revision: Option<u64>,
    fetched: String,
    #[serde(default)]
    source: String,
    source_sha256: String,
    #[serde(default)]
    release_tag: Option<String>,
}

/// One resolved pack: the options, the `gameinfo` text, and compatibility
/// state (`app_min`, `schema`, and `model`).
#[derive(Debug, Clone, PartialEq)]
pub struct PackLoad {
    origin: PackOrigin,
    compat: Compatibility,
    game: String,
    revision: Option<u64>,
    fetched: String,
    source_sha256: String,
    release_tag: Option<String>,
    gameinfo_text: String,
    data: PackData,
    entries: Arc<[ConfigEntry]>,
    enhanced_hud: Option<EnhancedHud>,
}

impl PackLoad {
    /// Where this pack was read from.
    #[must_use]
    pub fn origin(&self) -> PackOrigin {
        self.origin
    }

    /// The pack's `app_min` is a number greater than [`PACK_APP_VERSION`].
    #[must_use]
    pub fn too_old(&self) -> bool {
        matches!(self.compat, Compatibility::AppMinExceeded)
    }

    /// The published artifact has a newer `schema` or `model` than this build supports,
    /// so Shiv stayed on its last compatible data.
    #[must_use]
    pub fn waiting(&self) -> bool {
        matches!(self.compat, Compatibility::Waiting { .. })
    }

    /// The first Shiv release version known to support the waiting artifact's
    /// `model`, or `None` while no release has tagged support yet.
    #[must_use]
    pub fn requires_shiv(&self) -> Option<&str> {
        match &self.compat {
            Compatibility::Waiting { requires_shiv } => requires_shiv.as_deref(),
            Compatibility::Adopted | Compatibility::AppMinExceeded => None,
        }
    }

    /// Whether the UI should show [`UPDATE_NEEDED`]: always when `app_min`
    /// exceeds [`PACK_APP_VERSION`], and when waiting on a newer `model` only
    /// once `requires_shiv` is set and `release_ready(requires_shiv)` holds.
    #[must_use]
    pub fn needs_update(&self, release_ready: impl FnOnce(&str) -> bool) -> bool {
        match &self.compat {
            Compatibility::Adopted => false,
            Compatibility::AppMinExceeded => true,
            Compatibility::Waiting { requires_shiv } => {
                requires_shiv.as_deref().is_some_and(release_ready)
            }
        }
    }

    /// The game build the settings were crafted for.
    #[must_use]
    pub fn game(&self) -> &str {
        &self.game
    }

    /// Monotonic upstream feed revision, when carried by a signed pack.
    #[must_use]
    pub fn revision(&self) -> Option<u64> {
        self.revision
    }

    /// When this copy was fetched, as `YYYY-MM-DD`.
    #[must_use]
    pub fn fetched(&self) -> &str {
        &self.fetched
    }

    /// SHA-256 hex digest of the pack-data payload this copy came from.
    #[must_use]
    pub fn source_sha256(&self) -> &str {
        &self.source_sha256
    }

    /// Mirror GitHub release tag associated with this pack snapshot, if present.
    #[must_use]
    pub fn release_tag(&self) -> Option<&str> {
        self.release_tag.as_deref()
    }

    /// The site's options, in the order the pack data lists them.
    #[must_use]
    pub fn options(&self) -> &[PackOption] {
        &self.data.options
    }

    /// The pack's group headings, in the site's order.
    #[must_use]
    pub fn groups(&self) -> &[Group] {
        &self.data.groups
    }

    /// The HUD++ base, when the pack data has one.
    #[must_use]
    pub fn hud(&self) -> Option<&Hud> {
        self.data.hud.as_ref()
    }

    /// Side-by-side Enhanced HUD++ catalog fetched from the mirror, when available.
    #[must_use]
    pub fn enhanced_hud(&self) -> Option<&EnhancedHud> {
        self.enhanced_hud.as_ref()
    }

    /// Attach or replace the side-by-side Enhanced HUD++ catalog on this pack load.
    #[must_use]
    pub fn with_enhanced_hud(mut self, enhanced: Option<EnhancedHud>) -> Self {
        self.enhanced_hud = enhanced;
        self
    }

    /// The gameinfo card, when the pack data has one.
    #[must_use]
    pub fn gameinfo_card(&self) -> Option<&GameinfoCard> {
        self.data.gameinfo.as_ref()
    }

    /// The field of view the gameinfo card's slider writes.
    #[must_use]
    pub fn fov(&self) -> Option<&Fov> {
        self.data.gameinfo.as_ref().and_then(|c| c.fov.as_ref())
    }

    /// Overlap exponent scaling curve used by the Pack Builder FPS estimator.
    #[must_use]
    pub fn est_scale(&self) -> Option<&EstScale> {
        self.data.est_scale.as_ref()
    }

    /// CompLock's `ConVars` and `SceneSystem` fog settings as staged entries,
    /// from this pack's `gameinfo.gi` text.
    #[must_use]
    pub fn entries(&self) -> Vec<ConfigEntry> {
        self.entries.to_vec()
    }

    /// Borrow precomputed CompLock `ConVars` and `SceneSystem` fog entries
    /// without cloning into a `Vec`.
    #[must_use]
    pub fn entries_slice(&self) -> &[ConfigEntry] {
        &self.entries
    }

    /// Number of staged CompLock `ConVar` and `SceneSystem` fog entries.
    #[must_use]
    pub fn entry_count(&self) -> usize {
        self.entries.len()
    }

    /// When the site stamped `mod_id` (`complock-*`) as updated, falling back
    /// to a dated pack fetch date.
    #[must_use]
    pub fn updated_date(&self, mod_id: &str) -> Option<&str> {
        updated_date_in(
            self.data.hud.as_ref(),
            &self.data.options,
            &self.fetched,
            mod_id,
        )
    }

    /// What this pack publishes for a Shiv-installed CompLock pak.
    #[must_use]
    pub fn published(&self, mod_id: &str) -> crate::drift::Published {
        published_in(
            self.data.hud.as_ref(),
            self.enhanced_hud.as_ref(),
            &self.data.options,
            mod_id,
        )
    }

    /// What this pack publishes for an unmanaged CompLock pak, matched by title.
    #[must_use]
    pub fn published_for_title(&self, title: &str) -> crate::drift::Published {
        published_for_title_in(
            self.data.hud.as_ref(),
            self.enhanced_hud.as_ref(),
            &self.data.options,
            title,
        )
    }

    /// The pak this pack installs for `mod_id`, matching `version` when
    /// still published, else the default pak.
    #[must_use]
    pub fn release_for(&self, mod_id: &str, version: Option<&str>) -> Option<&Pak> {
        release_for_in(
            self.data.hud.as_ref(),
            self.enhanced_hud.as_ref(),
            &self.data.options,
            mod_id,
            version,
        )
    }

    /// Identify which HUD++ choice and Enhanced HUD++ toggle match an installed `complock-hud` revision.
    #[must_use]
    pub fn identify_hud_revision(&self, rev: &str) -> Option<InstalledHudVariant> {
        identify_hud_revision_in(self.data.hud.as_ref(), self.enhanced_hud.as_ref(), rev)
    }

    /// The last pak slot this pack names (`1..=last_slot()`).
    #[must_use]
    pub fn last_slot(&self) -> u32 {
        last_slot_in(self.data.hud.as_ref(), &self.data.options)
    }

    /// Every `(mod_id, pak)` pair this pack can place in `addons` (HUD base,
    /// variants, choices, and every option's pak or choice paks).
    #[must_use]
    pub fn all_mod_paks(&self) -> Vec<(String, &Pak)> {
        let mut out = Vec::new();
        let hud_id = format!("{MOD_PREFIX}{HUD_ID}");
        if let Some(hud) = self.hud() {
            if let Some(pak) = &hud.default_pak {
                out.push((hud_id.clone(), pak));
            }
            for pak in hud.variants.values() {
                out.push((hud_id.clone(), pak));
            }
            for choice in &hud.choices {
                if let Some(pak) = &choice.pak {
                    out.push((hud_id.clone(), pak));
                }
            }
        }
        if let Some(enhanced) = self.enhanced_hud() {
            for pak in enhanced.all_paks() {
                out.push((hud_id.clone(), pak));
            }
        }
        for opt in self.options() {
            let mod_id = format!("{MOD_PREFIX}{}", opt.id);
            if let Some(pak) = &opt.pak {
                out.push((mod_id.clone(), pak));
            }
            for choice in &opt.choices {
                if let Some(pak) = &choice.pak {
                    out.push((mod_id.clone(), pak));
                }
            }
        }
        out
    }
}

fn baked_pack_cell() -> &'static Arc<PackLoad> {
    static BAKED: OnceLock<Arc<PackLoad>> = OnceLock::new();
    BAKED.get_or_init(|| {
        let gameinfo_text = GAMEINFO.to_owned();
        let entries: Arc<[ConfigEntry]> = entries_of(&gameinfo_text).into();
        let source_sha256 = sha256_hex_of(format!("{OPTIONS}\n{GAMEINFO}").as_bytes());
        Arc::new(PackLoad {
            origin: PackOrigin::Baked,
            compat: Compatibility::Adopted,
            game: game().to_owned(),
            revision: super::types::build_meta().and_then(|m| m.revision),
            fetched: fetched().to_owned(),
            source_sha256,
            release_tag: None,
            gameinfo_text,
            data: parse_pack(OPTIONS).unwrap_or_default(),
            entries,
            enhanced_hud: None,
        })
    })
}

/// Shared handle to the pack shipped in this build.
#[must_use]
pub fn baked_pack_arc() -> Arc<PackLoad> {
    Arc::clone(baked_pack_cell())
}

/// The pack shipped in this build. The screen shows it until a live artifact
/// or a cache loads, and again when both fail or wait on a newer model.
#[must_use]
pub fn baked_pack() -> PackLoad {
    (**baked_pack_cell()).clone()
}

/// `<user cache>/shiv`, the directory [`load_pack`] writes `pack-data.json`
/// and `pack-meta.json` into.
#[must_use]
pub fn pack_cache_dir() -> Option<PathBuf> {
    crate::platform::cache_dir().map(|dir| dir.join("shiv"))
}

/// Whether another look at the published artifact is due. `None` has never looked.
/// A look younger than [`PACK_REFRESH`] is not due.
#[must_use]
pub fn pack_refresh_due(last: Option<Instant>, now: Instant) -> bool {
    last.is_none_or(|then| now.saturating_duration_since(then) >= PACK_REFRESH)
}

/// Verify a Base64 detached Ed25519 signature over raw `pack-data.json` bytes
/// using [`UPSTREAM_PUBLIC_KEY_B64`].
#[must_use]
pub fn verify_pack_signature(pack_bytes: &[u8], sig_b64: &str) -> bool {
    verify_pack_signature_with_key(pack_bytes, sig_b64, UPSTREAM_PUBLIC_KEY_B64)
}

/// Verify a Base64 detached Ed25519 signature over raw `pack-data.json` bytes
/// using the supplied Base64 32-byte Ed25519 public key.
#[must_use]
pub fn verify_pack_signature_with_key(
    pack_bytes: &[u8],
    sig_b64: &str,
    public_key_b64: &str,
) -> bool {
    use base64::Engine as _;
    if sig_b64.len() > MAX_SIG_BYTES {
        return false;
    }
    let Ok(pub_bytes) = base64::engine::general_purpose::STANDARD.decode(public_key_b64.trim())
    else {
        return false;
    };
    let Ok(sig_bytes) = base64::engine::general_purpose::STANDARD.decode(sig_b64.trim()) else {
        return false;
    };
    if pub_bytes.len() != 32 || sig_bytes.len() != 64 {
        return false;
    }
    ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, &pub_bytes)
        .verify(pack_bytes, &sig_bytes)
        .is_ok()
}

/// Fetch live CompLock pack data from [`MIRROR_SITE`] (`meta.json` then
/// `pack-data.json`, plus `pack-data.json.sig` when signed), falling back to
/// [`MIRROR_REPO`]'s GitHub Releases (`ARTIFACT_META_URL` / `ARTIFACT_PACK_URL`
/// / `ARTIFACT_SIG_URL`), then the cache in `cache_dir`, then [`baked_pack`].
///
/// Both mirror sources are gated on `schema`, `model <= MODEL_LEVEL`,
/// `source_sha256`, pinned Ed25519 signature verification (for revisioned
/// packs), `app_min <= PACK_APP_VERSION`, pak completeness, and a monotonic
/// no-downgrade check against any newer cached copy. Refused or waiting
/// payloads never clobber the disk cache.
#[must_use]
pub fn load_pack(
    fetch: impl FnMut(&str) -> Result<String, String>,
    cache_dir: Option<&Path>,
) -> PackLoad {
    load_pack_with_key(fetch, cache_dir, UPSTREAM_PUBLIC_KEY_B64)
}

/// Like [`load_pack`], verifying detached Ed25519 signatures against
/// `public_key_b64`.
#[must_use]
pub fn load_pack_with_key(
    mut fetch: impl FnMut(&str) -> Result<String, String>,
    cache_dir: Option<&Path>,
    public_key_b64: &str,
) -> PackLoad {
    let mut stale_cache: Option<PackLoad> = None;
    for (meta_url, pack_url, sig_url) in [
        (MIRROR_META_URL, MIRROR_PACK_URL, MIRROR_SIG_URL),
        (ARTIFACT_META_URL, ARTIFACT_PACK_URL, ARTIFACT_SIG_URL),
    ] {
        match try_load_from_source(
            meta_url,
            pack_url,
            sig_url,
            &mut fetch,
            cache_dir,
            public_key_b64,
        ) {
            SourceOutcome::Loaded(load) => return *load,
            SourceOutcome::Waiting { requires_shiv } => {
                let mut fallback = load_fallback(cache_dir, public_key_b64);
                fallback.compat = Compatibility::Waiting { requires_shiv };
                return fallback;
            }
            SourceOutcome::AppMinExceeded => {
                let mut fallback = load_fallback(cache_dir, public_key_b64);
                fallback.compat = Compatibility::AppMinExceeded;
                return fallback;
            }
            SourceOutcome::StaleVsCache(cached) => {
                stale_cache = Some(*cached);
            }
            SourceOutcome::Unavailable => {}
        }
    }
    stale_cache.unwrap_or_else(|| load_fallback(cache_dir, public_key_b64))
}

fn load_cached_enhanced(cache_dir: &Path) -> Option<EnhancedHud> {
    let path = cache_dir.join(ENHANCED_CACHE_FILE);
    let cached_text =
        crate::fs_util::read_regular_string_limited(&path, MAX_ENHANCED_BYTES).ok()?;
    EnhancedHud::parse(&cached_text)
}

/// Load any locally cached CompLock pack (`pack-data.json` + `enhanced.json`)
/// without performing network I/O, returning `None` if neither cache exists.
#[must_use]
pub fn load_cached_pack(cache_dir: &Path) -> Option<PackLoad> {
    let cached_pack = load_cached_with_key(cache_dir, UPSTREAM_PUBLIC_KEY_B64).map(|(_, l)| l);
    let cached_enhanced = load_cached_enhanced(cache_dir);
    if cached_pack.is_none() && cached_enhanced.is_none() {
        return None;
    }
    Some(
        cached_pack
            .unwrap_or_else(baked_pack)
            .with_enhanced_hud(cached_enhanced),
    )
}

/// Fetch the side-by-side Enhanced HUD++ catalog from [`ENHANCED_HUD_URL`],
/// falling back to [`ARTIFACT_ENHANCED_HUD_URL`] on [`MIRROR_REPO`] GitHub
/// Releases, caching to `cache_dir/enhanced.json` on success and falling back
/// to that cache when offline or unparseable.
#[must_use]
pub fn load_enhanced_hud(
    mut fetch: impl FnMut(&str) -> Result<String, String>,
    cache_dir: Option<&Path>,
) -> Option<EnhancedHud> {
    for url in [ENHANCED_HUD_URL, ARTIFACT_ENHANCED_HUD_URL] {
        if let Ok(text) = fetch(url)
            && let Some(parsed) = EnhancedHud::parse(&text)
        {
            if let Some(dir) = cache_dir {
                let _ = write_cache_file(dir, ENHANCED_CACHE_FILE, &text);
            }
            return Some(parsed);
        }
    }
    load_cached_enhanced(cache_dir?)
}

enum SourceOutcome {
    Loaded(Box<PackLoad>),
    Waiting { requires_shiv: Option<String> },
    AppMinExceeded,
    StaleVsCache(Box<PackLoad>),
    Unavailable,
}

fn verify_and_parse_artifact(
    pack_text: &str,
    meta: &mut ArtifactMeta,
    sig_url: &str,
    fetch: &mut impl FnMut(&str) -> Result<String, String>,
    public_key_b64: &str,
) -> Option<(RawArtifact, Option<String>, bool)> {
    // Verify Ed25519 signature over exact raw bytes BEFORE parsing JSON whenever meta declares a revision.
    let mut verified_sig: Option<String> = None;
    if meta.revision.is_some() {
        let sig_text = fetch(sig_url).ok()?;
        if !verify_pack_signature_with_key(pack_text.as_bytes(), &sig_text, public_key_b64) {
            return None;
        }
        verified_sig = Some(sig_text);
    }
    let artifact = parse_artifact(pack_text)?;
    if artifact.revision == Some(0) {
        return None;
    }
    let mut upgraded_meta = false;
    if meta.revision.is_some() {
        if artifact.revision != meta.revision {
            return None;
        }
    } else if let Some(rev) = artifact.revision {
        // Pack carries a revision even though meta omitted it: require a valid detached signature.
        let sig_text = fetch(sig_url).ok()?;
        if !verify_pack_signature_with_key(pack_text.as_bytes(), &sig_text, public_key_b64) {
            return None;
        }
        meta.revision = Some(rev);
        upgraded_meta = true;
        verified_sig = Some(sig_text);
    }
    Some((artifact, verified_sig, upgraded_meta))
}

fn try_load_from_source(
    meta_url: &str,
    pack_url: &str,
    sig_url: &str,
    fetch: &mut impl FnMut(&str) -> Result<String, String>,
    cache_dir: Option<&Path>,
    public_key_b64: &str,
) -> SourceOutcome {
    let Ok(meta_text) = fetch(meta_url) else {
        return SourceOutcome::Unavailable;
    };
    let Some(mut meta) = parse_artifact_meta(&meta_text) else {
        return SourceOutcome::Unavailable;
    };
    if meta.schema != ARTIFACT_SCHEMA || meta.model > MODEL_LEVEL {
        return SourceOutcome::Waiting {
            requires_shiv: meta.requires_shiv,
        };
    }
    if meta.model < baked_model() {
        return SourceOutcome::Unavailable;
    }
    let cached = cache_dir.and_then(|dir| load_cached_with_key(dir, public_key_b64));
    if let Some((ref cached_meta, ref cached_load)) = cached {
        if cached_meta.source_sha256 == meta.source_sha256 && cached_meta.revision == meta.revision
        {
            if let Some(dir) = cache_dir {
                let meta_path = dir.join(PACK_META_CACHE_FILE);
                if crate::fs_util::read_regular_string_limited(&meta_path, MAX_META_BYTES)
                    .ok()
                    .as_deref()
                    != Some(meta_text.as_str())
                {
                    let _ = write_cache_file(dir, PACK_META_CACHE_FILE, &meta_text);
                }
            }
            let mut live_from_cache = cached_load.clone();
            live_from_cache.origin = PackOrigin::Live;
            live_from_cache.game = meta.game;
            live_from_cache.revision = meta.revision;
            live_from_cache.fetched = meta.fetched;
            live_from_cache.release_tag = meta.release_tag;
            return SourceOutcome::Loaded(Box::new(live_from_cache));
        }
        if cached_is_newer(cached_meta, &meta) {
            return SourceOutcome::StaleVsCache(Box::new(cached_load.clone()));
        }
    }
    let Ok(pack_text) = fetch(pack_url) else {
        return SourceOutcome::Unavailable;
    };
    if pack_text.len() > MAX_PACK_BYTES || sha256_hex_of(pack_text.as_bytes()) != meta.source_sha256
    {
        return SourceOutcome::Unavailable;
    }
    let Some((artifact, verified_sig, upgraded_meta)) =
        verify_and_parse_artifact(&pack_text, &mut meta, sig_url, fetch, public_key_b64)
    else {
        return SourceOutcome::Unavailable;
    };
    if upgraded_meta
        && let Some((ref cached_meta, ref cached_load)) = cached
        && cached_is_newer(cached_meta, &meta)
    {
        return SourceOutcome::StaleVsCache(Box::new(cached_load.clone()));
    }
    if artifact.app_min.as_ref().is_some_and(app_min_is_newer) {
        return SourceOutcome::AppMinExceeded;
    }
    if !all_named_paks_present(&artifact.files, &artifact.base, &artifact.option) {
        return SourceOutcome::Unavailable;
    }
    let meta_to_store = if upgraded_meta {
        serde_json::to_string(&meta).unwrap_or_else(|_| meta_text.clone())
    } else {
        meta_text
    };
    let load = pack_from_artifact(artifact, meta, PackOrigin::Live, Compatibility::Adopted);
    if let Some(dir) = cache_dir {
        if let Some(sig_text) = verified_sig.as_deref() {
            if write_cache_file(dir, PACK_SIG_CACHE_FILE, sig_text).is_ok()
                && write_cache_file(dir, PACK_CACHE_FILE, &pack_text).is_ok()
            {
                let _ = write_cache_file(dir, PACK_META_CACHE_FILE, &meta_to_store);
            }
        } else if write_cache_file(dir, PACK_CACHE_FILE, &pack_text).is_ok() {
            let _ = std::fs::remove_file(dir.join(PACK_SIG_CACHE_FILE));
            let _ = write_cache_file(dir, PACK_META_CACHE_FILE, &meta_to_store);
        }
    }
    SourceOutcome::Loaded(Box::new(load))
}

fn all_named_paks_present(
    files: &BTreeMap<String, RawPak>,
    base: &[RawBase],
    option: &[RawOption],
) -> bool {
    named_paks_from(base, option)
        .into_iter()
        .all(|(_, pak)| files.contains_key(&pak))
}

fn cached_is_newer(cached: &ArtifactMeta, remote: &ArtifactMeta) -> bool {
    match (cached.revision, remote.revision) {
        (Some(c_rev), Some(r_rev)) => c_rev > r_rev,
        // Never downgrade from a signed revisioned pack to an unsigned one.
        (Some(_), None) => true,
        // Allow upgrading a legacy unsigned cache to a signed revisioned feed.
        (None, Some(_)) => false,
        (None, None) => {
            let cached_game = cached.game.parse::<u64>().unwrap_or(0);
            let remote_game = remote.game.parse::<u64>().unwrap_or(0);
            (cached_game, cached.fetched.as_str()) > (remote_game, remote.fetched.as_str())
        }
    }
}

fn path_eq_ignore_case(a: &[String], b: &[String]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.eq_ignore_ascii_case(y))
}

fn option_overrides_path(pack: &PackLoad, path: &[String]) -> bool {
    pack.options().iter().any(|opt| {
        opt.convars
            .iter()
            .chain(&opt.off_convars)
            .chain(&opt.off_comment_convars)
            .chain(
                opt.choices
                    .iter()
                    .flat_map(|c| c.convars.iter().chain(&c.off_convars)),
            )
            .any(|e| path_eq_ignore_case(&e.path, path))
    })
}

fn option_value_allowed(pack: &PackLoad, path: &[String], current_val: &str) -> bool {
    pack.options().iter().any(|opt| {
        opt.convars
            .iter()
            .chain(&opt.off_convars)
            .chain(opt.choices.iter().flat_map(|c| &c.convars))
            .any(|e| {
                path_eq_ignore_case(&e.path, path)
                    && e.value
                        .as_deref()
                        .is_some_and(|v| crate::perf::values_equal(current_val, v))
            })
    })
}

/// Whether `current` (`gameinfo.gi` settings on disk) already matches every
/// baseline `ConVar` and `SceneSystem` fog setting published by `pack`,
/// ignoring the user's FOV cvar (`r_aspectratio`) and allowing option-controlled
/// ConVars to hold either their baseline value, an option override, or be omitted.
#[must_use]
pub fn gameinfo_matches_pack(current: &[ConfigEntry], pack: &PackLoad) -> bool {
    let baseline = pack.entries_slice();
    if baseline.is_empty() {
        return true;
    }
    let fov_cvar = pack.fov().map(|f| f.cvar.as_str());
    baseline.iter().all(|want| {
        if want.path.len() == 2
            && want.path[0].eq_ignore_ascii_case("ConVars")
            && fov_cvar.is_some_and(|fov| want.path[1].eq_ignore_ascii_case(fov))
        {
            return true;
        }
        let Some(want_val) = want.value.as_deref() else {
            return true;
        };
        let cur_entry = current
            .iter()
            .find(|cur| path_eq_ignore_case(&cur.path, &want.path));
        let Some(cur_val) = cur_entry.and_then(|cur| cur.value.as_deref()) else {
            return option_overrides_path(pack, &want.path);
        };
        crate::perf::values_equal(cur_val, want_val)
            || (option_overrides_path(pack, &want.path)
                && option_value_allowed(pack, &want.path, cur_val))
    })
}

/// `app_min` in `pack_json` is a number greater than [`PACK_APP_VERSION`].
/// Missing, zero, a non-number, and a pack that is not the site's shape are not.
#[must_use]
pub fn app_requires_newer_shiv(pack_json: &str) -> bool {
    let Some(artifact) = parse_artifact(pack_json) else {
        return false;
    };
    artifact.app_min.as_ref().is_some_and(app_min_is_newer)
}

fn load_fallback(cache_dir: Option<&Path>, public_key_b64: &str) -> PackLoad {
    cache_dir
        .and_then(|dir| load_cached_with_key(dir, public_key_b64))
        .map_or_else(baked_pack, |(_, load)| load)
}

fn load_cached_with_key(
    cache_dir: &Path,
    public_key_b64: &str,
) -> Option<(ArtifactMeta, PackLoad)> {
    let meta_path = cache_dir.join(PACK_META_CACHE_FILE);
    let meta_text = crate::fs_util::read_regular_string_limited(&meta_path, MAX_META_BYTES).ok()?;
    let mut meta = parse_artifact_meta(&meta_text)?;
    if meta.schema != ARTIFACT_SCHEMA || meta.model > MODEL_LEVEL || meta.model < baked_model() {
        return None;
    }
    let pack_path = cache_dir.join(PACK_CACHE_FILE);
    let pack_text = crate::fs_util::read_regular_string_limited(&pack_path, MAX_PACK_BYTES).ok()?;
    if sha256_hex_of(pack_text.as_bytes()) != meta.source_sha256 {
        return None;
    }
    let mut sig_verified = false;
    if meta.revision.is_some() {
        let sig_path = cache_dir.join(PACK_SIG_CACHE_FILE);
        let sig_text =
            crate::fs_util::read_regular_string_limited(&sig_path, MAX_SIG_BYTES).ok()?;
        if !verify_pack_signature_with_key(pack_text.as_bytes(), &sig_text, public_key_b64) {
            return None;
        }
        sig_verified = true;
    }
    let artifact = parse_artifact(&pack_text)?;
    if artifact.revision == Some(0) {
        return None;
    }
    if meta.revision.is_some() {
        if artifact.revision != meta.revision {
            return None;
        }
    } else if let Some(rev) = artifact.revision {
        if !sig_verified {
            let sig_path = cache_dir.join(PACK_SIG_CACHE_FILE);
            let sig_text =
                crate::fs_util::read_regular_string_limited(&sig_path, MAX_SIG_BYTES).ok()?;
            if !verify_pack_signature_with_key(pack_text.as_bytes(), &sig_text, public_key_b64) {
                return None;
            }
        }
        meta.revision = Some(rev);
    }
    if artifact.app_min.as_ref().is_some_and(app_min_is_newer) {
        return None;
    }
    let load = pack_from_artifact(
        artifact,
        meta.clone(),
        PackOrigin::Cache,
        Compatibility::Adopted,
    );
    Some((meta, load))
}

pub(super) fn parse_artifact_meta(text: &str) -> Option<ArtifactMeta> {
    if text.len() > MAX_META_BYTES {
        return None;
    }
    let mut meta: ArtifactMeta = serde_json::from_str(text).ok()?;
    if meta.schema == 0
        || meta.model == 0
        || meta.revision == Some(0)
        || meta.game.is_empty()
        || !meta.game.bytes().all(|b| b.is_ascii_digit())
        || !is_iso_date(&meta.fetched)
        || !is_sha256_hex(&meta.source_sha256)
    {
        return None;
    }
    if !meta.source.is_empty() && !crate::link::is_web_link(&meta.source) {
        return None;
    }
    if let Some(req) = &meta.requires_shiv
        && (req.is_empty() || req.chars().any(|c| c.is_whitespace() || c.is_control()))
    {
        return None;
    }
    if let Some(tag) = &meta.release_tag
        && !is_safe_release_tag(tag)
    {
        return None;
    }
    meta.source_sha256.make_ascii_lowercase();
    Some(meta)
}

pub(super) fn is_safe_release_tag(tag: &str) -> bool {
    !tag.is_empty()
        && tag.len() <= 128
        && !tag.contains("..")
        && tag
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

pub(super) fn is_iso_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b[..4].iter().all(u8::is_ascii_digit)
        && b[5..7].iter().all(u8::is_ascii_digit)
        && b[8..10].iter().all(u8::is_ascii_digit)
}

pub(super) fn is_sha256_hex(hex: &str) -> bool {
    hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit())
}

pub(super) fn sha256_hex_of(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    sha_hex(&Sha256::digest(bytes))
}

fn parse_artifact(json: &str) -> Option<RawArtifact> {
    serde_json::from_str(json).ok()
}

pub(super) fn pack_from_artifact(
    raw: RawArtifact,
    meta: ArtifactMeta,
    origin: PackOrigin,
    compat: Compatibility,
) -> PackLoad {
    let data = build_pack_data(
        raw.est_scale.as_ref(),
        &raw.base,
        &raw.group,
        &raw.option,
        &raw.files,
    );
    let entries: Arc<[ConfigEntry]> = entries_of(&raw.gameinfo).into();
    PackLoad {
        origin,
        compat,
        game: meta.game,
        revision: meta.revision,
        fetched: meta.fetched,
        source_sha256: meta.source_sha256,
        release_tag: meta.release_tag,
        gameinfo_text: raw.gameinfo,
        data,
        entries,
        enhanced_hud: None,
    }
}

fn app_min_is_newer(min: &serde_json::Value) -> bool {
    #[allow(
        clippy::cast_precision_loss,
        reason = "PACK_APP_VERSION is a small integer well within f64 exact range"
    )]
    min.as_f64()
        .is_some_and(|version| version > PACK_APP_VERSION as f64)
}

fn write_cache_file(dir: &Path, filename: &str, content: &str) -> Result<(), std::io::Error> {
    std::fs::create_dir_all(dir)?;
    crate::fs_util::write_atomic(&dir.join(filename), content.as_bytes())
}
