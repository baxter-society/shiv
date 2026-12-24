//! Local and remote mod installation CLI subcommand (`shiv install`).

use std::fmt::Write as _;
use std::path::Path;

use shiv_api::{
    Client, DeadlockerClient, DownloadFile, GameBananaClient, SubmissionKind, WIP_ID_PREFIX,
};
use shiv_app::link_target::{LinkTarget, classify};
use shiv_core::game::{self, GamePaths};
use shiv_core::install::{InstallGuard, ModMeta, install_local_with, install_with};
use shiv_core::mount::sync_shard_mounts;
use shiv_core::registry;

use super::{resolve_paths, safe_archive_name};

fn select_remote_file<'a>(
    files: &'a [DownloadFile],
    selector: Option<&str>,
    label: &str,
) -> Result<&'a DownloadFile, String> {
    if files.is_empty() {
        return Err(format!("no downloadable files found for {label}"));
    }
    if files.len() == 1 && selector.is_none() {
        return Ok(&files[0]);
    }
    if let Some(raw) = selector {
        let trimmed = raw.trim();
        if let Ok(idx) = trimmed.parse::<usize>()
            && idx >= 1
            && idx <= files.len()
        {
            return Ok(&files[idx - 1]);
        }
        if let Some(found) = files
            .iter()
            .find(|f| f.name.trim().eq_ignore_ascii_case(trimmed))
        {
            return Ok(found);
        }
        return Err(format!(
            "file `{trimmed}` not found for {label}.\n{}",
            format_file_list(files)
        ));
    }
    Err(format!(
        "{label} has multiple download files; re-run with `--file <index|name>`:\n{}",
        format_file_list(files)
    ))
}

fn format_file_list(files: &[DownloadFile]) -> String {
    let mut out = String::new();
    for (idx, f) in files.iter().enumerate() {
        let _ = writeln!(out, "  {}. {}", idx + 1, f.name.trim());
    }
    out.trim_end().to_owned()
}

fn install_gamebanana_submission(
    paths: &GamePaths,
    api_url: &str,
    remote_id: &str,
    kind: SubmissionKind,
    file_selector: Option<&str>,
) -> Result<(), String> {
    let client = Client::new(api_url);
    let gb = GameBananaClient::default();
    let files = if kind == SubmissionKind::Wip {
        gb.download_files_for(remote_id, SubmissionKind::Wip)
            .map_err(|e| e.to_string())?
    } else {
        match client.downloads(remote_id) {
            Ok(list) if !list.is_empty() => list,
            _ => gb
                .download_files_for(remote_id, kind)
                .map_err(|e| e.to_string())?,
        }
    };
    let label = format!("GameBanana submission {remote_id}");
    let chosen = select_remote_file(&files, file_selector, &label)?;
    if !chosen.url.starts_with("https://") || chosen.url.chars().any(char::is_control) {
        return Err(format!("refused unsafe download URL for {}", chosen.name));
    }

    let summary = gb.mod_summary_for(remote_id, kind).ok();
    let name = summary
        .as_ref()
        .map(|p| p.name.clone())
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| format!("GameBanana #{remote_id}"));

    let tempdir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let dest = tempdir.path().join(safe_archive_name(&chosen.name));
    println!("Downloading {}...", chosen.name.trim());
    client
        .fetch(&chosen.url, &dest, |_, _| {})
        .map_err(|e| e.to_string())?;
    registry::check_download(&dest, None, chosen.md5_checksum.as_deref())
        .map_err(|e| e.to_string())?;

    let meta = ModMeta {
        mod_id: summary.as_ref().map_or_else(
            || {
                if kind.is_wip() {
                    format!("{WIP_ID_PREFIX}{remote_id}")
                } else {
                    format!("gb-{remote_id}")
                }
            },
            |p| p.id.clone(),
        ),
        name: name.clone(),
        version: summary
            .as_ref()
            .and_then(|p| p.version().map(ToOwned::to_owned)),
        version_label: summary
            .as_ref()
            .and_then(|p| p.version().map(ToOwned::to_owned)),
        thumbnail_url: summary
            .as_ref()
            .and_then(|p| p.effective_thumbnail_url().map(ToOwned::to_owned)),
        nsfw: summary.as_ref().is_some_and(|p| p.is_nsfw),
        hero: summary.as_ref().and_then(|p| p.hero.clone()),
        category: summary.as_ref().and_then(|p| p.category.clone()),
    };
    let guard = InstallGuard::acquire(&paths.addons).map_err(|e| e.to_string())?;
    install_with(
        &dest,
        meta,
        paths,
        || game::running_at(&paths.root),
        guard.permit(),
    )
    .map_err(|e| e.to_string())?;
    sync_shard_mounts(paths).map_err(|e| e.to_string())?;
    println!("Installed {name} ({}).", chosen.name.trim());
    Ok(())
}

fn install_direct_download(
    paths: &GamePaths,
    api_url: &str,
    url: &str,
    display_hint: Option<&str>,
) -> Result<(), String> {
    if !url.starts_with("https://") || url.chars().any(char::is_control) {
        return Err("only https:// download URLs are supported".to_owned());
    }
    let client = Client::new(api_url);
    let url_leaf = url
        .split(['?', '#'])
        .next()
        .and_then(|clean| clean.rsplit('/').next())
        .unwrap_or("mod.zip");
    let filename = safe_archive_name(url_leaf);
    let tempdir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let dest = tempdir.path().join(filename);
    println!("Downloading {url}...");
    client
        .fetch(url, &dest, |_, _| {})
        .map_err(|e| e.to_string())?;
    let name = display_hint
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map_or_else(
            || {
                Path::new(filename)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Local Mod")
                    .to_owned()
            },
            ToOwned::to_owned,
        );
    let guard = InstallGuard::acquire(&paths.addons).map_err(|e| e.to_string())?;
    install_local_with(
        &dest,
        &name,
        paths,
        || game::running_at(&paths.root),
        guard.permit(),
    )
    .map_err(|e| e.to_string())?;
    sync_shard_mounts(paths).map_err(|e| e.to_string())?;
    println!("Installed {name}.");
    Ok(())
}

pub(crate) fn run_install(
    source: &str,
    file_selector: Option<&str>,
    api_url: &str,
) -> Result<(), String> {
    let (_, paths) = resolve_paths()?;
    if game::running_at(&paths.root) {
        return Err("cannot install mods while Deadlock is running".to_owned());
    }

    let local_path = Path::new(source);
    if local_path.is_file() {
        if file_selector.is_some() {
            return Err("`--file` is only valid for remote mod pages".to_owned());
        }
        let name = local_path
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Local Mod");
        let guard = InstallGuard::acquire(&paths.addons).map_err(|e| e.to_string())?;
        install_local_with(
            local_path,
            name,
            &paths,
            || game::running_at(&paths.root),
            guard.permit(),
        )
        .map_err(|e| e.to_string())?;
        sync_shard_mounts(&paths).map_err(|e| e.to_string())?;
        println!("Installed {name} from {}.", local_path.display());
        return Ok(());
    }

    let target = classify(source)?
        .ok_or_else(|| format!("not a local file or supported install URL: {source}"))?;
    match target {
        LinkTarget::Download { url } => install_direct_download(&paths, api_url, &url, None),
        LinkTarget::ManagerInstall {
            archive_url,
            kind,
            mod_id,
        } => {
            if let Some(rid) = mod_id.as_deref() {
                let name = GameBananaClient::default()
                    .mod_summary_for(rid, kind)
                    .ok()
                    .map(|p| p.name);
                install_direct_download(&paths, api_url, &archive_url, name.as_deref())
            } else {
                install_direct_download(&paths, api_url, &archive_url, None)
            }
        }
        LinkTarget::GameBananaPage { kind, remote_id } => {
            install_gamebanana_submission(&paths, api_url, &remote_id, kind, file_selector)
        }
        LinkTarget::DeadlockerPage { slug } => {
            let resolved_url = DeadlockerClient::default()
                .mod_link(&slug)
                .map_err(|e| e.to_string())?;
            match classify(&resolved_url)? {
                Some(LinkTarget::GameBananaPage { kind, remote_id }) => {
                    install_gamebanana_submission(&paths, api_url, &remote_id, kind, file_selector)
                }
                _ => Err(format!(
                    "deadlocker.net page did not resolve to a GameBanana mod page: {resolved_url}"
                )),
            }
        }
        LinkTarget::GameBananaCollection { .. } => Err(
            "GameBanana collections are imported as profiles — run `shiv profile import <url>` instead."
                .to_owned(),
        ),
        LinkTarget::RegistryDescriptor { .. } | LinkTarget::SourceInstall { .. } => Err(
            "Custom registries are added in the GUI — open Shiv or paste the URL in Browse > Registries."
                .to_owned(),
        ),
    }
}
