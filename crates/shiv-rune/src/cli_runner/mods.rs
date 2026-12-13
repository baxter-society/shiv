//! Installed mod inspection and toggle/uninstall CLI subcommands.

use std::fmt::Write as _;

use shiv_core::addons;
use shiv_core::game;
use shiv_core::install::{InstallGuard, uninstall_with};
use shiv_core::mount::sync_shard_mounts;
use shiv_core::sidecar::{self, InstalledMod};
use shiv_core::vpk_inspect;

use super::resolve_paths;

fn mod_display_name(m: &InstalledMod) -> &str {
    m.sidecar
        .as_ref()
        .map(|s| s.name.as_str())
        .or_else(|| {
            m.vpks
                .first()
                .and_then(|v| v.file.file_name())
                .and_then(|n| n.to_str())
        })
        .unwrap_or("(unnamed)")
}

fn mod_id_str(m: &InstalledMod) -> Option<&str> {
    m.sidecar.as_ref().map(|s| s.mod_id.as_str())
}

fn format_slots(m: &InstalledMod) -> String {
    let mut slots: Vec<String> = m
        .vpks
        .iter()
        .filter_map(|v| v.pak.map(|n| format!("pak{n:02}")))
        .collect();
    slots.sort();
    slots.dedup();
    if slots.is_empty() {
        "-".to_owned()
    } else {
        slots.join(",")
    }
}

fn find_installed_mod<'a>(
    mods: &'a [InstalledMod],
    query: &str,
) -> Result<&'a InstalledMod, String> {
    let needle = query.trim();
    if needle.is_empty() {
        return Err("mod name or id cannot be empty".to_owned());
    }

    // 1. Exact mod_id match
    if let Some(found) = mods.iter().find(|m| mod_id_str(m) == Some(needle)) {
        return Ok(found);
    }

    // 2. Case-insensitive exact display name or VPK filename match
    let exact: Vec<&InstalledMod> = mods
        .iter()
        .filter(|m| {
            mod_display_name(m).eq_ignore_ascii_case(needle)
                || m.vpks.iter().any(|v| {
                    v.file
                        .file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.eq_ignore_ascii_case(needle))
                })
        })
        .collect();
    if exact.len() == 1 {
        return Ok(exact[0]);
    }
    if exact.len() > 1 {
        return Err(format_ambiguous(needle, &exact));
    }

    // 3. Unique case-insensitive substring match on name or mod_id
    let lower = needle.to_ascii_lowercase();
    let partial: Vec<&InstalledMod> = mods
        .iter()
        .filter(|m| {
            mod_display_name(m).to_ascii_lowercase().contains(&lower)
                || mod_id_str(m).is_some_and(|id| id.to_ascii_lowercase().contains(&lower))
        })
        .collect();
    match partial.as_slice() {
        [only] => Ok(only),
        [] => Err(format!("mod not found: {needle}")),
        many => Err(format_ambiguous(needle, many)),
    }
}

fn format_ambiguous(needle: &str, matches: &[&InstalledMod]) -> String {
    let mut out = format!("ambiguous mod `{needle}`; matches:\n");
    for m in matches {
        let name = mod_display_name(m);
        if let Some(id) = mod_id_str(m) {
            let _ = writeln!(out, "  - {name} ({id})");
        } else {
            let _ = writeln!(out, "  - {name}");
        }
    }
    out.push_str("Specify the exact mod id or full name.");
    out
}

pub(crate) fn run_list(conflicts: bool) -> Result<(), String> {
    let (_, paths) = resolve_paths()?;
    let mut mods = sidecar::group_all_shards(&paths.addons);
    mods.sort_by_key(InstalledMod::load_position);

    if mods.is_empty() {
        println!("No mods installed.");
    } else {
        for m in &mods {
            let enabled = m.vpks.iter().any(|v| v.enabled);
            let state = if enabled { "on " } else { "off" };
            let slots = format_slots(m);
            let name = mod_display_name(m);
            let version = m
                .sidecar
                .as_ref()
                .and_then(|s| s.version_label.as_deref().or(s.version.as_deref()))
                .unwrap_or("-");
            let id = mod_id_str(m).unwrap_or("unmanaged");
            println!("[{state}] {slots:<8} {name}  (v:{version}, id:{id})");
        }
        println!("{} mod(s) total.", mods.len());
    }

    if conflicts {
        let report = vpk_inspect::scan_conflicts(&paths.addons);
        if report.pairs.is_empty() {
            println!("No file conflicts detected.");
        } else {
            println!("\nConflicts ({} pair(s)):", report.pairs.len());
            for pair in &report.pairs {
                let win_pak = pair
                    .winner_pak
                    .map_or_else(|| "?".to_owned(), |n| format!("pak{n:02}"));
                let lose_pak = pair
                    .loser_pak
                    .map_or_else(|| "?".to_owned(), |n| format!("pak{n:02}"));
                println!(
                    "  - {} ({win_pak}) overrides {} ({lose_pak}) — {} file(s)",
                    pair.winner_name, pair.loser_name, pair.file_count
                );
                for sample in &pair.sample_paths {
                    println!("      {sample}");
                }
            }
        }
    }

    Ok(())
}

pub(crate) fn run_set_enabled(target: &str, enabled: bool) -> Result<(), String> {
    let (_, paths) = resolve_paths()?;
    if game::running_at(&paths.root) {
        return Err("cannot toggle mods while Deadlock is running".to_owned());
    }
    let mods = sidecar::group_all_shards(&paths.addons);
    let found = find_installed_mod(&mods, target)?;
    let name = mod_display_name(found).to_owned();
    let mut changed = 0usize;
    for vpk in &found.vpks {
        if vpk.enabled != enabled {
            addons::set_enabled(vpk, enabled).map_err(|e| e.to_string())?;
            changed += 1;
        }
    }
    sync_shard_mounts(&paths).map_err(|e| e.to_string())?;
    let verb = if enabled { "Enabled" } else { "Disabled" };
    if changed == 0 {
        let state = if enabled { "enabled" } else { "disabled" };
        println!("{name} is already {state}.");
    } else {
        println!("{verb} {name} ({changed} VPK file(s)).");
    }
    Ok(())
}

pub(crate) fn run_remove(target: &str) -> Result<(), String> {
    let (_, paths) = resolve_paths()?;
    if game::running_at(&paths.root) {
        return Err("cannot remove mods while Deadlock is running".to_owned());
    }
    let mods = sidecar::group_all_shards(&paths.addons);
    let found = find_installed_mod(&mods, target)?;
    let name = mod_display_name(found).to_owned();
    let guard = InstallGuard::acquire(&paths.addons).map_err(|e| e.to_string())?;
    uninstall_with(found, || game::running_at(&paths.root), guard.permit())
        .map_err(|e| e.to_string())?;
    sync_shard_mounts(&paths).map_err(|e| e.to_string())?;
    println!("Removed {name}.");
    Ok(())
}
