//! `GameBanana` reads the Deadlock Mods API does not offer: a mod's files,
//! changelog and comments (`https://gamebanana.com/apiv11`).
//!
//! Every field is optional on the wire and parsed leniently, so a change on
//! `GameBanana`'s side degrades one tab instead of breaking the page. Text
//! (`text`) is the HTML `GameBanana` sends; the UI converts it to plain text.

use std::collections::BTreeSet;
use std::fmt;

use serde::de::{self, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Serialize};
use ureq::Agent;

use crate::dto::{DownloadFile, ModDto, is_gamebanana_wip_url};
use crate::error::ApiError;
use crate::http::{deserialize_null_default, get_with_redirects, shared_api_agent};

const DEFAULT_BASE: &str = "https://gamebanana.com/apiv11";
/// GameBanana's game ID for Valve's Deadlock.
pub const DEADLOCK_GAME_ID: u32 = 20_948;
/// Synthetic catalog ID prefix for `GameBanana` WIP submissions fetched from `/Wip/Index`.
pub const WIP_ID_PREFIX: &str = "gb-wip-";
const PER_PAGE: u32 = 15;
const BODY_LIMIT: u64 = 8 * 1024 * 1024;

/// GameBanana submission section namespace (`Mod`, `Sound`, or `Wip`).
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum SubmissionKind {
    #[default]
    Mod,
    Sound,
    Wip,
}

impl SubmissionKind {
    /// `GameBanana` API v11 model segment (`"Mod"`, `"Sound"`, or `"Wip"`).
    #[must_use]
    pub const fn api_model(self) -> &'static str {
        match self {
            Self::Mod => "Mod",
            Self::Sound => "Sound",
            Self::Wip => "Wip",
        }
    }

    /// `GameBanana` web URL path segment (`"mods"`, `"sounds"`, or `"wips"`).
    #[must_use]
    pub const fn url_segment(self) -> &'static str {
        match self {
            Self::Mod => "mods",
            Self::Sound => "sounds",
            Self::Wip => "wips",
        }
    }

    /// True when this submission is in the `Sound` section.
    #[must_use]
    pub const fn is_audio(self) -> bool {
        matches!(self, Self::Sound)
    }

    /// True when this submission is in the `Wip` section.
    #[must_use]
    pub const fn is_wip(self) -> bool {
        matches!(self, Self::Wip)
    }

    /// Construct from a legacy `is_audio` boolean (`Sound` vs `Mod`).
    #[must_use]
    pub const fn from_audio(audio: bool) -> Self {
        if audio { Self::Sound } else { Self::Mod }
    }

    /// Parse a case-insensitive section/model name (`mod`/`mods`, `sound`/`sounds`, `wip`/`wips`).
    #[must_use]
    pub fn from_name(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        if trimmed.eq_ignore_ascii_case("mod") || trimmed.eq_ignore_ascii_case("mods") {
            Some(Self::Mod)
        } else if trimmed.eq_ignore_ascii_case("sound") || trimmed.eq_ignore_ascii_case("sounds") {
            Some(Self::Sound)
        } else if trimmed.eq_ignore_ascii_case("wip") || trimmed.eq_ignore_ascii_case("wips") {
            Some(Self::Wip)
        } else {
            None
        }
    }
}

/// Lazy profile fields hydrated from `GameBanana` `ProfilePage` for submissions lacking
/// full catalog metadata (such as `/Wip/Index` rows).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileHydration {
    pub description: Option<String>,
    pub download_count: Option<u64>,
    pub images: Vec<String>,
    pub files: Vec<ModFile>,
}

/// Client for GameBanana's public API v11 endpoints.
pub struct GameBananaClient {
    base: String,
    agent: Agent,
}

impl Default for GameBananaClient {
    fn default() -> Self {
        Self::new(DEFAULT_BASE)
    }
}

/// A downloadable file of a mod.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModFile {
    pub name: String,
    pub size: u64,
    /// Unix seconds.
    pub added: Option<i64>,
    pub downloads: u64,
}

/// One entry of a mod's changelog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangelogEntry {
    pub title: String,
    pub version: Option<String>,
    pub added: Option<i64>,
    /// `(category, text)` pairs such as `("Bugfix", "Fixed a crash")`.
    pub changes: Vec<(String, String)>,
    /// Free text (HTML) the author wrote besides the change list.
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comment {
    pub author: String,
    pub added: Option<i64>,
    pub replies: u64,
    pub pinned: bool,
    /// HTML.
    pub text: String,
}

/// One page of a listing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub total: u64,
    /// No further pages after this one.
    pub complete: bool,
}

/// Comments can be switched off by the author.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Comments {
    Hidden,
    Page(Page<Comment>),
}

/// One submission listed inside a `GameBanana` collection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollectionItem {
    pub id: String,
    pub name: String,
    pub model_name: String,
    pub url: Option<String>,
}

/// A `GameBanana` collection fetched from `/Collection/{id}/ProfilePage`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameBananaCollection {
    pub id: String,
    pub name: String,
    pub items: Vec<CollectionItem>,
}

#[derive(Deserialize)]
struct Envelope<T> {
    #[serde(
        rename = "_aMetadata",
        default,
        deserialize_with = "deserialize_null_default"
    )]
    meta: Meta,
    #[serde(
        rename = "_aRecords",
        default = "Vec::new",
        deserialize_with = "deserialize_null_default",
        bound(deserialize = "T: serde::Deserialize<'de>")
    )]
    records: Vec<T>,
    #[serde(rename = "_sErrorCode", default)]
    error: Option<String>,
}

#[derive(Deserialize, Default)]
struct Meta {
    #[serde(
        rename = "_nRecordCount",
        default,
        deserialize_with = "deserialize_null_default"
    )]
    count: u64,
    #[serde(
        rename = "_bIsComplete",
        default,
        deserialize_with = "deserialize_null_default"
    )]
    complete: bool,
}

#[derive(Deserialize)]
struct ProfileWire {
    #[serde(rename = "_aFiles", default)]
    files: Option<Vec<FileWire>>,
}

#[derive(Deserialize)]
struct ProfileSummaryWire {
    #[serde(rename = "_sName", default)]
    name: Option<String>,
    #[serde(rename = "_sProfileUrl", default)]
    profile_url: Option<String>,
    #[serde(rename = "_aCategory", default)]
    category: Option<NamedWire>,
    #[serde(rename = "_aRootCategory", default)]
    root_category: Option<NamedWire>,
    #[serde(rename = "_aSubmitter", default)]
    submitter: Option<NamedWire>,
    #[serde(rename = "_nLikeCount", default)]
    like_count: Option<u64>,
    #[serde(rename = "_nDownloadCount", default)]
    download_count: Option<u64>,
    #[serde(rename = "_sText", default)]
    text: Option<String>,
    #[serde(rename = "_sDescription", default)]
    short_description: Option<String>,
    #[serde(
        rename = "_bIsNsfw",
        default,
        deserialize_with = "deserialize_null_default"
    )]
    is_nsfw: bool,
    #[serde(rename = "_sInitialVisibility", default)]
    initial_visibility: Option<String>,
    #[serde(rename = "_aPreviewMedia", default)]
    preview_media: Option<PreviewMediaWire>,
    #[serde(rename = "_tsDateAdded", default)]
    date_added: Option<i64>,
    #[serde(rename = "_tsDateModified", default)]
    date_modified: Option<i64>,
    #[serde(rename = "_tsDateUpdated", default)]
    date_updated: Option<i64>,
    #[serde(rename = "_aFiles", default)]
    files: Option<Vec<FileWire>>,
}

#[derive(Deserialize)]
struct CollectionWire {
    #[serde(rename = "_sName", default)]
    name: Option<String>,
    #[serde(
        rename = "_aCollectionItems",
        default = "Vec::new",
        deserialize_with = "deserialize_null_default"
    )]
    collection_items: Vec<CollectionItemWire>,
    #[serde(
        rename = "_aSubmissions",
        default = "Vec::new",
        deserialize_with = "deserialize_null_default"
    )]
    submissions: Vec<CollectionItemWire>,
}

#[derive(Deserialize)]
struct CollectionItemWire {
    #[serde(rename = "_idRow", default)]
    id_row: Option<u64>,
    #[serde(rename = "_sModelName", default)]
    model_name: Option<String>,
    #[serde(rename = "_sName", default)]
    name: Option<String>,
    #[serde(rename = "_sProfileUrl", default)]
    profile_url: Option<String>,
    #[serde(rename = "_aItem", default)]
    inner: Option<Box<CollectionItemWire>>,
}

#[derive(Deserialize)]
struct FileWire {
    #[serde(rename = "_sFile", default)]
    name: Option<String>,
    #[serde(rename = "_nFilesize", default)]
    size: Option<u64>,
    #[serde(rename = "_tsDateAdded", default)]
    added: Option<i64>,
    #[serde(rename = "_nDownloadCount", default)]
    downloads: Option<u64>,
    #[serde(rename = "_sDownloadUrl", default)]
    download_url: Option<String>,
    #[serde(rename = "_sMd5Checksum", default)]
    md5_checksum: Option<String>,
    #[serde(
        rename = "_bIsArchived",
        default,
        deserialize_with = "deserialize_null_default"
    )]
    archived: bool,
}

#[derive(Deserialize)]
struct SubfeedRecordWire {
    #[serde(rename = "_idRow", default)]
    id_row: Option<u64>,
    #[serde(rename = "_sModelName", default)]
    model_name: Option<String>,
    #[serde(rename = "_sName", default)]
    name: Option<String>,
    #[serde(rename = "_sProfileUrl", default)]
    profile_url: Option<String>,
    #[serde(rename = "_aRootCategory", default)]
    root_category: Option<NamedWire>,
    #[serde(rename = "_aSubCategory", default)]
    sub_category: Option<NamedWire>,
    #[serde(rename = "_aSubmitter", default)]
    submitter: Option<NamedWire>,
    #[serde(rename = "_nLikeCount", default)]
    like_count: Option<u64>,
    #[serde(
        rename = "_bHasFiles",
        default,
        deserialize_with = "deserialize_null_default"
    )]
    has_files: bool,
    #[serde(
        rename = "_bIsNsfw",
        default,
        deserialize_with = "deserialize_null_default"
    )]
    is_nsfw: bool,
    #[serde(rename = "_sInitialVisibility", default)]
    initial_visibility: Option<String>,
    #[serde(rename = "_aPreviewMedia", default)]
    preview_media: Option<PreviewMediaWire>,
    #[serde(rename = "_tsDateAdded", default)]
    date_added: Option<i64>,
    #[serde(rename = "_tsDateModified", default)]
    date_modified: Option<i64>,
    #[serde(rename = "_tsDateUpdated", default)]
    date_updated: Option<i64>,
}

#[derive(Deserialize)]
struct NamedWire {
    #[serde(rename = "_sName", default)]
    name: Option<String>,
}

#[derive(Deserialize)]
struct PreviewMediaWire {
    #[serde(rename = "_aImages", default)]
    images: Option<Vec<PreviewImageWire>>,
}

#[derive(Deserialize)]
struct PreviewImageWire {
    #[serde(rename = "_sBaseUrl", default)]
    base_url: Option<String>,
    #[serde(rename = "_sFile", default)]
    file: Option<String>,
}

fn unix_secs_to_iso8601(secs: i64) -> Option<String> {
    if secs < 0 {
        return None;
    }
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let hour = rem / 3_600;
    let minute = (rem % 3_600) / 60;
    let second = rem % 60;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(month <= 2);
    Some(format!(
        "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.000Z"
    ))
}

#[derive(Deserialize)]
struct UpdateWire {
    #[serde(rename = "_sName", default)]
    title: Option<String>,
    #[serde(rename = "_sVersion", default)]
    version: Option<String>,
    #[serde(rename = "_tsDateAdded", default)]
    added: Option<i64>,
    #[serde(rename = "_sText", default)]
    text: Option<String>,
    #[serde(rename = "_aChangeLog", default)]
    changes: Option<Vec<ChangeWire>>,
    #[serde(
        rename = "_bIsTrashed",
        default,
        deserialize_with = "deserialize_null_default"
    )]
    trashed: bool,
    #[serde(
        rename = "_bIsPrivate",
        default,
        deserialize_with = "deserialize_null_default"
    )]
    private: bool,
}

#[derive(Deserialize)]
struct ChangeWire {
    #[serde(default)]
    cat: Option<String>,
    #[serde(default)]
    text: Option<String>,
}

struct CommentStatus(bool);

impl Default for CommentStatus {
    fn default() -> Self {
        Self(true)
    }
}

impl<'de> Deserialize<'de> for CommentStatus {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct StatusVisitor;
        impl<'de> Visitor<'de> for StatusVisitor {
            type Value = CommentStatus;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("comment status code")
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(CommentStatus(true))
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(CommentStatus(v == "0"))
            }
            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> {
                Ok(CommentStatus(v == 0))
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> {
                Ok(CommentStatus(v == 0))
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(CommentStatus(false))
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(CommentStatus(false))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(CommentStatus(false))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(CommentStatus(false))
            }
        }
        deserializer.deserialize_any(StatusVisitor)
    }
}

#[derive(Deserialize)]
struct CommentWire {
    #[serde(rename = "_nStatus", default)]
    status: CommentStatus,
    #[serde(rename = "_tsDateAdded", default)]
    added: Option<i64>,
    #[serde(rename = "_nReplyCount", default)]
    replies: Option<u64>,
    #[serde(rename = "_iPinLevel", default)]
    pin: Option<i64>,
    #[serde(rename = "_sText", default)]
    text: Option<String>,
    #[serde(rename = "_aPoster", default)]
    poster: Option<PosterWire>,
}

#[derive(Deserialize)]
struct PosterWire {
    #[serde(rename = "_sName", default)]
    name: Option<String>,
}

fn is_nsfw_visibility(vis: Option<&str>) -> bool {
    matches!(
        vis.map(str::trim),
        Some(v) if v.eq_ignore_ascii_case("hide") || v.eq_ignore_ascii_case("warn")
    )
}

fn extract_preview_images(preview_media: Option<PreviewMediaWire>) -> Vec<String> {
    preview_media
        .and_then(|pm| pm.images)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|img| {
            let base = img.base_url?;
            let file = img.file?;
            if base.is_empty() || file.is_empty() {
                return None;
            }
            Some(format!("{}/{file}", base.trim_end_matches('/')))
        })
        .collect()
}

fn non_archived_files(files: Option<Vec<FileWire>>) -> Vec<ModFile> {
    let mut out: Vec<ModFile> = files
        .unwrap_or_default()
        .into_iter()
        .filter(|f| !f.archived)
        .filter_map(|f| {
            Some(ModFile {
                name: f.name.filter(|n| !n.is_empty())?,
                size: f.size.unwrap_or(0),
                added: f.added,
                downloads: f.downloads.unwrap_or(0),
            })
        })
        .collect();
    out.sort_by_key(|f| std::cmp::Reverse(f.added));
    out
}

fn check_envelope_error(error: Option<&str>) -> Result<(), ApiError> {
    if let Some(code) = error.map(str::trim).filter(|c| !c.is_empty()) {
        return Err(ApiError::Parse(format!("GameBanana error: {code}")));
    }
    Ok(())
}

impl GameBananaClient {
    /// Construct a client targeting `base_url`.
    #[must_use]
    pub fn new(base_url: &str) -> Self {
        Self {
            base: base_url.trim_end_matches('/').to_owned(),
            agent: shared_api_agent(),
        }
    }

    fn item_for(&self, remote_id: &str, kind: SubmissionKind) -> Result<String, ApiError> {
        if remote_id.is_empty() || !remote_id.bytes().all(|b| b.is_ascii_digit()) {
            return Err(ApiError::Parse(format!("invalid mod id {remote_id:?}")));
        }
        Ok(format!("{}/{}/{remote_id}", self.base, kind.api_model()))
    }

    fn get<T: serde::de::DeserializeOwned>(&self, url: &str) -> Result<T, ApiError> {
        let mut resp = get_with_redirects(&self.agent, url, &[], None)?;
        let bytes = resp
            .body_mut()
            .with_config()
            .limit(BODY_LIMIT)
            .read_to_vec()
            .map_err(|e| ApiError::Network(e.to_string()))?;
        serde_json::from_slice(&bytes).map_err(|e| ApiError::Parse(e.to_string()))
    }

    /// The submission's current files, newest first.
    ///
    /// # Errors
    ///
    /// [`ApiError::Http`] when `GameBanana` answers a non-2xx status,
    /// [`ApiError::Network`] on a transport failure, [`ApiError::Parse`]
    /// when the page is not the JSON shape expected.
    pub fn files_for(
        &self,
        remote_id: &str,
        kind: SubmissionKind,
    ) -> Result<Vec<ModFile>, ApiError> {
        let url = format!("{}/ProfilePage", self.item_for(remote_id, kind)?);
        let profile: ProfileWire = self.get(&url)?;
        Ok(non_archived_files(profile.files))
    }

    /// The mod's current files, newest first.
    ///
    /// # Errors
    ///
    /// [`ApiError::Http`], [`ApiError::Network`], or [`ApiError::Parse`].
    pub fn files(&self, remote_id: &str, audio: bool) -> Result<Vec<ModFile>, ApiError> {
        self.files_for(remote_id, SubmissionKind::from_audio(audio))
    }

    /// Fetch basic mod, sound, or WIP metadata from `GameBanana`'s `ProfilePage` endpoint
    /// (used when linking a local/unmanaged mod whose submission is not in the
    /// local catalog snapshot).
    ///
    /// # Errors
    ///
    /// [`ApiError::Parse`] when `remote_id` is invalid or the response lacks a
    /// non-empty submission name; [`ApiError::Http`] or [`ApiError::Network`] on
    /// server or transport failures.
    pub fn mod_summary_for(
        &self,
        remote_id: &str,
        kind: SubmissionKind,
    ) -> Result<ModDto, ApiError> {
        let url = format!("{}/ProfilePage", self.item_for(remote_id, kind)?);
        let wire: ProfileSummaryWire = self.get(&url)?;
        let name = wire
            .name
            .map(|n| n.trim().to_owned())
            .filter(|n| !n.is_empty())
            .ok_or_else(|| ApiError::Parse("GameBanana profile is missing a mod name".into()))?;
        let images = extract_preview_images(wire.preview_media);
        let thumbnail_url = images.first().cloned();
        let category = wire
            .category
            .and_then(|c| c.name)
            .or_else(|| wire.root_category.and_then(|c| c.name))
            .filter(|c| !c.trim().is_empty());
        let downloadable = wire
            .files
            .is_some_and(|fs| fs.iter().any(|f| !f.archived && f.download_url.is_some()));
        let description = wire
            .text
            .filter(|s| !s.trim().is_empty())
            .or_else(|| wire.short_description.filter(|s| !s.trim().is_empty()));
        let is_nsfw = wire.is_nsfw || is_nsfw_visibility(wire.initial_visibility.as_deref());
        let remote_id_owned = remote_id.to_owned();
        let id = if kind.is_wip() {
            format!("{WIP_ID_PREFIX}{remote_id_owned}")
        } else {
            format!("gb-{remote_id_owned}")
        };
        let remote_url = wire
            .profile_url
            .filter(|u| !u.trim().is_empty())
            .or_else(|| {
                Some(format!(
                    "https://gamebanana.com/{}/{remote_id_owned}",
                    kind.url_segment()
                ))
            });
        let updated_ts = wire.date_updated.or(wire.date_modified).or(wire.date_added);
        Ok(ModDto {
            id,
            remote_id: remote_id_owned,
            name,
            description,
            remote_url,
            category,
            author: wire
                .submitter
                .and_then(|s| s.name)
                .filter(|a| !a.trim().is_empty()),
            likes: wire.like_count.unwrap_or(0),
            download_count: wire.download_count.unwrap_or(0),
            downloadable,
            images,
            thumbnail_url,
            hero: None,
            is_audio: kind.is_audio(),
            is_wip: kind.is_wip(),
            is_nsfw,
            remote_added_at: wire.date_added.and_then(unix_secs_to_iso8601),
            remote_updated_at: updated_ts.and_then(unix_secs_to_iso8601),
            files_updated_at: None,
            mod_author_id: None,
            metadata: None,
        })
    }

    /// Fetch basic mod or sound metadata from `GameBanana`'s `ProfilePage` endpoint.
    ///
    /// # Errors
    ///
    /// [`ApiError::Parse`], [`ApiError::Http`], or [`ApiError::Network`].
    pub fn mod_summary(&self, remote_id: &str, audio: bool) -> Result<ModDto, ApiError> {
        self.mod_summary_for(remote_id, SubmissionKind::from_audio(audio))
    }

    /// Hydrate description, download count, gallery images, and files from `ProfilePage`
    /// in a single request (used when opening detail view for `/Wip/Index` rows).
    ///
    /// # Errors
    ///
    /// [`ApiError::Http`], [`ApiError::Network`], or [`ApiError::Parse`].
    pub fn profile_hydration(
        &self,
        remote_id: &str,
        kind: SubmissionKind,
    ) -> Result<ProfileHydration, ApiError> {
        let url = format!("{}/ProfilePage", self.item_for(remote_id, kind)?);
        let wire: ProfileSummaryWire = self.get(&url)?;
        let description = wire
            .text
            .filter(|s| !s.trim().is_empty())
            .or_else(|| wire.short_description.filter(|s| !s.trim().is_empty()));
        let images = extract_preview_images(wire.preview_media);
        let files = non_archived_files(wire.files);
        Ok(ProfileHydration {
            description,
            download_count: wire.download_count,
            images,
            files,
        })
    }

    /// Downloadable non-archived files with direct download URLs from `GameBanana`'s `ProfilePage`.
    ///
    /// # Errors
    ///
    /// [`ApiError::Http`], [`ApiError::Network`], or [`ApiError::Parse`].
    pub fn download_files_for(
        &self,
        remote_id: &str,
        kind: SubmissionKind,
    ) -> Result<Vec<DownloadFile>, ApiError> {
        let url = format!("{}/ProfilePage", self.item_for(remote_id, kind)?);
        let profile: ProfileWire = self.get(&url)?;
        let mut raw: Vec<(Option<i64>, DownloadFile)> = profile
            .files
            .unwrap_or_default()
            .into_iter()
            .filter(|f| !f.archived)
            .filter_map(|f| {
                let name = f.name.filter(|n| !n.trim().is_empty())?;
                let url = f
                    .download_url
                    .filter(|u| u.starts_with("https://") && !u.chars().any(char::is_control))?;
                Some((
                    f.added,
                    DownloadFile {
                        url,
                        name,
                        size: f.size,
                        md5_checksum: f.md5_checksum.filter(|s| !s.trim().is_empty()),
                    },
                ))
            })
            .collect();
        raw.sort_by_key(|(added, _)| std::cmp::Reverse(*added));
        Ok(raw.into_iter().map(|(_, f)| f).collect())
    }

    /// Downloadable non-archived files with direct download URLs from `GameBanana`'s `ProfilePage`.
    ///
    /// # Errors
    ///
    /// [`ApiError::Http`], [`ApiError::Network`], or [`ApiError::Parse`].
    pub fn download_files(
        &self,
        remote_id: &str,
        audio: bool,
    ) -> Result<Vec<DownloadFile>, ApiError> {
        self.download_files_for(remote_id, SubmissionKind::from_audio(audio))
    }

    /// Fetch Deadlock WIPs directly from `GameBanana`'s `/Wip/Index` API.
    ///
    /// # Errors
    ///
    /// [`ApiError::Http`], [`ApiError::Network`], or [`ApiError::Parse`].
    pub fn list_deadlock_wips(&self, max_pages: u32) -> Result<Vec<ModDto>, ApiError> {
        let pages = max_pages.clamp(1, 20);
        let mut out = Vec::new();
        let mut seen = BTreeSet::new();

        for page in 1..=pages {
            let url = format!(
                "{}/Wip/Index?_nPerpage=50&_aFilters[Generic_Game]={DEADLOCK_GAME_ID}&_nPage={page}&_sSort=Generic_Oldest",
                self.base
            );
            let env: Envelope<SubfeedRecordWire> = self.get(&url)?;
            check_envelope_error(env.error.as_deref())?;
            if env.records.is_empty() {
                break;
            }
            for rec in env.records {
                let Some(id_num) = rec.id_row else {
                    continue;
                };
                if let Some(model) = rec.model_name.as_deref()
                    && model != "Wip"
                {
                    continue;
                }
                let Some(name) = rec
                    .name
                    .map(|n| n.trim().to_owned())
                    .filter(|n| !n.is_empty())
                else {
                    continue;
                };
                let remote_id = id_num.to_string();
                if !seen.insert(remote_id.clone()) {
                    continue;
                }
                let images = extract_preview_images(rec.preview_media);
                let category = rec
                    .sub_category
                    .and_then(|c| c.name)
                    .filter(|s| !s.trim().is_empty())
                    .or_else(|| {
                        rec.root_category
                            .and_then(|c| c.name)
                            .filter(|s| !s.trim().is_empty())
                    });
                let remote_url = rec
                    .profile_url
                    .filter(|u| u.starts_with("https://") && is_gamebanana_wip_url(u))
                    .unwrap_or_else(|| format!("https://gamebanana.com/wips/{remote_id}"));
                let updated_ts = rec.date_updated.or(rec.date_modified).or(rec.date_added);
                out.push(ModDto {
                    id: format!("{WIP_ID_PREFIX}{remote_id}"),
                    remote_id,
                    name,
                    description: None,
                    remote_url: Some(remote_url),
                    category,
                    author: rec
                        .submitter
                        .and_then(|s| s.name)
                        .filter(|s| !s.trim().is_empty()),
                    likes: rec.like_count.unwrap_or(0),
                    download_count: 0,
                    downloadable: rec.has_files,
                    images,
                    thumbnail_url: None,
                    hero: None,
                    is_audio: false,
                    is_wip: true,
                    is_nsfw: rec.is_nsfw || is_nsfw_visibility(rec.initial_visibility.as_deref()),
                    remote_added_at: rec.date_added.and_then(unix_secs_to_iso8601),
                    remote_updated_at: updated_ts.and_then(unix_secs_to_iso8601),
                    files_updated_at: None,
                    mod_author_id: None,
                    metadata: None,
                });
            }
            if env.meta.complete {
                break;
            }
        }
        out.sort_by(|a, b| {
            b.last_updated()
                .cmp(&a.last_updated())
                .then_with(|| b.remote_added_at.cmp(&a.remote_added_at))
                .then_with(|| b.likes.cmp(&a.likes))
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(out)
    }

    /// Fetch Deadlock mods directly from GameBanana's Subfeed API (fallback when
    /// the Deadlock Mods API is unreachable).
    ///
    /// # Errors
    ///
    /// [`ApiError::Http`], [`ApiError::Network`], or [`ApiError::Parse`].
    pub fn list_deadlock_mods(&self, max_pages: u32) -> Result<Vec<ModDto>, ApiError> {
        let pages = max_pages.clamp(1, 10);
        let mut out = Vec::new();
        let mut seen = BTreeSet::new();

        for page in 1..=pages {
            let url = format!(
                "{}/Game/{DEADLOCK_GAME_ID}/Subfeed?_nPage={page}&_sSort=default",
                self.base
            );
            let env: Envelope<SubfeedRecordWire> = self.get(&url)?;
            check_envelope_error(env.error.as_deref())?;
            if env.records.is_empty() {
                break;
            }
            for rec in env.records {
                let Some(id_num) = rec.id_row else {
                    continue;
                };
                let model = rec.model_name.as_deref().unwrap_or("Mod");
                let Some(kind) = SubmissionKind::from_name(model) else {
                    continue;
                };
                let Some(name) = rec.name.filter(|n| !n.trim().is_empty()) else {
                    continue;
                };
                let remote_id = id_num.to_string();
                if !seen.insert((kind, remote_id.clone())) {
                    continue;
                }
                let images = extract_preview_images(rec.preview_media);
                let thumbnail_url = images.first().cloned();
                let id = if kind.is_wip() {
                    format!("{WIP_ID_PREFIX}{remote_id}")
                } else {
                    format!("gb-{remote_id}")
                };
                let updated_ts = rec.date_updated.or(rec.date_modified).or(rec.date_added);
                out.push(ModDto {
                    id,
                    remote_id,
                    name,
                    description: None,
                    remote_url: rec.profile_url,
                    category: rec
                        .sub_category
                        .and_then(|c| c.name)
                        .or_else(|| rec.root_category.and_then(|c| c.name)),
                    author: rec.submitter.and_then(|s| s.name),
                    likes: rec.like_count.unwrap_or(0),
                    download_count: 0,
                    downloadable: rec.has_files,
                    images,
                    thumbnail_url,
                    hero: None,
                    is_audio: kind.is_audio(),
                    is_wip: kind.is_wip(),
                    is_nsfw: rec.is_nsfw || is_nsfw_visibility(rec.initial_visibility.as_deref()),
                    remote_added_at: rec.date_added.and_then(unix_secs_to_iso8601),
                    remote_updated_at: updated_ts.and_then(unix_secs_to_iso8601),
                    files_updated_at: None,
                    mod_author_id: None,
                    metadata: None,
                });
            }
            if env.meta.complete {
                break;
            }
        }
        Ok(out)
    }

    /// One page (1-based) of the changelog, newest first.
    ///
    /// # Errors
    ///
    /// [`ApiError::Http`], [`ApiError::Network`] or [`ApiError::Parse`], as
    /// [`GameBananaClient::files`].
    pub fn changelog_for(
        &self,
        remote_id: &str,
        kind: SubmissionKind,
        page: u32,
    ) -> Result<Page<ChangelogEntry>, ApiError> {
        let url = format!(
            "{}/Updates?_nPage={}&_nPerpage={PER_PAGE}",
            self.item_for(remote_id, kind)?,
            page.max(1)
        );
        let env: Envelope<UpdateWire> = self.get(&url)?;
        check_envelope_error(env.error.as_deref())?;
        let items = env
            .records
            .into_iter()
            .filter(|u| !u.trashed && !u.private)
            .map(|u| ChangelogEntry {
                title: u.title.unwrap_or_default(),
                version: u.version.filter(|v| !v.trim().is_empty()),
                added: u.added,
                changes: u
                    .changes
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|c| {
                        Some((c.cat.unwrap_or_default(), c.text.filter(|t| !t.is_empty())?))
                    })
                    .collect(),
                text: u.text.unwrap_or_default(),
            })
            .collect();
        Ok(Page {
            items,
            total: env.meta.count,
            complete: env.meta.complete,
        })
    }

    /// One page (1-based) of the changelog, newest first.
    ///
    /// # Errors
    ///
    /// [`ApiError::Http`], [`ApiError::Network`] or [`ApiError::Parse`].
    pub fn changelog(
        &self,
        remote_id: &str,
        audio: bool,
        page: u32,
    ) -> Result<Page<ChangelogEntry>, ApiError> {
        self.changelog_for(remote_id, SubmissionKind::from_audio(audio), page)
    }

    /// One page (1-based) of comments, or [`Comments::Hidden`] when the
    /// author turned them off.
    ///
    /// # Errors
    ///
    /// [`ApiError::Http`], [`ApiError::Network`] or [`ApiError::Parse`], as
    /// [`GameBananaClient::files`].
    pub fn comments_for(
        &self,
        remote_id: &str,
        kind: SubmissionKind,
        page: u32,
    ) -> Result<Comments, ApiError> {
        let url = format!(
            "{}/Posts?_nPage={}&_nPerpage={PER_PAGE}",
            self.item_for(remote_id, kind)?,
            page.max(1)
        );
        let env: Envelope<CommentWire> = self.get(&url)?;
        if let Some(code) = env
            .error
            .as_deref()
            .map(str::trim)
            .filter(|c| !c.is_empty())
        {
            if code == "COMMENT_MODE_HIDDEN" {
                return Ok(Comments::Hidden);
            }
            return Err(ApiError::Parse(format!("GameBanana error: {code}")));
        }
        let items = env
            .records
            .into_iter()
            .filter(|c| c.status.0)
            .filter_map(|c| {
                Some(Comment {
                    author: c.poster.and_then(|p| p.name).unwrap_or_default(),
                    added: c.added,
                    replies: c.replies.unwrap_or(0),
                    pinned: c.pin.unwrap_or(0) > 0,
                    text: c.text.filter(|t| !t.trim().is_empty())?,
                })
            })
            .collect();
        Ok(Comments::Page(Page {
            items,
            total: env.meta.count,
            complete: env.meta.complete,
        }))
    }

    /// One page (1-based) of comments, or [`Comments::Hidden`] when the
    /// author turned them off.
    ///
    /// # Errors
    ///
    /// [`ApiError::Http`], [`ApiError::Network`] or [`ApiError::Parse`].
    pub fn comments(&self, remote_id: &str, audio: bool, page: u32) -> Result<Comments, ApiError> {
        self.comments_for(remote_id, SubmissionKind::from_audio(audio), page)
    }

    /// Fetch a `GameBanana` collection (`/Collection/{id}/ProfilePage`) and
    /// extract the submission items it links.
    ///
    /// # Errors
    ///
    /// [`ApiError::Parse`] if `id` is empty or non-numeric or decode fails;
    /// [`ApiError::Http`], [`ApiError::Network`] on transport failures.
    pub fn collection(&self, id: &str) -> Result<GameBananaCollection, ApiError> {
        let trimmed = id.trim();
        if trimmed.is_empty() || !trimmed.bytes().all(|b| b.is_ascii_digit()) {
            return Err(ApiError::Parse(format!(
                "invalid GameBanana collection id: {id:?}"
            )));
        }
        let url = format!("{}/Collection/{trimmed}/ProfilePage", self.base);
        let wire: CollectionWire = self.get(&url)?;
        let raw_items = if wire.collection_items.is_empty() {
            wire.submissions
        } else {
            wire.collection_items
        };
        let items = raw_items
            .into_iter()
            .filter_map(|mut raw| {
                let entry = if let Some(inner) = raw.inner.take() {
                    *inner
                } else {
                    raw
                };
                let row_id = entry.id_row?.to_string();
                let model_name = entry.model_name.unwrap_or_else(|| "Mod".to_owned());
                let name = entry.name.filter(|s| !s.trim().is_empty())?;
                Some(CollectionItem {
                    id: row_id,
                    name,
                    model_name,
                    url: entry.profile_url,
                })
            })
            .collect();
        Ok(GameBananaCollection {
            id: trimmed.to_owned(),
            name: wire
                .name
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| format!("Collection {trimmed}")),
            items,
        })
    }
}

/// Normalize WIP flags on `mods` and replace synthetic `gb-wip-*` entries with
/// `wips`, skipping any `remote_id` already present from the primary catalog API.
/// Returns `true` when `mods` changed.
pub fn merge_gamebanana_wips(mods: &mut Vec<ModDto>, wips: Vec<ModDto>) -> bool {
    let mut changed = false;
    for m in mods.iter_mut() {
        if m.is_wip_submission() && !m.is_wip {
            m.is_wip = true;
            changed = true;
        }
    }

    let prev_wips: Vec<ModDto> = mods
        .iter()
        .filter(|m| m.id.starts_with(WIP_ID_PREFIX))
        .cloned()
        .collect();
    mods.retain(|m| !m.id.starts_with(WIP_ID_PREFIX));

    let mut covered_remote_ids = BTreeSet::new();
    for m in mods.iter() {
        if m.is_wip && !m.remote_id.is_empty() {
            covered_remote_ids.insert(m.remote_id.clone());
        }
    }

    let base_len = mods.len();
    for mut wip in wips {
        if wip.remote_id.is_empty() || !covered_remote_ids.insert(wip.remote_id.clone()) {
            continue;
        }
        wip.is_wip = true;
        wip.is_audio = false;
        if !wip.id.starts_with(WIP_ID_PREFIX) {
            wip.id = format!("{WIP_ID_PREFIX}{}", wip.remote_id);
        }
        mods.push(wip);
    }

    changed || prev_wips.as_slice() != &mods[base_len..]
}
