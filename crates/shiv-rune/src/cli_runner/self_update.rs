//! Terminal self-updater (`shiv self-update [--check]`).

use std::sync::atomic::AtomicBool;

use shiv_api::{
    ASSET_ORIGINS, Client, UPDATE_PUBLIC_KEY, asset_signature, latest_release, release_json,
    tag_is_newer, verify_release_signature,
};
use shiv_app::update_target::{
    ManagedChannel, Target, asset_for, detect_target, launch_installer_silent,
    swap_binary_with_retries,
};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const USER_AGENT: &str = concat!("shiv/", env!("CARGO_PKG_VERSION"));
const INSTALL_SH_CMD: &str = "curl -fsSL https://baxter-society.github.io/shiv/install.sh | sh";

pub(crate) fn run_self_update(check_only: bool) -> Result<(), String> {
    let target = detect_target();
    let release = latest_release(|url| release_json(url, USER_AGENT))
        .map_err(|err| format!("could not check latest release: {err}"))?;

    let latest_ver = release.tag.trim_start_matches('v');
    if !tag_is_newer(&release.tag, VERSION) {
        println!("Shiv is up to date (v{VERSION}).");
        return Ok(());
    }

    println!("Update available: v{VERSION} -> v{latest_ver}");
    if check_only {
        return Ok(());
    }

    match &target {
        Target::Managed(ManagedChannel::Nix) => {
            println!(
                "Managed by Nix. Update with:\n  nix profile upgrade --accept-flake-config '.*shiv.*'\nOr in a flake pinned to github:baxter-society/shiv/release:\n  nix flake update shiv"
            );
            return Ok(());
        }
        Target::Managed(ManagedChannel::Flatpak) => {
            println!(
                "Managed by Flatpak. Update with:\n  flatpak update io.github.baxter_society.shiv"
            );
            return Ok(());
        }
        Target::Managed(ManagedChannel::MacApp) => {
            println!(
                "Installed as macOS app bundle (experimental). Update with:\n  {INSTALL_SH_CMD}"
            );
            return Ok(());
        }
        Target::Managed(ManagedChannel::Distro) => {
            println!(
                "Managed by your system package manager. Update Shiv through your distro packages."
            );
            return Ok(());
        }
        Target::Dev => {
            println!(
                "Running from a local Cargo build; pull and rebuild with `cargo build --release`."
            );
            return Ok(());
        }
        Target::Swap(_) | Target::Installer => {}
    }

    let Some(asset_kind) = asset_for(&target) else {
        println!(
            "Automatic swap is not supported for this binary path. Re-run:\n  {INSTALL_SH_CMD}"
        );
        return Ok(());
    };

    let asset_name = asset_kind.file_name(latest_ver);
    let sig_name = format!("{asset_name}.minisig");
    let bin_asset = release
        .asset(&asset_name)
        .ok_or_else(|| format!("release {} is missing asset {asset_name}", release.tag))?;
    let sig_asset = release
        .asset(&sig_name)
        .ok_or_else(|| format!("release {} is missing signature {sig_name}", release.tag))?;

    let signature = asset_signature(&sig_asset.url)
        .map_err(|e| format!("failed to fetch signature {sig_name}: {e}"))?;

    let tempdir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let staged = tempdir.path().join(&asset_name);
    let cancel = AtomicBool::new(false);
    let allowed: Vec<String> = ASSET_ORIGINS.iter().map(|s| (*s).to_owned()).collect();
    let client = Client::new(crate::DEFAULT_API_URL);

    println!("Downloading {asset_name}...");
    client
        .fetch_cancellable(&bin_asset.url, &staged, &cancel, |_, _| {}, Some(&allowed))
        .map_err(|e| format!("download failed: {e}"))?;

    println!("Verifying minisign signature...");
    verify_release_signature(UPDATE_PUBLIC_KEY, &signature, &staged)
        .map_err(|e| format!("signature verification failed: {e}"))?;

    match target {
        Target::Swap(exe_path) => {
            swap_binary_with_retries(&staged, &exe_path)
                .map_err(|e| format!("failed to swap binary at {}: {e}", exe_path.display()))?;
            println!("Updated Shiv to v{latest_ver} at {}.", exe_path.display());
            Ok(())
        }
        Target::Installer => {
            launch_installer_silent(&staged, &asset_name)
                .map_err(|e| format!("failed to launch installer: {e}"))?;
            println!("Launched silent Shiv v{latest_ver} installer.");
            Ok(())
        }
        Target::Managed(_) | Target::Dev => Ok(()),
    }
}
