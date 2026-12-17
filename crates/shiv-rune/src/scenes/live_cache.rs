//! Live catalog, hero-icon, and CompLock preview cache for `--scene` screenshot renders.
//!
//! Prepared once per screenshot run via `shiv --prepare-scene-cache <dir>` and read by
//! `scenes.rs` when `SHIV_SCENE_LIVE_DIR=<dir>` is set so every theme/mode variant renders
//! identical real mods and real images without redundant network requests.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use shiv_api::{
    Client, GameBananaClient, HeroIconEntry, ModDto, fetch_hero_icons, merge_gamebanana_wips,
};
use shiv_app::catalog_cache;
use shiv_app::pack_store::PackStore;
use shiv_app::thumbs::{Cache, DISPLAY_H, DISPLAY_W, PixelBuffer, RgbaImage, Shape, thumb_url};
use shiv_core::complock::{PackLoad, site_url};

use crate::browse::{BrowseState, LoadStatus, build_catalog_bundle};
use crate::thumbs_pool::ThumbPixels;

pub(super) const LIVE_DIR_ENV: &str = "SHIV_SCENE_LIVE_DIR";

const HERO_ICONS_FILE: &str = "hero-icons.tsv";
const THUMBS_INDEX_FILE: &str = "thumbs.tsv";
const HERO_IMAGES_INDEX_FILE: &str = "hero-images.tsv";
const COMPLOCK_INDEX_FILE: &str = "complock-previews.tsv";

/// Number of top sorted Browse mods whose cover thumbnails are pre-fetched by default.
const BROWSE_THUMB_PREFETCH: usize = 24;
const BROWSE_THUMB_PREFETCH_ENV: &str = "SHIV_SCENE_THUMB_PREFETCH";
const BROWSE_THUMB_PREFETCH_MAX: usize = 120;

fn browse_thumb_prefetch() -> usize {
    std::env::var(BROWSE_THUMB_PREFETCH_ENV)
        .ok()
        .and_then(|v| v.trim().parse::<usize>().ok())
        .map_or(BROWSE_THUMB_PREFETCH, |n| {
            n.clamp(BROWSE_THUMB_PREFETCH, BROWSE_THUMB_PREFETCH_MAX)
        })
}
/// Minimum thumbnails required for a live cache preparation to be considered healthy.
const MIN_REQUIRED_THUMBS: usize = 8;
/// Parallel worker threads used when fetching images into the cache directory.
const FETCH_WORKERS: usize = 8;

/// Fetch live Deadlock Mods catalog, hero icons, mod thumbnails, and CompLock preview
/// images into `dir` so subsequent `--scene` renders can load them instantly from disk.
pub(crate) fn prepare_live_cache(dir: &Path, api_url: &str) -> Result<String, String> {
    fs::create_dir_all(dir).map_err(|e| format!("create {}: {e}", dir.display()))?;

    let catalog = fetch_live_catalog(api_url)?;
    catalog_cache::save_to(dir, None, &catalog).map_err(|e| format!("save catalog cache: {e}"))?;

    let hero_icons = fetch_hero_icons().unwrap_or_default();
    write_hero_icons(dir, &hero_icons)?;

    let pack = PackStore::system(env!("CARGO_PKG_VERSION")).current();

    // Sort catalog identically to Browse's default view (MostDownloaded, SFW) so we
    // pre-fetch the exact cards visible on screen.
    let mut browse = BrowseState::new();
    browse.bundle = build_catalog_bundle(catalog, Vec::new());
    browse.set_hero_icons(hero_icons.clone());
    browse.refresh_active_sources();

    let mut thumb_urls = Vec::new();
    let mut seen_thumbs = BTreeSet::new();
    let mut hero_urls = Vec::new();
    let mut seen_heroes = BTreeSet::new();

    if let Some(hud_thumb) = complock_hud_thumb_url(&pack)
        && seen_thumbs.insert(hud_thumb.clone())
    {
        thumb_urls.push(hud_thumb);
    }

    for &idx in browse.filtered.iter().take(browse_thumb_prefetch()) {
        let Some(m) = browse.bundle.mods.get(idx) else {
            continue;
        };
        if let Some(url) = thumb_url(m)
            && seen_thumbs.insert(url.clone())
        {
            thumb_urls.push(url);
        }
        if let Some(hero) = m.hero.as_deref()
            && let Some((_, url)) = browse.hero_icon_for_name(hero)
            && seen_heroes.insert(url.to_owned())
        {
            hero_urls.push(url.to_owned());
        }
    }

    let complock_urls = collect_complock_preview_urls(&pack);

    let thumbs_ok = fetch_image_bucket(
        dir,
        "thumb",
        THUMBS_INDEX_FILE,
        &thumb_urls,
        Shape::Fill(DISPLAY_W, DISPLAY_H),
    )?;
    let heroes_ok = fetch_image_bucket(
        dir,
        "hero",
        HERO_IMAGES_INDEX_FILE,
        &hero_urls,
        Shape::Fit(48, 48),
    )?;
    let complock_ok = fetch_image_bucket(
        dir,
        "complock",
        COMPLOCK_INDEX_FILE,
        &complock_urls,
        Shape::Fit(640, 360),
    )?;

    if thumbs_ok < MIN_REQUIRED_THUMBS {
        return Err(format!(
            "only fetched {thumbs_ok}/{} browse thumbnails (minimum {MIN_REQUIRED_THUMBS})",
            thumb_urls.len()
        ));
    }
    if complock_ok == 0 && !complock_urls.is_empty() {
        return Err(format!(
            "fetched 0/{} CompLock preview images",
            complock_urls.len()
        ));
    }

    Ok(format!(
        "prepared scene cache in {}: {} mods, {thumbs_ok}/{} thumbs, {heroes_ok}/{} hero icons, {complock_ok}/{} CompLock previews",
        dir.display(),
        browse.bundle.mods.len(),
        thumb_urls.len(),
        hero_urls.len(),
        complock_urls.len(),
    ))
}

pub(super) fn live_cache_dir() -> Option<PathBuf> {
    let raw = std::env::var_os(LIVE_DIR_ENV)?;
    if raw.is_empty() {
        return None;
    }
    let path = PathBuf::from(raw);
    path.is_dir().then_some(path)
}

/// Populates `browse` with the live catalog, hero icons, and pre-fetched thumbnails from
/// `SHIV_SCENE_LIVE_DIR`. Returns `true` if live data was loaded.
pub(super) fn try_seed_browse_live(browse: &mut BrowseState) -> bool {
    let Some(dir) = live_cache_dir() else {
        return false;
    };
    let Some(cached) = catalog_cache::load_from(&dir) else {
        return false;
    };

    browse.status = LoadStatus::Ready;
    browse.gamebanana_enabled = true;
    browse.active_source = shiv_app::source_filter::SourceKey::All;

    let hero_icons = read_hero_icons(&dir);
    browse.set_hero_icons(hero_icons);

    load_image_bucket(&dir, THUMBS_INDEX_FILE, &mut browse.thumb_pixels, true);
    load_image_bucket(
        &dir,
        HERO_IMAGES_INDEX_FILE,
        &mut browse.hero_icon_pixels,
        false,
    );

    browse.bundle = build_catalog_bundle(cached.mods, Vec::new());
    browse.status = LoadStatus::Ready;
    browse.refresh_active_sources();

    if let Some(first_id) = browse
        .filtered
        .first()
        .and_then(|&idx| browse.bundle.mods.get(idx))
        .map(|m| m.id.clone())
    {
        browse.installed_ids.insert(first_id);
    }
    true
}

/// Overlays real CompLock preview images from `SHIV_SCENE_LIVE_DIR` onto `pixels`.
pub(super) fn apply_complock_previews(pixels: &mut ThumbPixels) -> bool {
    let Some(dir) = live_cache_dir() else {
        return false;
    };
    load_image_bucket(&dir, COMPLOCK_INDEX_FILE, pixels, false) > 0
}

pub(super) fn complock_hud_thumb_url(pack: &PackLoad) -> Option<String> {
    let hud = pack.hud()?;
    hud.shots.iter().find_map(|s| site_url(&s.src)).or_else(|| {
        hud.choices
            .iter()
            .filter_map(|c| c.poster.as_deref())
            .find_map(site_url)
    })
}

fn fetch_live_catalog(api_url: &str) -> Result<Vec<ModDto>, String> {
    let client = Client::new(api_url);
    let allow_gb_fallback = api_url == crate::DEFAULT_API_URL;
    let wips = if allow_gb_fallback {
        GameBananaClient::default()
            .list_deadlock_wips(20)
            .ok()
            .filter(|w| !w.is_empty())
    } else {
        None
    };
    let mut mods = match client.list_mods() {
        Ok(mods) if !mods.is_empty() => mods,
        Ok(_) if allow_gb_fallback => GameBananaClient::default()
            .list_deadlock_mods(4)
            .map_err(|e| format!("GameBanana catalog fallback failed: {e}"))?,
        Ok(_) => return Err("catalog API returned zero mods".to_owned()),
        Err(err) if allow_gb_fallback => GameBananaClient::default()
            .list_deadlock_mods(4)
            .map_err(|gb_err| {
                format!("catalog API failed ({err}); GameBanana fallback failed ({gb_err})")
            })?,
        Err(err) => return Err(format!("catalog API failed: {err}")),
    };
    if let Some(wips) = wips {
        merge_gamebanana_wips(&mut mods, wips);
    }
    Ok(mods)
}

fn collect_complock_preview_urls(pack: &PackLoad) -> Vec<String> {
    let mut urls = Vec::new();
    let mut seen = BTreeSet::new();
    let mut push = |raw: Option<&str>| {
        if let Some(url) = raw.and_then(site_url)
            && seen.insert(url.clone())
        {
            urls.push(url);
        }
    };

    if let Some(fov) = pack.fov() {
        push(fov.src.as_deref());
    }
    if let Some(hud) = pack.hud() {
        for shot in &hud.shots {
            push(Some(shot.src.as_str()));
        }
        for choice in &hud.choices {
            push(choice.poster.as_deref());
        }
    }
    for opt in pack.options() {
        push(opt.before.as_deref());
        push(opt.after.as_deref());
        for pic in &opt.pics {
            push(Some(pic.src.as_str()));
        }
    }
    urls
}

struct FetchedImage {
    idx: usize,
    url: String,
    file: String,
    width: u32,
    height: u32,
}

fn fetch_image_bucket(
    dir: &Path,
    prefix: &str,
    index_name: &str,
    urls: &[String],
    shape: Shape,
) -> Result<usize, String> {
    let entries: Mutex<Vec<FetchedImage>> = Mutex::new(Vec::new());
    let next_idx = std::sync::atomic::AtomicUsize::new(0);
    let cache = Cache::<RgbaImage>::fetching(16 * 1024 * 1024, shape);
    let workers = FETCH_WORKERS.min(urls.len().max(1));

    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let i = next_idx.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(url) = urls.get(i) else {
                        break;
                    };
                    let Some(img) = cache.fetch_uncached(url) else {
                        continue;
                    };
                    let filename = format!("{prefix}-{i:03}.rgba");
                    let path = dir.join(&filename);
                    if fs::write(&path, img.rgba()).is_ok()
                        && let Ok(mut guard) = entries.lock()
                    {
                        guard.push(FetchedImage {
                            idx: i,
                            url: url.clone(),
                            file: filename,
                            width: img.width(),
                            height: img.height(),
                        });
                    }
                }
            });
        }
    });

    let mut rows = entries
        .into_inner()
        .map_err(|_| "image fetch lock poisoned".to_owned())?;
    rows.sort_by_key(|r| r.idx);

    let mut index = String::new();
    for r in &rows {
        let clean_url = r.url.replace(['\t', '\r', '\n'], "");
        let _ = writeln!(index, "{clean_url}\t{}\t{}\t{}", r.file, r.width, r.height);
    }
    fs::write(dir.join(index_name), index).map_err(|e| format!("write {index_name}: {e}"))?;
    Ok(rows.len())
}

fn load_image_bucket(
    dir: &Path,
    index_name: &str,
    pixels: &mut ThumbPixels,
    with_obscured: bool,
) -> usize {
    let Ok(raw) = fs::read_to_string(dir.join(index_name)) else {
        return 0;
    };
    let mut loaded = 0;
    for line in raw.lines() {
        let mut parts = line.split('\t');
        let (Some(url), Some(file), Some(w_str), Some(h_str)) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let (Ok(w), Ok(h)) = (w_str.parse::<u32>(), h_str.parse::<u32>()) else {
            continue;
        };
        let Ok(rgba) = fs::read(dir.join(file)) else {
            continue;
        };
        let expected = (w as usize).saturating_mul(h as usize).saturating_mul(4);
        if rgba.len() != expected {
            continue;
        }
        pixels.insert_rgba(url.to_owned(), w, h, rgba);
        if with_obscured {
            pixels.ensure_obscured(url);
        }
        loaded += 1;
    }
    loaded
}

fn write_hero_icons(dir: &Path, icons: &[HeroIconEntry]) -> Result<(), String> {
    let mut out = String::new();
    for icon in icons {
        let name = icon.name.replace(['\t', '\r', '\n'], " ");
        let class_name = icon.class_name.replace(['\t', '\r', '\n'], " ");
        let url = icon.icon_url.replace(['\t', '\r', '\n'], "");
        let _ = writeln!(out, "{name}\t{class_name}\t{url}");
    }
    fs::write(dir.join(HERO_ICONS_FILE), out).map_err(|e| format!("write {HERO_ICONS_FILE}: {e}"))
}

fn read_hero_icons(dir: &Path) -> Vec<HeroIconEntry> {
    let Ok(raw) = fs::read_to_string(dir.join(HERO_ICONS_FILE)) else {
        return Vec::new();
    };
    raw.lines()
        .filter_map(|line| {
            let mut parts = line.split('\t');
            Some(HeroIconEntry {
                name: parts.next()?.to_owned(),
                class_name: parts.next()?.to_owned(),
                icon_url: parts.next()?.to_owned(),
            })
        })
        .collect()
}
