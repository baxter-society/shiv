//! Background disk scan, CompLock VPK installation, and `gameinfo.gi` apply/restore workers.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use rune::AppHandle;
use shiv_api::Client;
use shiv_app::game_locator::locate_game;
use shiv_app::runtime::spawn_worker;
use shiv_core::complock::{
    self, BuilderPak, PackLoad, Pak, adopt_reused, claim_reusable, locate_reusable, part_url,
    part_url_for_tag, revision, unpack_pak,
};
use shiv_core::drift;
use shiv_core::game;
use shiv_core::install::{
    InstallError, InstallGuard, ModMeta, SlotChoice, install_files_in_slots, uninstall_with,
};
use shiv_core::perf::{self, Catalog, CatalogCache, ConfigEntry};
use shiv_core::reset;
use shiv_core::sidecar;

use super::{
    API_BASE, Hooks, InstalledBuilderHpBars, InstalledPackInfo, PackTransfer,
    is_complock_or_builder_mod,
};
use crate::activity::RetryTarget;
use crate::i18n;
use crate::ui_kit::Tone;

struct AddonScan {
    installed: BTreeMap<String, InstalledPackInfo>,
    hp_builder: Option<InstalledBuilderHpBars>,
    hp_restore_id: Option<String>,
    hitsound_on: bool,
    hitsound_restore_id: Option<String>,
}

struct DiskScan {
    addons: AddonScan,
    complock_disk: bool,
    complock_gameinfo_outdated: bool,
    has_backup: bool,
    current: Vec<ConfigEntry>,
}

fn find_matching_pak<'a>(
    vpk_path: &Path,
    all_paks: &[(String, &'a Pak)],
    only_mod_id: Option<&str>,
) -> Option<(String, &'a Pak)> {
    let len = fs::metadata(vpk_path).ok()?.len();
    let any_size_match = all_paks
        .iter()
        .filter(|(id, _)| only_mod_id.is_none_or(|target| id == target))
        .any(|(_, pak)| pak.parts.iter().any(|pt| pt.size == len));
    if !any_size_match {
        return None;
    }
    let crc = complock::crc32_file(vpk_path).ok()?;
    for (mod_id, pak) in all_paks {
        if only_mod_id.is_some_and(|target| mod_id != target) {
            continue;
        }
        if pak.parts.iter().any(|pt| pt.size == len && pt.crc == crc) {
            return Some((mod_id.clone(), *pak));
        }
    }
    None
}

fn record_builder_paks(addons: &Path, m: &sidecar::InstalledMod, out: &mut AddonScan) {
    let mod_enabled = m.is_enabled();
    for vpk in &m.vpks {
        if let Some(kind) = complock::detect_builder_pak(&vpk.file, m.sidecar.as_ref()) {
            let restore_id = m
                .sidecar
                .as_ref()
                .filter(|sc| reset::latest_backup(addons, &sc.mod_id).is_some())
                .map(|sc| sc.mod_id.clone());
            match kind {
                BuilderPak::HpBars { .. } => {
                    let should_replace = out
                        .hp_builder
                        .is_none_or(|prev| !prev.enabled && mod_enabled);
                    if should_replace {
                        out.hp_builder = Some(InstalledBuilderHpBars {
                            kind,
                            enabled: mod_enabled,
                        });
                    }
                    if out.hp_restore_id.is_none() || (mod_enabled && restore_id.is_some()) {
                        out.hp_restore_id = restore_id;
                    }
                }
                BuilderPak::Hitsound if mod_enabled && vpk.enabled => {
                    out.hitsound_on = true;
                    if out.hitsound_restore_id.is_none() {
                        out.hitsound_restore_id = restore_id;
                    }
                }
                BuilderPak::Hitsound => {}
            }
        }
    }
}

/// Worker body: scans `addons` against `pack` parts using `(size, crc32)` and builder signatures.
fn scan_addons_against_pack(addons: &Path, pack: &PackLoad) -> AddonScan {
    let grouped = sidecar::group_all_shards(addons);
    let all_paks = pack.all_mod_paks();
    let mut out = AddonScan {
        installed: BTreeMap::new(),
        hp_builder: None,
        hp_restore_id: None,
        hitsound_on: false,
        hitsound_restore_id: None,
    };

    for m in &grouped {
        if let Some(ref sc) = m.sidecar
            && sc.mod_id.starts_with(complock::MOD_PREFIX)
        {
            let untouched = drift::files_untouched(m);
            let mut version = if untouched == Some(true) {
                sc.version.clone()
            } else {
                None
            };
            if version.is_none() {
                for vpk in &m.vpks {
                    if !vpk.enabled {
                        continue;
                    }
                    if let Some((_, pak)) =
                        find_matching_pak(&vpk.file, &all_paks, Some(&sc.mod_id))
                    {
                        version = Some(revision(pak));
                        break;
                    }
                }
            }
            if version.is_none() && untouched.is_none() {
                version.clone_from(&sc.version);
            }
            out.installed.insert(
                sc.mod_id.clone(),
                InstalledPackInfo {
                    version,
                    enabled: m.is_enabled(),
                },
            );
        } else if m
            .sidecar
            .as_ref()
            .is_none_or(|sc| sidecar::is_local(&sc.mod_id))
        {
            for vpk in &m.vpks {
                if let Some((mod_id, pak)) = find_matching_pak(&vpk.file, &all_paks, None) {
                    out.installed.entry(mod_id).or_insert(InstalledPackInfo {
                        version: Some(revision(pak)),
                        enabled: m.is_enabled(),
                    });
                } else if let Some(ident) =
                    complock::inspect_vpk(&vpk.file, m.sidecar.as_ref()).identity
                    && let Some((mod_id, _)) = all_paks
                        .iter()
                        .find(|(_, pak)| pak.title.eq_ignore_ascii_case(&ident.title))
                {
                    out.installed
                        .entry(mod_id.clone())
                        .or_insert(InstalledPackInfo {
                            version: None,
                            enabled: m.is_enabled(),
                        });
                }
            }
        }
        record_builder_paks(addons, m, &mut out);
    }

    out
}

/// Worker body: scans installed CompLock packs and current `gameinfo.gi` ConVars.
fn scan_disk_blocking(pack: &PackLoad) -> DiskScan {
    let paths = locate_game().ok();
    let mut addons_scan = AddonScan {
        installed: BTreeMap::new(),
        hp_builder: None,
        hp_restore_id: None,
        hitsound_on: false,
        hitsound_restore_id: None,
    };
    let mut current = Vec::new();
    let mut complock_disk = false;
    let mut complock_gameinfo_outdated = false;
    let mut has_backup = false;

    if let Some(ref p) = paths {
        addons_scan = scan_addons_against_pack(&p.addons, pack);
        has_backup = perf::original_backup_path(p).exists()
            || p.gameinfo.with_file_name("gameinfo.gi.bak").exists();
        if let Ok(cur) = perf::read_current(p) {
            current = cur;
            complock_disk = !current.is_empty() && !addons_scan.installed.is_empty();
            complock_gameinfo_outdated = complock_disk
                && !pack.entries_slice().is_empty()
                && !complock::gameinfo_matches_pack(&current, pack);
        }
    }

    DiskScan {
        addons: addons_scan,
        complock_disk,
        complock_gameinfo_outdated,
        has_backup,
        current,
    }
}

pub(crate) fn refresh_disk_state<S: 'static>(s: &mut S, load_catalog: bool, hooks: Hooks<S>) {
    let write = hooks.write;
    let Some(handle) = (hooks.handle_of)(s) else {
        return;
    };
    let pack = (hooks.pack_store)(s).current();
    let st = write(s);
    if load_catalog && !st.catalog_phase.is_loading() && st.catalog_phase.catalog().is_none() {
        st.catalog_phase = super::CatalogPhase::Loading;
    }

    let on_disk_loaded = hooks.on_disk_loaded;
    let net_handle = handle.clone();
    spawn_worker(
        "shiv-rune-perf-load",
        move || {
            let disk = scan_disk_blocking(&pack);
            if !load_catalog {
                handle.update(move |app, _| {
                    apply_disk_payload(write(app), disk);
                    on_disk_loaded(app);
                });
                return;
            }
            let cache = CatalogCache::default_dir().map(CatalogCache::new);
            let cached = cache.as_ref().and_then(CatalogCache::load);
            let has_cached = cached.is_some();
            let etag = cached.as_ref().and_then(|(e, _)| e.clone());
            if let Some((_, cat)) = cached {
                handle.update(move |app, _| {
                    let p = write(app);
                    apply_disk_payload(p, disk);
                    apply_catalog_to_state(p, cat);
                    on_disk_loaded(app);
                });
            } else {
                handle.update(move |app, _| {
                    apply_disk_payload(write(app), disk);
                    on_disk_loaded(app);
                });
            }

            let client = Client::new(API_BASE);
            match client.perf_catalog(etag.as_deref()) {
                Ok(Some((new_tag, bytes))) => {
                    let parsed = if let Some(ref c) = cache {
                        c.store(&new_tag, &bytes).map_err(|e| e.to_string())
                    } else {
                        Catalog::parse(&bytes).map_err(|e| e.to_string())
                    };
                    net_handle.update(move |app, _| {
                        let p = write(app);
                        match parsed {
                            Ok(cat) => apply_catalog_to_state(p, cat),
                            Err(err) if !has_cached => {
                                p.catalog_phase = super::CatalogPhase::Error(err);
                            }
                            Err(_) => {
                                if p.catalog_phase.is_loading() {
                                    p.catalog_phase = super::CatalogPhase::Unloaded;
                                }
                            }
                        }
                    });
                }
                Ok(None) => {
                    net_handle.update(move |app, _| {
                        let p = write(app);
                        if !has_cached {
                            p.catalog_phase = super::CatalogPhase::Error(
                                i18n::performance_catalog_not_cached().to_owned(),
                            );
                        } else if p.catalog_phase.is_loading() {
                            p.catalog_phase = super::CatalogPhase::Unloaded;
                        }
                    });
                }
                Err(err) => {
                    let msg = err.to_string();
                    net_handle.update(move |app, _| {
                        let p = write(app);
                        if !has_cached {
                            p.catalog_phase = super::CatalogPhase::Error(msg);
                        } else if p.catalog_phase.is_loading() {
                            p.catalog_phase = super::CatalogPhase::Unloaded;
                        }
                    });
                }
            }
        },
        |_| {},
    );
}

fn apply_disk_payload(p: &mut super::PerfState, payload: DiskScan) {
    p.installed_packs = payload.addons.installed;
    p.builder_hpbars = payload.addons.hp_builder;
    p.builder_hpbars_restore_id = payload.addons.hp_restore_id;
    p.builder_hitsound = payload.addons.hitsound_on;
    p.builder_hitsound_restore_id = payload.addons.hitsound_restore_id;
    p.complock_disk = if payload.complock_disk {
        super::ComplockDiskState::Active {
            outdated: payload.complock_gameinfo_outdated,
        }
    } else {
        super::ComplockDiskState::Inactive
    };
    p.has_gameinfo_backup = payload.has_backup;
    p.set_current_entries(payload.current);
}

fn apply_catalog_to_state(p: &mut super::PerfState, cat: Catalog) {
    p.set_catalog(Some(cat));
    if p.selected_convar.is_none()
        && let Some(first) = p.catalog_phase.catalog().and_then(|c| c.convars().first())
    {
        let name = first.name.clone();
        p.select_convar(name);
    }
}

#[derive(Clone)]
pub(crate) struct PackInstallRequest {
    pub(crate) mod_id: String,
    pub(crate) title: String,
    pub(crate) pak: Pak,
    pub(crate) auto_stage_fov: String,
    pub(crate) option_convars: Vec<ConfigEntry>,
    pub(crate) is_update: bool,
}

#[derive(Clone)]
pub(crate) struct OptionToggleRequest {
    pub(crate) opt_id: String,
    pub(crate) title: String,
    pub(crate) target_enable: bool,
    pub(crate) toggle_mod: bool,
    pub(crate) gameinfo_entries: Vec<ConfigEntry>,
}

type StagedPackParts = (Vec<PathBuf>, Vec<(usize, shiv_core::complock::Part)>);

fn allowed_origins_for(url: &str) -> Option<Vec<String>> {
    let origin = shiv_api::origin_of(url)?;
    if origin == "https://github.com" {
        return Some(
            shiv_api::ASSET_ORIGINS
                .iter()
                .map(|o| (*o).to_owned())
                .collect(),
        );
    }
    Some(vec![origin])
}

/// Worker body: downloads one CompLock `.z` piece with mirror-to-GitHub-Release fallback.
#[allow(
    clippy::too_many_arguments,
    reason = "worker piece downloader carries mirror context, progress bounds, cancel flag, and hooks"
)]
fn download_piece_with_fallback_blocking<S: 'static>(
    client: &Client,
    raw_url: &str,
    release_tag: Option<&str>,
    piece_file: &Path,
    base_done: u64,
    total_csize: u64,
    mod_id: &str,
    transfer_key: &str,
    title: &str,
    cancel: &Arc<AtomicBool>,
    handle: &AppHandle<S>,
    hooks: Hooks<S>,
) -> Result<(), String> {
    let write = hooks.write;
    let write_act = hooks.write_activity;
    let primary_url = part_url_for_tag(raw_url, release_tag)
        .ok_or_else(|| i18n::performance_invalid_piece_url(raw_url))?;
    let mut candidates = vec![primary_url];
    if let Some(latest_url) = part_url(raw_url)
        && !candidates.contains(&latest_url)
    {
        candidates.push(latest_url);
    }
    let mut last_err = String::new();
    for candidate_url in &candidates {
        let h = handle.clone();
        let mid = mod_id.to_owned();
        let tkey = transfer_key.to_owned();
        let ttl = title.to_owned();
        let mut last_pct: Option<u8> = None;
        let mut last_emit: Option<Instant> = None;
        let allowed = allowed_origins_for(candidate_url);
        match client.fetch_cancellable(
            candidate_url,
            piece_file,
            cancel,
            move |done, _| {
                let sum = base_done.saturating_add(done);
                #[allow(
                    clippy::cast_possible_truncation,
                    clippy::cast_precision_loss,
                    clippy::cast_sign_loss,
                    reason = "download progress percentage rounded and clamped to 0.0..=100.0"
                )]
                let pct = if total_csize > 0 {
                    ((sum as f64 / total_csize as f64) * 100.0)
                        .round()
                        .clamp(0.0, 100.0) as u8
                } else {
                    0
                };
                let finished = total_csize > 0 && sum >= total_csize;
                if last_pct == Some(pct)
                    && !finished
                    && last_emit.is_some_and(|t| t.elapsed() < Duration::from_millis(100))
                {
                    return;
                }
                last_pct = Some(pct);
                last_emit = Some(Instant::now());
                let m2 = mid.clone();
                let tk2 = tkey.clone();
                let tt2 = ttl.clone();
                h.update(move |app, _| {
                    if let Some(tr) = write(app).pack_transfers.get_mut(&m2) {
                        tr.pct = tr.pct.max(pct);
                        tr.label = i18n::performance_downloading_pct(&tt2, tr.pct);
                    }
                    write_act(app).update_progress(
                        &tk2,
                        sum,
                        (total_csize > 0).then_some(total_csize),
                    );
                });
            },
            allowed.as_deref(),
        ) {
            Ok(()) => return Ok(()),
            Err(e) => {
                let _ = fs::remove_file(piece_file);
                last_err = e.to_string();
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
            }
        }
    }
    Err(last_err)
}

/// Worker body: downloads and unpacks CompLock pack parts into `staging_dir`.
#[allow(
    clippy::too_many_arguments,
    reason = "worker pack unpacker carries request, paths, progress bounds, cancel flag, and hooks"
)]
fn download_pack_parts_blocking<S: 'static>(
    req: &PackInstallRequest,
    release_tag: Option<&str>,
    mod_id: &str,
    transfer_key: &str,
    total_csize: u64,
    addons_dir: &std::path::Path,
    staging_dir: &std::path::Path,
    cancel: &Arc<AtomicBool>,
    handle: &AppHandle<S>,
    hooks: Hooks<S>,
) -> Result<StagedPackParts, String> {
    let client = Client::new(API_BASE);
    let mut final_paths = Vec::with_capacity(req.pak.parts.len());
    let mut reused_records = Vec::new();
    let mut base_done: u64 = 0;

    for (part_idx, part) in req.pak.parts.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err("Cancelled".to_owned());
        }
        if let Ok(Some(_)) = locate_reusable(addons_dir, part) {
            reused_records.push((part_idx, part.clone()));
            final_paths.push(staging_dir.join(&part.name));
            base_done = base_done.saturating_add(part.csize);
            continue;
        }
        let staged_vpk = staging_dir.join(&part.name);
        let mut piece_paths = Vec::with_capacity(part.urls.len());
        for (u_idx, raw_url) in part.urls.iter().enumerate() {
            let piece_file = staging_dir.join(format!("{part_idx}_{u_idx}.z"));
            download_piece_with_fallback_blocking(
                &client,
                raw_url,
                release_tag,
                &piece_file,
                base_done,
                total_csize,
                mod_id,
                transfer_key,
                &req.title,
                cancel,
                handle,
                hooks,
            )?;
            base_done = base_done.saturating_add(fs::metadata(&piece_file).map_or(0, |m| m.len()));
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
    Ok((final_paths, reused_records))
}

/// Worker body: downloads and installs a CompLock pack under the install guard.
#[allow(
    clippy::too_many_arguments,
    reason = "worker pack installer carries request, pack snapshot, slot reservation, cancel flag, and hooks"
)]
fn download_and_install_pack_blocking<S: 'static>(
    req: &PackInstallRequest,
    pack_snapshot: &Arc<PackLoad>,
    mod_id: &str,
    transfer_key: &str,
    total_csize: u64,
    reserved_last: u32,
    cancel: &Arc<AtomicBool>,
    handle: &AppHandle<S>,
    hooks: Hooks<S>,
) -> Result<Vec<PathBuf>, String> {
    let write_act = hooks.write_activity;
    let write_conf = hooks.write_conflict;
    let paths = locate_game().map_err(|e| e.to_string())?;
    if game::running_at(&paths.root) {
        return Err(i18n::performance_err_close_game_packs().to_owned());
    }
    let tempdir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let pak_rev = revision(&req.pak);
    let release_tag = pack_snapshot
        .enhanced_hud()
        .filter(|e| e.contains_revision(&pak_rev))
        .and_then(|e| e.release_tag.as_deref())
        .or_else(|| pack_snapshot.release_tag());
    let (final_paths, reused_records) = download_pack_parts_blocking(
        req,
        release_tag,
        mod_id,
        transfer_key,
        total_csize,
        &paths.addons,
        tempdir.path(),
        cancel,
        handle,
        hooks,
    )?;

    let guard = InstallGuard::acquire(&paths.addons).map_err(|e| e.to_string())?;
    for (idx, part) in &reused_records {
        if let Ok(Some(claimed)) = claim_reusable(&paths.addons, part, guard.permit()) {
            let _ = fs::remove_file(&final_paths[*idx]);
            if let Err(err) = fs::rename(&claimed.path, &final_paths[*idx]) {
                let _ = fs::copy(&claimed.path, &final_paths[*idx]);
                let _ = err;
            }
        }
    }

    let h_inst = handle.clone();
    let t_inst = transfer_key.to_owned();
    h_inst.update(move |app, _| {
        write_act(app).mark_installing(&t_inst);
    });

    let cl = crate::installed::complock_meta::resolve(
        mod_id,
        &req.title,
        Some(&req.title),
        None,
        Some(pack_snapshot.game()),
        None,
        pack_snapshot,
        120,
    );
    let meta = ModMeta {
        mod_id: mod_id.to_owned(),
        name: cl.name,
        version: Some(revision(&req.pak)),
        version_label: Some(pack_snapshot.game().to_owned()),
        thumbnail_url: cl.thumb_url,
        nsfw: false,
        hero: None,
        category: cl.category,
    };

    let placed = match install_files_in_slots(
        &final_paths,
        meta.clone(),
        &paths,
        || game::running_at(&paths.root),
        reserved_last,
        None,
        guard.permit(),
    ) {
        Ok(p) => p,
        Err(InstallError::NeedsChoice(occupants)) => {
            let choice: SlotChoice =
                crate::conflict::ask_slots_blocking(handle, write_conf, &occupants)
                    .ok_or_else(|| "Cancelled".to_owned())?;
            install_files_in_slots(
                &final_paths,
                meta,
                &paths,
                || game::running_at(&paths.root),
                reserved_last,
                Some(choice),
                guard.permit(),
            )
            .map_err(|e| e.to_string())?
        }
        Err(err) => return Err(err.to_string()),
    };
    let _ = (adopt_reused, placed);
    if !req.option_convars.is_empty() && !shiv_core::vanilla::is_active(&paths) {
        let _ = perf::apply(&paths, &req.option_convars);
        let _ = shiv_core::profiles::save_active_gameinfo(&paths, None);
    }
    Ok(final_paths)
}

fn apply_pack_install_result<S: 'static>(
    app: &mut S,
    req_done: &PackInstallRequest,
    pack_done: &PackLoad,
    res: Result<Result<Vec<PathBuf>, String>, String>,
    hooks: Hooks<S>,
) {
    let write = hooks.write;
    let write_act = hooks.write_activity;
    let on_changed = hooks.on_installed_changed;
    let set_option_enabled = hooks.set_option_enabled;
    let complock_profile_inputs = hooks.complock_profile_inputs;
    write(app).pack_transfers.remove(&req_done.mod_id);
    match res {
        Ok(Ok(_)) => {
            if let Some(opt_id) = req_done.mod_id.strip_prefix(complock::MOD_PREFIX)
                && opt_id != complock::HUD_ID
            {
                set_option_enabled(app, opt_id, true);
            }
            let (hud_choice, enabled_opts, option_choices) = complock_profile_inputs(app);
            let p = write(app);
            let rev = revision(&req_done.pak);
            p.installed_packs.insert(
                req_done.mod_id.clone(),
                InstalledPackInfo {
                    version: Some(rev),
                    enabled: true,
                },
            );
            if p.pending.is_empty()
                && (!p.complock_disk.is_active() || p.complock_disk.is_outdated())
            {
                p.stage_complock_profile(
                    pack_done,
                    hud_choice,
                    &req_done.auto_stage_fov,
                    &enabled_opts,
                    &option_choices,
                );
                if !p.pending.is_empty() {
                    p.switch_notice = Some(i18n::performance_staged_to_match_pack().to_owned());
                }
            }
            write_act(app).finish_transfer_ok(
                &req_done.mod_id,
                if req_done.is_update {
                    shiv_core::activity::ActivityKind::Updated
                } else {
                    shiv_core::activity::ActivityKind::Installed
                },
                i18n::performance_installed_slot(&req_done.title),
                None,
                Some(pack_done.game().to_owned()),
                Some(req_done.mod_id.clone()),
                None,
            );
            write(app).pack_banner = Some((
                Tone::Ok,
                i18n::performance_installed_cleanly(&req_done.title),
            ));
            on_changed(app);
            refresh_disk_state(app, false, hooks);
        }
        Ok(Err(err)) | Err(err) => {
            let cancelled = err == "Cancelled";
            write_act(app).finish_transfer_failed(&req_done.mod_id, cancelled, err.clone());
            if !cancelled {
                write(app).pack_banner = Some((Tone::Danger, err));
            }
        }
    }
}

pub(crate) fn install_pack<S: 'static>(
    s: &mut S,
    req: PackInstallRequest,
    pack_snapshot: Arc<PackLoad>,
    hooks: Hooks<S>,
) {
    let Some(handle) = (hooks.handle_of)(s) else {
        return;
    };
    let cancel = Arc::new(AtomicBool::new(false));
    let mod_id = req.mod_id.clone();
    let transfer_key = mod_id.clone();
    let write = hooks.write;
    let write_act = hooks.write_activity;
    let total_csize: u64 = req.pak.parts.iter().map(|p| p.csize).sum();
    let reserved_last = pack_snapshot.last_slot();
    let ui_handle = handle.clone();
    let req_work = req.clone();
    let req_done = req;
    let pack_work = Arc::clone(&pack_snapshot);
    let pack_done = pack_snapshot;

    write(s).pack_transfers.insert(
        mod_id.clone(),
        PackTransfer {
            label: i18n::performance_downloading_ellipsis(&req_work.title),
            pct: 0,
            cancel: Arc::clone(&cancel),
        },
    );
    write_act(s).start_transfer(
        transfer_key.clone(),
        req_work.title.clone(),
        i18n::performance_complock_pack_label(),
        Some("CompLock".to_owned()),
        RetryTarget::CompLock,
    );

    spawn_worker(
        "shiv-rune-complock-install",
        move || {
            download_and_install_pack_blocking(
                &req_work,
                &pack_work,
                &mod_id,
                &transfer_key,
                total_csize,
                reserved_last,
                &cancel,
                &handle,
                hooks,
            )
        },
        move |res| {
            ui_handle.update(move |app, _| {
                apply_pack_install_result(app, &req_done, &pack_done, res, hooks);
            });
        },
    );
}

/// Worker body: returns true when `m` backs CompLock option `opt_id`.
fn mod_matches_complock_option(
    m: &sidecar::InstalledMod,
    opt_id: &str,
    all_paks: &[(String, &Pak)],
) -> bool {
    let target_mod_id = format!("{}{opt_id}", complock::MOD_PREFIX);
    if m.sidecar
        .as_ref()
        .is_some_and(|sc| sc.mod_id == target_mod_id)
    {
        return true;
    }
    if opt_id == "hpbars"
        && m.vpks.iter().any(|v| {
            matches!(
                complock::detect_builder_pak(&v.file, m.sidecar.as_ref()),
                Some(BuilderPak::HpBars { .. })
            )
        })
    {
        return true;
    }
    if m.sidecar
        .as_ref()
        .is_none_or(|sc| sidecar::is_local(&sc.mod_id))
    {
        for vpk in &m.vpks {
            if find_matching_pak(&vpk.file, all_paks, Some(&target_mod_id)).is_some() {
                return true;
            }
            if let Some(ident) = complock::inspect_vpk(&vpk.file, m.sidecar.as_ref()).identity
                && all_paks.iter().any(|(id, pak)| {
                    id == &target_mod_id && pak.title.eq_ignore_ascii_case(&ident.title)
                })
            {
                return true;
            }
        }
    }
    false
}

fn gameinfo_entries_differ(current: &[ConfigEntry], planned: &[ConfigEntry]) -> bool {
    planned.iter().any(|want| {
        let cur_val = current
            .iter()
            .find(|c| {
                c.path.len() == want.path.len()
                    && c.path
                        .iter()
                        .zip(&want.path)
                        .all(|(a, b)| a.eq_ignore_ascii_case(b))
            })
            .and_then(|c| c.value.as_deref());
        match (cur_val, want.value.as_deref()) {
            (Some(a), Some(b)) => !perf::values_equal(a, b),
            (None, None) => false,
            _ => true,
        }
    })
}

/// Worker body: enables/disables installed VPKs and applies/removes `gameinfo.gi` ConVars for a CompLock option.
fn toggle_option_blocking(
    req: &OptionToggleRequest,
    pack: &PackLoad,
) -> Result<(bool, bool), String> {
    let paths = locate_game().map_err(|e| e.to_string())?;
    if game::running_at(&paths.root) {
        return Err(i18n::installed_err_close_game_toggle().to_owned());
    }
    let mut mods_changed = false;
    if req.toggle_mod {
        let all_paks = pack.all_mod_paks();
        for m in sidecar::group_all_shards(&paths.addons) {
            if !mod_matches_complock_option(&m, &req.opt_id, &all_paks) {
                continue;
            }
            for vpk in &m.vpks {
                if vpk.enabled != req.target_enable {
                    shiv_core::addons::set_enabled(vpk, req.target_enable)
                        .map_err(|e| e.to_string())?;
                    mods_changed = true;
                }
            }
        }
    }
    let mut gameinfo_changed = false;
    if !req.gameinfo_entries.is_empty() {
        let should_apply = match perf::read_current(&paths) {
            Ok(before) => gameinfo_entries_differ(&before, &req.gameinfo_entries),
            Err(_) => true,
        };
        if should_apply {
            perf::apply(&paths, &req.gameinfo_entries).map_err(|e| e.to_string())?;
            let _ = shiv_core::profiles::save_active_gameinfo(&paths, None);
            gameinfo_changed = true;
        }
    }
    Ok((mods_changed, gameinfo_changed))
}

fn option_toggle_toast(
    req: &OptionToggleRequest,
    mods_changed: bool,
    gameinfo_changed: bool,
) -> String {
    let title = req.title.as_str();
    match (mods_changed, gameinfo_changed, req.target_enable) {
        (true, true, true) => i18n::complock_toast_mod_and_gameinfo_enabled(title),
        (true, true, false) => i18n::complock_toast_mod_and_gameinfo_disabled(title),
        (true, false, true) => i18n::complock_toast_mod_enabled(title),
        (true, false, false) => i18n::complock_toast_mod_disabled(title),
        (false, false, true) if req.toggle_mod => i18n::complock_toast_mod_enabled(title),
        (false, false, false) if req.toggle_mod => i18n::complock_toast_mod_disabled(title),
        (false, _, true) => i18n::complock_toast_gameinfo_applied(title),
        (false, _, false) => i18n::complock_toast_gameinfo_removed(title),
    }
}

pub(crate) fn toggle_option<S: 'static>(
    s: &mut S,
    req: OptionToggleRequest,
    pack_snapshot: Arc<PackLoad>,
    hooks: Hooks<S>,
) {
    let write = hooks.write;
    let Some(handle) = (hooks.handle_of)(s) else {
        return;
    };
    if !write(s).toggling_options.insert(req.opt_id.clone()) {
        return;
    }
    let notify = hooks.notify;
    let set_option_enabled = hooks.set_option_enabled;
    let on_changed = hooks.on_installed_changed;
    let req_work = req.clone();
    spawn_worker(
        "shiv-rune-complock-toggle",
        move || toggle_option_blocking(&req_work, &pack_snapshot),
        move |res| {
            handle.update(move |app, _| {
                write(app).toggling_options.remove(&req.opt_id);
                match res {
                    Ok(Ok((mods_changed, gameinfo_changed))) => {
                        set_option_enabled(app, &req.opt_id, req.target_enable);
                        let p = write(app);
                        if req.toggle_mod {
                            if let Some(info) = p.installed_packs.get_mut(&format!(
                                "{}{}",
                                complock::MOD_PREFIX,
                                req.opt_id
                            )) {
                                info.enabled = req.target_enable;
                            }
                            if req.opt_id == "hpbars"
                                && let Some(hp) = p.builder_hpbars.as_mut()
                            {
                                hp.enabled = req.target_enable;
                            }
                        }
                        for entry in &req.gameinfo_entries {
                            p.revert_path(&entry.path);
                        }
                        let msg = option_toggle_toast(&req, mods_changed, gameinfo_changed);
                        notify(app, Tone::Ok, msg);
                        on_changed(app);
                        refresh_disk_state(app, false, hooks);
                    }
                    Ok(Err(err)) | Err(err) => {
                        notify(app, Tone::Danger, err);
                        refresh_disk_state(app, false, hooks);
                    }
                }
            });
        },
    );
}

pub(crate) fn apply_pending<S: 'static>(s: &mut S, hooks: Hooks<S>) {
    let write = hooks.write;
    let write_act = hooks.write_activity;
    if write(s).apply_phase.is_applying() || write(s).pending.is_empty() {
        return;
    }
    let Some(handle) = (hooks.handle_of)(s) else {
        return;
    };
    let st = write(s);
    st.apply_phase = super::ApplyPhase::Applying;
    let entries = st.pending.clone();
    let preset_hint = st.staged_preset;
    let count = entries.len();
    let on_changed = hooks.on_installed_changed;

    spawn_worker(
        "shiv-rune-perf-apply",
        move || -> Result<(), String> {
            let paths = locate_game().map_err(|e| e.to_string())?;
            if game::running_at(&paths.root) {
                return Err(i18n::performance_err_close_game_write().to_owned());
            }
            perf::apply(&paths, &entries).map_err(|e| e.to_string())?;
            let _ = shiv_core::profiles::save_active_gameinfo(&paths, preset_hint);
            Ok(())
        },
        move |res| {
            handle.update(move |app, _| {
                let p = write(app);
                match res {
                    Ok(Ok(())) => {
                        p.clear_pending();
                        p.review_open = false;
                        p.switch_notice = None;
                        p.apply_phase = super::ApplyPhase::Banner {
                            tone: Tone::Ok,
                            title: i18n::performance_applied_gameinfo(count),
                            sub: Some(i18n::performance_backup_saved().into()),
                        };
                        write_act(app).record_entry(
                            shiv_core::activity::ActivityKind::SettingsApplied,
                            "gameinfo.gi",
                            i18n::performance_applied_convars(count),
                            None,
                            None,
                            Some(i18n::nav_performance().into()),
                            Some("gameinfo.gi".into()),
                            None,
                        );
                        on_changed(app);
                        refresh_disk_state(app, false, hooks);
                    }
                    Ok(Err(err)) | Err(err) => {
                        p.apply_phase = super::ApplyPhase::Banner {
                            tone: Tone::Danger,
                            title: i18n::performance_err_apply_gameinfo().into(),
                            sub: Some(err),
                        };
                    }
                }
            });
        },
    );
}

/// Restores `gameinfo.gi` from `.shiv-orig` (or `.bak`) while keeping the addons mount.
pub(crate) fn restore_gameinfo<S: 'static>(s: &mut S, hooks: Hooks<S>) {
    let write = hooks.write;
    let write_act = hooks.write_activity;
    if write(s).apply_phase.is_applying() {
        return;
    }
    let Some(handle) = (hooks.handle_of)(s) else {
        return;
    };
    let st = write(s);
    st.apply_phase = super::ApplyPhase::Applying;
    let on_changed = hooks.on_installed_changed;

    spawn_worker(
        "shiv-rune-perf-restore",
        move || -> Result<bool, String> {
            let paths = locate_game().map_err(|e| e.to_string())?;
            if game::running_at(&paths.root) {
                return Err(i18n::performance_err_close_game_restore().to_owned());
            }
            let restored = perf::restore_original(&paths).map_err(|e| e.to_string())?;
            if restored {
                let _ = shiv_core::profiles::save_active_gameinfo(
                    &paths,
                    Some(shiv_core::profiles::GameinfoPresetKind::Stock),
                );
            }
            Ok(restored)
        },
        move |res| {
            handle.update(move |app, _| {
                let p = write(app);
                match res {
                    Ok(Ok(true)) => {
                        p.clear_pending();
                        p.review_open = false;
                        p.switch_notice = None;
                        p.apply_phase = super::ApplyPhase::Banner {
                            tone: Tone::Ok,
                            title: i18n::performance_restored_gameinfo().into(),
                            sub: Some(i18n::performance_restored_gameinfo_body().into()),
                        };
                        write_act(app).record_entry(
                            shiv_core::activity::ActivityKind::Restored,
                            "gameinfo.gi",
                            i18n::performance_restored_gameinfo(),
                            None,
                            None,
                            Some(i18n::nav_performance().into()),
                            Some("gameinfo.gi".into()),
                            None,
                        );
                        on_changed(app);
                        refresh_disk_state(app, false, hooks);
                    }
                    Ok(Ok(false)) => {
                        p.apply_phase = super::ApplyPhase::Banner {
                            tone: Tone::Warn,
                            title: i18n::performance_err_no_gameinfo_backup().into(),
                            sub: Some(i18n::performance_err_no_gameinfo_backup_hint().into()),
                        };
                    }
                    Ok(Err(err)) | Err(err) => {
                        p.apply_phase = super::ApplyPhase::Banner {
                            tone: Tone::Danger,
                            title: i18n::performance_err_restore_gameinfo().into(),
                            sub: Some(err),
                        };
                    }
                }
            });
        },
    );
}

/// Removes all installed CompLock & web-builder packs and restores `gameinfo.gi` if backed up.
pub(crate) fn remove_all_complock<S: 'static>(s: &mut S, hooks: Hooks<S>) {
    let write = hooks.write;
    let write_act = hooks.write_activity;
    if write(s).apply_phase.is_applying() {
        return;
    }
    let Some(handle) = (hooks.handle_of)(s) else {
        return;
    };
    let st = write(s);
    st.apply_phase = super::ApplyPhase::Applying;
    st.remove_complock_confirm = false;
    let on_changed = hooks.on_installed_changed;

    spawn_worker(
        "shiv-rune-complock-remove",
        move || -> Result<(usize, bool), String> {
            let paths = locate_game().map_err(|e| e.to_string())?;
            if game::running_at(&paths.root) {
                return Err(i18n::performance_err_close_game_remove().to_owned());
            }
            let guard = InstallGuard::acquire(&paths.addons).map_err(|e| e.to_string())?;
            let mut removed = 0_usize;
            for m in sidecar::group(&paths.addons) {
                if is_complock_or_builder_mod(&m) {
                    uninstall_with(&m, || game::running_at(&paths.root), guard.permit())
                        .map_err(|e| e.to_string())?;
                    removed += 1;
                }
            }
            drop(guard);
            let restored = perf::restore_original(&paths).map_err(|e| e.to_string())?;
            if restored {
                let _ = shiv_core::profiles::save_active_gameinfo(
                    &paths,
                    Some(shiv_core::profiles::GameinfoPresetKind::Stock),
                );
            }
            Ok((removed, restored))
        },
        move |res| {
            handle.update(move |app, _| {
                let p = write(app);
                match res {
                    Ok(Ok((removed, restored))) => {
                        p.clear_pending();
                        p.review_open = false;
                        p.switch_notice = None;
                        let detail = match (removed, restored) {
                            (0, true) => i18n::performance_restored_mods_mount_kept().into(),
                            (n, true) => i18n::performance_removed_packs_and_gameinfo(n),
                            (n, false) => i18n::performance_removed_packs(n),
                        };
                        p.apply_phase = super::ApplyPhase::Banner {
                            tone: Tone::Ok,
                            title: i18n::performance_complock_removed().into(),
                            sub: Some(detail.clone()),
                        };
                        write_act(app).record_entry(
                            shiv_core::activity::ActivityKind::Removed,
                            "CompLock",
                            detail,
                            None,
                            None,
                            Some("CompLock".into()),
                            Some(i18n::performance_addons_and_gameinfo().into()),
                            None,
                        );
                        on_changed(app);
                        refresh_disk_state(app, false, hooks);
                    }
                    Ok(Err(err)) | Err(err) => {
                        p.apply_phase = super::ApplyPhase::Banner {
                            tone: Tone::Danger,
                            title: i18n::performance_err_remove_complock().into(),
                            sub: Some(err),
                        };
                    }
                }
            });
        },
    );
}
