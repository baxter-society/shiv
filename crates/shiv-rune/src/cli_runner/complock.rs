//! CompLock status and in-place pack/config update CLI subcommands.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use shiv_api::{
    ASSET_ORIGINS, COMPLOCK_MIRROR_ORIGIN, Client, complock_mirror_text, release_asset_text,
};
use shiv_core::complock::{
    self, MIRROR_SITE, PackLoad, Pak, claim_reusable, gameinfo_matches_pack, load_enhanced_hud,
    load_pack, locate_reusable, pack_cache_dir, part_url, part_url_for_tag, revision, unpack_pak,
};
use shiv_core::drift::{Drift, drift};
use shiv_core::game::{self, GamePaths};
use shiv_core::install::{InstallGuard, ModMeta, SlotChoice, install_files_in_slots};
use shiv_core::mount::sync_shard_mounts;
use shiv_core::perf::{self, ConfigEntry};
use shiv_core::profiles;
use shiv_core::sidecar;

use super::resolve_paths;

const USER_AGENT: &str = concat!("shiv/", env!("CARGO_PKG_VERSION"));
const MAX_COMPLOCK_ARTIFACT_BYTES: u64 = 2 * 1024 * 1024;

fn fetch_complock_artifact(url: &str) -> Result<String, String> {
    let cap = if url == complock::MIRROR_SIG_URL || url == complock::ARTIFACT_SIG_URL {
        u64::try_from(complock::MAX_SIG_BYTES).unwrap_or(u64::MAX)
    } else {
        MAX_COMPLOCK_ARTIFACT_BYTES
    };
    if url.starts_with(MIRROR_SITE) {
        complock_mirror_text(url, USER_AGENT, cap).map_err(|e| e.to_string())
    } else {
        release_asset_text(url, USER_AGENT, cap).map_err(|e| e.to_string())
    }
}

fn load_live_pack() -> PackLoad {
    let cache = pack_cache_dir();
    let pack = load_pack(fetch_complock_artifact, cache.as_deref());
    let enhanced = load_enhanced_hud(fetch_complock_artifact, cache.as_deref());
    pack.with_enhanced_hud(enhanced)
}

fn merge_pack_entries_preserving_fov(current: &[ConfigEntry], pack: &PackLoad) -> Vec<ConfigEntry> {
    let mut entries = pack.entries();
    if let Some(fov_cvar) = pack.fov().map(|f| f.cvar.as_str())
        && let Some(cur_fov) = current
            .iter()
            .find(|e| e.path.last().map(String::as_str) == Some(fov_cvar))
    {
        if let Some(slot) = entries
            .iter_mut()
            .find(|e| e.path.last().map(String::as_str) == Some(fov_cvar))
        {
            slot.value.clone_from(&cur_fov.value);
        } else {
            entries.push(cur_fov.clone());
        }
    }
    entries
}

fn allowed_origins_for(url: &str) -> Vec<String> {
    let mut allowed: Vec<String> = ASSET_ORIGINS.iter().map(|s| (*s).to_owned()).collect();
    if url.starts_with(COMPLOCK_MIRROR_ORIGIN) {
        allowed.push(COMPLOCK_MIRROR_ORIGIN.to_owned());
    }
    allowed
}

type StagedPackParts = (Vec<PathBuf>, Vec<(usize, complock::Part)>);

fn download_and_unpack_pak(
    pak: &Pak,
    release_tag: Option<&str>,
    addons_dir: &Path,
    staging_dir: &Path,
) -> Result<StagedPackParts, String> {
    let client = Client::new(crate::DEFAULT_API_URL);
    let cancel = AtomicBool::new(false);
    let mut final_paths = Vec::with_capacity(pak.parts.len());
    let mut reused = Vec::new();

    for (part_idx, part) in pak.parts.iter().enumerate() {
        if let Ok(Some(_)) = locate_reusable(addons_dir, part) {
            reused.push((part_idx, part.clone()));
            final_paths.push(staging_dir.join(&part.name));
            continue;
        }
        let staged_vpk = staging_dir.join(&part.name);
        let mut piece_paths = Vec::with_capacity(part.urls.len());
        for (u_idx, raw_url) in part.urls.iter().enumerate() {
            let piece_file = staging_dir.join(format!("{part_idx}_{u_idx}.z"));
            let primary = part_url_for_tag(raw_url, release_tag)
                .ok_or_else(|| format!("invalid CompLock piece URL: {raw_url}"))?;
            let mut candidates = vec![primary];
            if let Some(latest) = part_url(raw_url)
                && !candidates.contains(&latest)
            {
                candidates.push(latest);
            }
            let mut last_err = String::new();
            let mut ok = false;
            for url in &candidates {
                let allowed = allowed_origins_for(url);
                match client.fetch_cancellable(url, &piece_file, &cancel, |_, _| {}, Some(&allowed))
                {
                    Ok(()) => {
                        ok = true;
                        break;
                    }
                    Err(e) => {
                        let _ = fs::remove_file(&piece_file);
                        last_err = e.to_string();
                    }
                }
            }
            if !ok {
                return Err(format!(
                    "failed to download CompLock part {}: {last_err}",
                    part.name
                ));
            }
            piece_paths.push(piece_file);
        }
        unpack_pak(
            &piece_paths,
            &staged_vpk,
            part.crc,
            part.size,
            part.csize,
            part.urls.first().map_or("", String::as_str),
            part.sha256.as_deref(),
        )?;
        final_paths.push(staged_vpk);
    }
    Ok((final_paths, reused))
}

pub(crate) fn run_complock_status() -> Result<(), String> {
    let (_, paths) = resolve_paths()?;
    let pack = load_live_pack();
    let installed = sidecar::group_all_shards(&paths.addons);

    println!("CompLock pack: {} ({:?})", pack.game(), pack.origin());
    if let Some(req) = pack.requires_shiv() {
        println!("Note: newer pack requires Shiv {req} or later.");
    }

    let has_complock_mods = installed.iter().any(|item| {
        item.sidecar
            .as_ref()
            .is_some_and(|sc| sc.mod_id.starts_with(complock::MOD_PREFIX))
    });
    let gi_state = if !has_complock_mods {
        "not managed by CompLock"
    } else if let Ok(current) = perf::read_current(&paths) {
        if current.is_empty() {
            "not managed by CompLock"
        } else if gameinfo_matches_pack(&current, &pack) {
            "up to date"
        } else {
            "update available"
        }
    } else {
        "unreadable"
    };
    println!("gameinfo.gi:   {gi_state}");

    let mut count = 0usize;
    for item in &installed {
        let Some(sc) = item.sidecar.as_ref() else {
            continue;
        };
        if !sc.mod_id.starts_with(complock::MOD_PREFIX) {
            continue;
        }
        count += 1;
        let pub_state = pack.published(&sc.mod_id);
        let status = match drift(item, &pub_state) {
            Drift::Pristine => "up to date",
            Drift::UpdateAvailable => "update available",
            Drift::Modified => "modified locally",
            Drift::Retired => "retired",
            Drift::Untracked => "custom/unknown",
        };
        let ver = sc
            .version_label
            .as_deref()
            .or(sc.version.as_deref())
            .unwrap_or("-");
        println!("  - {} ({}, {ver}): {status}", sc.name, sc.mod_id);
    }
    if count == 0 {
        println!("Installed CompLock packs: none");
    }
    Ok(())
}

pub(crate) fn run_complock_update() -> Result<(), String> {
    let (_, paths) = resolve_paths()?;
    if game::running_at(&paths.root) {
        return Err("cannot update CompLock while Deadlock is running".to_owned());
    }
    let updated = update_installed_complock(&paths)?;
    if updated == 0 {
        println!("CompLock is already up to date.");
    }
    Ok(())
}

fn resolve_release_pak<'a>(
    pack: &'a PackLoad,
    mod_id: &str,
    prefs: &shiv_core::settings::CompLockPreferences,
) -> Option<&'a Pak> {
    if mod_id == format!("{}{}", complock::MOD_PREFIX, complock::HUD_ID)
        && let Some(hud) = pack.hud()
    {
        let choice_idx = prefs
            .hud_choice
            .as_deref()
            .and_then(|id| hud.choices.iter().position(|c| c.id == id))
            .or_else(|| hud.choices.iter().position(|c| c.default))
            .unwrap_or(0);
        if let Some(pak) = prefs
            .hud_enhanced
            .then(|| {
                pack.enhanced_hud()
                    .and_then(|enh| enh.pak_for_flags(hud, choice_idx, &[]))
            })
            .flatten()
            .or_else(|| hud.pak_for_flags(choice_idx, &[]))
        {
            return Some(pak);
        }
    }
    pack.release_for(mod_id, None)
}

/// Updates any outdated installed CompLock packs and refreshes managed `gameinfo.gi`
/// settings in place. Returns the number of items updated (packs + config).
pub(crate) fn update_installed_complock(paths: &GamePaths) -> Result<usize, String> {
    let pack = load_live_pack();
    if let Some(req) = pack.requires_shiv() {
        eprintln!(
            "warning: latest CompLock pack requires Shiv {req} — run `shiv self-update` first."
        );
    }

    let settings = shiv_core::settings::load();
    let mut updated = 0usize;
    let installed = sidecar::group_all_shards(&paths.addons);
    let reserved_last = pack.last_slot();
    let mut has_complock_mods = false;

    for item in &installed {
        let Some(sc) = item.sidecar.as_ref() else {
            continue;
        };
        if !sc.mod_id.starts_with(complock::MOD_PREFIX) {
            continue;
        }
        has_complock_mods = true;
        let pub_state = pack.published(&sc.mod_id);
        if drift(item, &pub_state) != Drift::UpdateAvailable {
            continue;
        }
        if game::running_at(&paths.root) {
            return Err("cannot update CompLock while Deadlock is running".to_owned());
        }
        let Some(release_pak) = resolve_release_pak(&pack, &sc.mod_id, &settings.complock) else {
            continue;
        };
        let pak_rev = revision(release_pak);
        let release_tag = pack
            .enhanced_hud()
            .filter(|e| e.contains_revision(&pak_rev))
            .and_then(|e| e.release_tag.as_deref())
            .or_else(|| pack.release_tag());

        println!("Updating CompLock pack {}...", sc.name);
        let tempdir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let (final_paths, reused) =
            download_and_unpack_pak(release_pak, release_tag, &paths.addons, tempdir.path())?;

        let guard = InstallGuard::acquire(&paths.addons).map_err(|e| e.to_string())?;
        for (idx, part) in &reused {
            if let Ok(Some(claimed)) = claim_reusable(&paths.addons, part, guard.permit()) {
                let _ = fs::remove_file(&final_paths[*idx]);
                if fs::rename(&claimed.path, &final_paths[*idx]).is_err() {
                    let _ = fs::copy(&claimed.path, &final_paths[*idx]);
                }
            }
        }
        let meta = ModMeta {
            mod_id: sc.mod_id.clone(),
            name: sc.name.clone(),
            version: Some(pak_rev),
            version_label: Some(pack.game().to_owned()),
            thumbnail_url: sc.thumbnail_url.clone(),
            nsfw: false,
            hero: None,
            category: sc.category.clone(),
        };
        install_files_in_slots(
            &final_paths,
            meta,
            paths,
            || game::running_at(&paths.root),
            reserved_last,
            Some(SlotChoice::Replace),
            guard.permit(),
        )
        .map_err(|e| e.to_string())?;
        println!("Updated CompLock pack {} to {}.", sc.name, pack.game());
        updated += 1;
    }

    if has_complock_mods
        && !pack.entries_slice().is_empty()
        && let Ok(current) = perf::read_current(paths)
        && !current.is_empty()
        && !gameinfo_matches_pack(&current, &pack)
    {
        if game::running_at(&paths.root) {
            return Err("cannot update CompLock gameinfo.gi while Deadlock is running".to_owned());
        }
        let merged = merge_pack_entries_preserving_fov(&current, &pack);
        perf::apply(paths, &merged).map_err(|e| e.to_string())?;
        let _ = profiles::save_active_gameinfo(paths, Some(profiles::GameinfoPresetKind::CompLock));
        println!("Updated CompLock gameinfo.gi config to {}.", pack.game());
        updated += 1;
    }

    if updated > 0 {
        sync_shard_mounts(paths).map_err(|e| e.to_string())?;
    }
    Ok(updated)
}
