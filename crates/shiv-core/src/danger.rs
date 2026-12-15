//! Destructive maintenance actions for Settings Danger Zone:
//! removing every installed mod and resetting managed configs back to stock.
//!
//! `gameinfo.gi` is never deleted (Deadlock cannot launch without it); instead,
//! [`reset_all_configs_with`] restores the pre-edit backup (`.shiv-orig` or
//! `.bak`) while preserving live `SearchPaths`, deletes `autoexec.cfg` if
//! present as a regular file, and clears Steam `LaunchOptions`.

use std::fs;
use std::io;
use std::path::PathBuf;

use crate::game::{self, GamePaths};
use crate::install::{self, InstallError, InstallPermit};
use crate::launch_options::{self, LaunchOptionsError};
use crate::perf::{self, BACKUP_SUFFIX, ORIGINAL_SUFFIX, PerfError};
use crate::{mount, profiles, sidecar, vanilla};

/// Snapshot of on-disk state shown in Danger Zone confirmation dialogs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DangerPreview {
    pub installed_mods: usize,
    pub has_gameinfo_backup: bool,
    pub has_autoexec: bool,
}

/// Outcome of deleting every installed mod across `addons` and overflow shards.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteAllModsReport {
    pub removed: usize,
    pub failures: Vec<String>,
}

/// How `gameinfo.gi` was handled by [`reset_all_configs_with`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameinfoResetOutcome {
    /// Restored `gameinfo.gi` from `.shiv-orig` or `.bak` while keeping addons mounts.
    RestoredFromBackup,
    /// Neither `.shiv-orig` nor `.bak` existed; left `gameinfo.gi` untouched on disk.
    AlreadyStockNoBackup,
}

/// How Steam `LaunchOptions` were handled by [`reset_all_configs_with`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaunchOptionsResetOutcome {
    /// Cleared Deadlock's `LaunchOptions` in `localconfig.vdf`.
    Cleared,
    /// Steam was running, so `localconfig.vdf` could not be edited on disk.
    DeferredSteamRunning,
    /// No `localconfig.vdf` was found on this machine.
    NotFound,
}

/// Outcome of resetting `gameinfo.gi`, `autoexec.cfg`, and Steam `LaunchOptions`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResetConfigsReport {
    pub gameinfo: GameinfoResetOutcome,
    pub autoexec_removed: bool,
    pub launch_options: LaunchOptionsResetOutcome,
}

#[derive(Debug, thiserror::Error)]
pub enum ResetConfigsError {
    #[error("Deadlock is running; close the game before resetting configs")]
    GameRunning,
    #[error("cannot reset configs while a vanilla launch session is active")]
    VanillaActive,
    #[error(transparent)]
    Perf(#[from] Box<PerfError>),
    #[error(transparent)]
    LaunchOptions(#[from] Box<LaunchOptionsError>),
    #[error("io error on {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}

#[cfg(all(target_pointer_width = "64", not(windows)))]
const _: () = assert!(std::mem::size_of::<ResetConfigsError>() <= 40);
#[cfg(all(target_pointer_width = "64", windows))]
const _: () = assert!(std::mem::size_of::<ResetConfigsError>() <= 48);

fn has_gameinfo_backup(paths: &GamePaths) -> bool {
    let resolved =
        crate::fs_util::resolve_file(&paths.gameinfo).unwrap_or_else(|_| paths.gameinfo.clone());
    let orig = perf::sibling(&resolved, ORIGINAL_SUFFIX);
    let bak = perf::sibling(&resolved, BACKUP_SUFFIX);
    orig.is_file() || bak.is_file()
}

/// Inspect installed mod count and config file presence for Danger Zone prompts.
#[must_use]
pub fn peek(paths: &GamePaths) -> DangerPreview {
    let installed_mods = sidecar::group_all_shards(&paths.addons).len();
    let has_gameinfo_backup = has_gameinfo_backup(paths);
    let has_autoexec =
        fs::symlink_metadata(&paths.autoexec).is_ok_and(|meta| meta.file_type().is_file());
    DangerPreview {
        installed_mods,
        has_gameinfo_backup,
        has_autoexec,
    }
}

/// Uninstall every mod across `addons` and overflow shards while holding `permit`.
///
/// # Errors
///
/// Returns [`InstallError::GameRunning`] before touching disk when Deadlock is
/// running. Individual mod uninstall failures are collected into
/// [`DeleteAllModsReport::failures`].
pub fn delete_all_mods_with(
    paths: &GamePaths,
    game_running: impl Fn() -> bool,
    permit: InstallPermit<'_>,
) -> Result<DeleteAllModsReport, InstallError> {
    if game_running() {
        return Err(InstallError::GameRunning);
    }
    let mods = sidecar::group_all_shards(&paths.addons);
    let mut removed = 0_usize;
    let mut failures = Vec::new();
    for m in mods {
        match install::uninstall_with(&m, &game_running, permit) {
            Ok(()) => removed += 1,
            Err(err) => failures.push(err.to_string()),
        }
    }
    let _ = mount::sync_shard_mounts(paths);
    if profiles::is_set_up(paths) {
        let _ = profiles::sync_active_with_permit(paths, permit);
    }
    Ok(DeleteAllModsReport { removed, failures })
}

/// Reset all Config-tab configs (`gameinfo.gi` restored from original backup,
/// `autoexec.cfg` deleted if present, and Steam `LaunchOptions` cleared).
///
/// # Errors
///
/// See [`reset_all_configs_with`].
pub fn reset_all_configs(
    paths: &GamePaths,
    account_id: Option<u32>,
) -> Result<ResetConfigsReport, ResetConfigsError> {
    reset_all_configs_with(
        paths,
        account_id,
        || game::running_at(&paths.root),
        |acct| launch_options::write("", acct).map(|_| ()),
    )
}

/// Injectable variant of [`reset_all_configs`] for tests.
///
/// Never deletes `gameinfo.gi`; restores the original backup when present.
///
/// # Errors
///
/// Returns [`ResetConfigsError::GameRunning`] if Deadlock is running,
/// [`ResetConfigsError::VanillaActive`] if a vanilla session is active, or
/// [`ResetConfigsError::Perf`] / [`ResetConfigsError::Io`] /
/// [`ResetConfigsError::LaunchOptions`] on failure.
pub fn reset_all_configs_with(
    paths: &GamePaths,
    account_id: Option<u32>,
    game_running: impl Fn() -> bool,
    write_launch_opts: impl FnOnce(Option<u32>) -> Result<(), LaunchOptionsError>,
) -> Result<ResetConfigsReport, ResetConfigsError> {
    if game_running() {
        return Err(ResetConfigsError::GameRunning);
    }
    if vanilla::is_active(paths) {
        return Err(ResetConfigsError::VanillaActive);
    }

    let restored =
        perf::restore_original(paths).map_err(|e| ResetConfigsError::Perf(Box::new(e)))?;
    let gameinfo = if restored {
        let _ = profiles::save_active_gameinfo(paths, Some(profiles::GameinfoPresetKind::Stock));
        GameinfoResetOutcome::RestoredFromBackup
    } else {
        GameinfoResetOutcome::AlreadyStockNoBackup
    };

    let autoexec_removed = match fs::symlink_metadata(&paths.autoexec) {
        Ok(meta) => {
            if !meta.file_type().is_file() {
                return Err(ResetConfigsError::Io {
                    path: paths.autoexec.clone(),
                    source: io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "refusing to delete non-regular autoexec.cfg",
                    ),
                });
            }
            fs::remove_file(&paths.autoexec).map_err(|source| ResetConfigsError::Io {
                path: paths.autoexec.clone(),
                source,
            })?;
            true
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => false,
        Err(source) => {
            return Err(ResetConfigsError::Io {
                path: paths.autoexec.clone(),
                source,
            });
        }
    };

    let launch_options = match write_launch_opts(account_id) {
        Ok(()) => LaunchOptionsResetOutcome::Cleared,
        Err(LaunchOptionsError::SteamRunning) => LaunchOptionsResetOutcome::DeferredSteamRunning,
        Err(LaunchOptionsError::ConfigNotFound) => LaunchOptionsResetOutcome::NotFound,
        Err(other) => return Err(ResetConfigsError::LaunchOptions(Box::new(other))),
    };

    Ok(ResetConfigsReport {
        gameinfo,
        autoexec_removed,
        launch_options,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::addons;
    use crate::install::InstallGuard;
    use crate::perf::ConfigEntry;
    use crate::sidecar::Sidecar;

    const STOCK_GAMEINFO: &str = "\
\"GameInfo\"
{
    \"FileSystem\"
    {
        \"SearchPaths\"
        {
            Game                citadel/addons
            Game                citadel
        }
    }
    \"ConVars\"
    {
        \"r_drawparticles\"       \"1\"
    }
}
";

    fn setup_game(dir: &tempfile::TempDir) -> GamePaths {
        let paths = GamePaths::from_root(dir.path().to_path_buf());
        fs::create_dir_all(&paths.addons).unwrap();
        fs::create_dir_all(paths.autoexec.parent().unwrap()).unwrap();
        fs::write(&paths.gameinfo, STOCK_GAMEINFO).unwrap();
        paths
    }

    #[test]
    fn delete_all_mods_removes_enabled_disabled_unmanaged_and_shard_mods_and_refuses_when_running()
    {
        let dir = tempfile::tempdir().unwrap();
        let paths = setup_game(&dir);

        // Enabled managed mod
        fs::write(paths.addons.join("pak01_dir.vpk"), b"vpk1").unwrap();
        sidecar::write(
            &paths.addons,
            &Sidecar {
                mod_id: "gb-1".into(),
                name: "Enabled Mod".into(),
                version: None,
                version_label: None,
                thumbnail_url: None,
                vpks: vec!["pak01_dir.vpk".into()],
                nsfw: Some(false),
                hero: None,
                category: None,
                notes: None,
                source: None,
                stamps: None,
                unverified: None,
                files: None,
                position_locked: None,
            },
        )
        .unwrap();

        // Disabled managed mod
        fs::write(paths.addons.join("pak02_dir.vpk.disabled"), b"vpk2").unwrap();
        sidecar::write(
            &paths.addons,
            &Sidecar {
                mod_id: "gb-2".into(),
                name: "Disabled Mod".into(),
                version: None,
                version_label: None,
                thumbnail_url: None,
                vpks: vec!["pak02_dir.vpk".into()],
                nsfw: Some(false),
                hero: None,
                category: None,
                notes: None,
                source: None,
                stamps: None,
                unverified: None,
                files: None,
                position_locked: None,
            },
        )
        .unwrap();

        // Unmanaged VPK
        fs::write(paths.addons.join("pak03_dir.vpk"), b"vpk3").unwrap();

        // Overflow shard mod
        let shard2 = addons::shard_dir(&paths.addons, 2).unwrap();
        fs::create_dir_all(&shard2).unwrap();
        fs::write(shard2.join("pak01_dir.vpk"), b"shard2").unwrap();

        assert_eq!(peek(&paths).installed_mods, 4);

        let guard = InstallGuard::acquire(&paths.addons).unwrap();
        let err = delete_all_mods_with(&paths, || true, guard.permit()).unwrap_err();
        assert!(matches!(err, InstallError::GameRunning));
        assert_eq!(peek(&paths).installed_mods, 4);

        let report = delete_all_mods_with(&paths, || false, guard.permit()).unwrap();
        assert_eq!(report.removed, 4);
        assert!(report.failures.is_empty());
        assert_eq!(peek(&paths).installed_mods, 0);
        assert!(paths.gameinfo.is_file());
    }

    #[test]
    fn reset_all_configs_restores_gameinfo_deletes_autoexec_and_clears_launch_options() {
        let dir = tempfile::tempdir().unwrap();
        let paths = setup_game(&dir);

        perf::apply(
            &paths,
            &[ConfigEntry {
                path: vec!["ConVars".into(), "r_drawparticles".into()],
                value: Some("0".into()),
            }],
        )
        .unwrap();
        assert_ne!(fs::read_to_string(&paths.gameinfo).unwrap(), STOCK_GAMEINFO);
        fs::write(&paths.autoexec, "fps_max 0\n").unwrap();

        let preview = peek(&paths);
        assert!(preview.has_gameinfo_backup);
        assert!(preview.has_autoexec);

        let mut cleared_account = None;
        let report = reset_all_configs_with(
            &paths,
            Some(42),
            || false,
            |acct| {
                cleared_account = Some(acct);
                Ok(())
            },
        )
        .unwrap();

        assert_eq!(report.gameinfo, GameinfoResetOutcome::RestoredFromBackup);
        assert!(report.autoexec_removed);
        assert_eq!(report.launch_options, LaunchOptionsResetOutcome::Cleared);
        assert_eq!(cleared_account, Some(Some(42)));
        assert_eq!(fs::read_to_string(&paths.gameinfo).unwrap(), STOCK_GAMEINFO);
        assert!(!paths.autoexec.exists());
    }

    #[test]
    fn reset_all_configs_never_deletes_gameinfo_when_no_backup_exists() {
        let dir = tempfile::tempdir().unwrap();
        let paths = setup_game(&dir);

        let preview = peek(&paths);
        assert!(!preview.has_gameinfo_backup);
        assert!(!preview.has_autoexec);

        let report = reset_all_configs_with(&paths, None, || false, |_| Ok(())).unwrap();
        assert_eq!(report.gameinfo, GameinfoResetOutcome::AlreadyStockNoBackup);
        assert!(!report.autoexec_removed);
        assert!(paths.gameinfo.is_file());
        assert_eq!(fs::read_to_string(&paths.gameinfo).unwrap(), STOCK_GAMEINFO);
    }

    #[test]
    fn reset_all_configs_defers_launch_options_when_steam_running_and_refuses_running_or_vanilla() {
        let dir = tempfile::tempdir().unwrap();
        let paths = setup_game(&dir);
        fs::write(&paths.autoexec, "rate 1000000\n").unwrap();

        let running_err = reset_all_configs_with(&paths, None, || true, |_| Ok(())).unwrap_err();
        assert!(matches!(running_err, ResetConfigsError::GameRunning));
        assert!(paths.autoexec.is_file());

        vanilla::enable(&paths).unwrap();
        let vanilla_err = reset_all_configs_with(&paths, None, || false, |_| Ok(())).unwrap_err();
        assert!(matches!(vanilla_err, ResetConfigsError::VanillaActive));
        vanilla::restore(&paths).unwrap();

        let report = reset_all_configs_with(
            &paths,
            None,
            || false,
            |_| Err(LaunchOptionsError::SteamRunning),
        )
        .unwrap();
        assert_eq!(
            report.launch_options,
            LaunchOptionsResetOutcome::DeferredSteamRunning
        );
        assert!(report.autoexec_removed);
        assert!(!paths.autoexec.exists());
        assert!(paths.gameinfo.is_file());
    }

    #[cfg(unix)]
    #[test]
    fn reset_all_configs_refuses_symlink_autoexec() {
        let dir = tempfile::tempdir().unwrap();
        let paths = setup_game(&dir);
        let outside = dir.path().join("outside.cfg");
        fs::write(&outside, "keep me\n").unwrap();
        std::os::unix::fs::symlink(&outside, &paths.autoexec).unwrap();

        let err = reset_all_configs_with(&paths, None, || false, |_| Ok(())).unwrap_err();
        assert!(matches!(err, ResetConfigsError::Io { .. }));
        assert!(outside.is_file());
    }
}
