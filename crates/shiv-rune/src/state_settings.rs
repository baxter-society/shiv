//! Settings, appearance, theme picker, Discord RPC, updates, game path, and Steam account handlers on [`State`].

use std::path::PathBuf;
use std::sync::Arc;

use rune::{TextEdit, Tx};
use shiv_app::game_locator::{locate_game, set_game_root_override};
use shiv_app::rpc::{RpcConfig, RpcStatus};
use shiv_app::runtime::spawn_worker;
use shiv_app::source_filter::{self, SourceKey};
use shiv_core::activity::ActivityKind;
use shiv_core::danger::{
    self, DangerPreview, DeleteAllModsReport, GameinfoResetOutcome, LaunchOptionsResetOutcome,
    ResetConfigsReport,
};
use shiv_core::game;
use shiv_core::install::InstallGuard;
use shiv_core::settings::{HeroPortraitStyle, NavLayout, StartupScreen};
use shiv_core::steam_user::{TrackerSite, discover_accounts, parse_account_id};

use crate::browse::BrowseViewMode;
use crate::i18n::{self, LangPref};
use crate::settings::theme_picker::{
    INPUT_KEY as THEME_PICKER_INPUT_KEY, ThemePickerEffect, ThemePickerEvent,
    option_key as theme_option_key,
};
use crate::settings::{DangerZoneModal, HiddenSection, SettingsPopover, SettingsSection};
use crate::theme::{ColorMode, FontChoice, ThemeId, resolve_font_families};
use crate::ui_kit::Tone;
use crate::{
    Screen, State, clipboard, config, config_hooks, crosshair, crosshair_hooks, launch,
    launch_hooks, perf_hooks, performance, profiles, profiles_hooks, updater,
};

/// Worker body: format the Steam Launch Options command pointing at this executable.
pub(crate) fn format_steam_launch_cmd() -> String {
    let exe = std::env::current_exe()
        .ok()
        .map_or_else(|| "shiv".to_owned(), |p| p.display().to_string());
    if exe.contains(' ') {
        format!("\"{exe}\" --launch-with-command -- %command%")
    } else {
        format!("{exe} --launch-with-command -- %command%")
    }
}

impl State {
    pub(crate) fn select_settings_section(&mut self, section: SettingsSection) {
        self.settings_ui.active_section = section;
        self.settings_ui.open_popover = None;
        let _ = self.settings_ui.theme_picker.step(ThemePickerEvent::Closed);
    }

    pub(crate) fn toggle_settings_popover(&mut self, popover: SettingsPopover) {
        let _ = self.settings_ui.theme_picker.step(ThemePickerEvent::Closed);
        if self.settings_ui.open_popover == Some(popover) {
            self.settings_ui.open_popover = None;
        } else {
            self.settings_ui.open_popover = Some(popover);
        }
    }

    pub(crate) fn close_settings_popover(&mut self) {
        self.settings_ui.open_popover = None;
    }

    pub(crate) fn apply_theme_picker_effects(
        &mut self,
        effects: Vec<ThemePickerEffect>,
        tx: &mut Tx,
    ) -> bool {
        let mut redraw = false;
        for eff in effects {
            match eff {
                ThemePickerEffect::WakeAfter(dur) => tx.wake_after(dur),
                ThemePickerEffect::CommitTheme(theme) => {
                    self.set_theme(theme);
                    redraw = true;
                }
                ThemePickerEffect::FocusInput => tx.focus(THEME_PICKER_INPUT_KEY, false),
                ThemePickerEffect::ScrollIntoView(theme) => {
                    tx.scroll_into_view(theme_option_key(theme));
                }
                ThemePickerEffect::InstantRedraw => {
                    tx.instant();
                    redraw = true;
                }
            }
        }
        redraw
    }

    pub(crate) fn dispatch_theme_picker(&mut self, event: ThemePickerEvent, tx: &mut Tx) -> bool {
        let effects = self.settings_ui.theme_picker.step(event);
        self.apply_theme_picker_effects(effects, tx)
    }

    pub(crate) fn toggle_theme_picker(&mut self, tx: &mut Tx) {
        self.settings_ui.open_popover = None;
        if self.settings_ui.theme_picker.is_open() {
            let _ = self.dispatch_theme_picker(ThemePickerEvent::Closed, tx);
        } else {
            let committed = self.prefs.theme;
            let _ = self.dispatch_theme_picker(ThemePickerEvent::Opened { committed }, tx);
        }
    }

    pub(crate) fn theme_picker_query_edit(&mut self) -> Option<&mut TextEdit> {
        self.settings_ui.theme_picker.query_mut()
    }

    pub(crate) fn theme_picker_query_changed(&mut self, tx: &mut Tx) {
        let _ = self.dispatch_theme_picker(ThemePickerEvent::QueryChanged, tx);
    }

    pub(crate) fn theme_picker_clear_query(&mut self, tx: &mut Tx) {
        let effects = self.settings_ui.theme_picker.clear_query();
        let _ = self.apply_theme_picker_effects(effects, tx);
    }

    pub(crate) fn theme_picker_hover(&mut self, theme: ThemeId, tx: &mut Tx) {
        let _ = self.dispatch_theme_picker(
            ThemePickerEvent::PointerEntered {
                theme,
                now: std::time::Instant::now(),
            },
            tx,
        );
    }

    pub(crate) fn theme_picker_commit(&mut self, theme: ThemeId, tx: &mut Tx) {
        let _ = self.dispatch_theme_picker(ThemePickerEvent::Committed(theme), tx);
    }

    pub(crate) fn close_theme_picker(&mut self) {
        let _ = self.settings_ui.theme_picker.step(ThemePickerEvent::Closed);
    }

    pub(crate) fn sync_discord_rpc(&mut self) {
        if self.boot.is_sample() {
            self.settings_ui.rpc_status = if self.app_settings.discord_rpc.enabled {
                RpcStatus::Idle
            } else {
                RpcStatus::Disabled
            };
            return;
        }
        let console_log = self.launch.console_log.clone().or_else(|| {
            self.settings_ui
                .detected_game_path
                .as_ref()
                .map(|root| shiv_core::game::GamePaths::from_root(root.clone()).console_log())
        });
        let account_id_override = self
            .app_settings
            .tracker
            .player_id_override
            .as_deref()
            .and_then(parse_account_id);
        let detected_account_id = self
            .settings_ui
            .steam_accounts
            .first()
            .map(|a| a.account_id);
        let config = RpcConfig {
            settings: self.app_settings.discord_rpc.clone(),
            account_id_override,
            detected_account_id,
        };
        let handle = self.handle.clone();
        let on_status: Arc<dyn Fn(RpcStatus) + Send + Sync> = Arc::new(move |status| {
            if let Some(ref h) = handle {
                h.update(move |s, _| {
                    s.settings_ui.rpc_status = status;
                });
            }
        });
        if !config.settings.enabled {
            self.settings_ui.rpc_status = RpcStatus::Disabled;
        } else if !self.launch.is_running() || console_log.is_none() {
            self.settings_ui.rpc_status = RpcStatus::Idle;
        }
        self.rpc_controller
            .sync(self.launch.is_running(), console_log, config, on_status);
    }

    pub(crate) fn set_rpc_enabled(&mut self, on: bool) {
        if self.app_settings.discord_rpc.enabled != on {
            self.app_settings.discord_rpc.enabled = on;
            self.save_app_settings();
            self.sync_discord_rpc();
            if on && !self.boot.is_sample() && !self.launch.is_running() {
                launch::check_health(self, true, launch_hooks());
            }
        }
    }

    pub(crate) fn set_rpc_show_hero_image(&mut self, on: bool) {
        if self.app_settings.discord_rpc.show_hero_image != on {
            self.app_settings.discord_rpc.show_hero_image = on;
            self.save_app_settings();
            self.sync_discord_rpc();
        }
    }

    pub(crate) fn set_rpc_show_match_timer(&mut self, on: bool) {
        if self.app_settings.discord_rpc.show_match_timer != on {
            self.app_settings.discord_rpc.show_match_timer = on;
            self.save_app_settings();
            self.sync_discord_rpc();
        }
    }

    pub(crate) fn set_rpc_portrait_style(&mut self, style: HeroPortraitStyle) {
        if self.app_settings.discord_rpc.hero_portrait_style != style {
            self.app_settings.discord_rpc.hero_portrait_style = style;
            self.save_app_settings();
            self.sync_discord_rpc();
        }
    }

    pub(crate) fn set_rpc_profile_site(&mut self, site: Option<TrackerSite>) {
        if self.app_settings.discord_rpc.profile_button_site != site {
            self.app_settings.discord_rpc.profile_button_site = site;
            self.save_app_settings();
            self.sync_discord_rpc();
        }
    }

    pub(crate) fn copy_rpc_steam_cmd(&mut self) {
        if self.boot.is_sample() {
            self.settings_ui.rpc_cmd_copied = true;
            return;
        }
        let cmd = self.settings_ui.rpc_steam_launch_cmd.clone();
        clipboard::copy_text(cmd, self.handle.clone(), |s, res| {
            s.settings_ui.rpc_cmd_copied = res.is_ok();
        });
    }

    pub(crate) fn open_registries_in_browse(&mut self) {
        self.browse.close_detail();
        self.browse.open_registries();
        self.set_screen(Screen::Browse);
    }

    pub(crate) fn set_mode(&mut self, mode: ColorMode, tx: &mut Tx) {
        if self.prefs.mode != mode {
            self.prefs.mode = mode;
            tx.set_color_scheme(mode.to_rune());
            if !self.boot.is_sample() {
                self.prefs_saver.schedule_save(self.prefs);
            }
        }
    }

    pub(crate) fn apply_fonts(&self, tx: &mut Tx) {
        let omarchy_font = self.omarchy_theme.as_ref().and_then(|o| o.font.as_deref());
        let (sans, mono) = resolve_font_families(self.prefs.font, omarchy_font);
        tx.set_font_families(sans, mono);
    }

    pub(crate) fn set_font(&mut self, font: FontChoice, tx: &mut Tx) {
        if self.prefs.font != font {
            self.prefs.font = font;
            self.apply_fonts(tx);
            if !self.boot.is_sample() {
                self.prefs_saver.schedule_save(self.prefs);
            }
        }
    }

    pub(crate) fn set_theme(&mut self, theme: ThemeId) {
        if self.prefs.theme != theme {
            self.prefs.theme = theme;
            if !self.boot.is_sample() {
                self.prefs_saver.schedule_save(self.prefs);
            }
        }
    }

    pub(crate) fn set_lang(&mut self, lang: LangPref) {
        self.prefs.lang = lang;
        i18n::apply_locale(lang);
        if !self.boot.is_sample() {
            self.prefs_saver.schedule_save(self.prefs);
        }
    }

    pub(crate) fn set_startup_screen(&mut self, startup: StartupScreen) {
        if self.app_settings.startup_screen != startup {
            self.app_settings.startup_screen = startup;
            self.save_app_settings();
        }
    }

    pub(crate) fn set_show_nsfw_default(&mut self, show: bool) {
        if self.app_settings.show_nsfw_by_default != show {
            self.app_settings.show_nsfw_by_default = show;
            self.browse.set_show_nsfw(show);
            self.installed.show_nsfw = show;
            self.save_app_settings();
        }
    }

    pub(crate) fn set_browse_nsfw(&mut self, show: bool) {
        self.browse.set_show_nsfw(show);
    }

    pub(crate) fn toggle_browse_favorite(&mut self, mod_id: String) {
        if !self.app_settings.favorite_mods.remove(&mod_id) {
            self.app_settings.favorite_mods.insert(mod_id);
        }
        self.browse.favorites = self.app_settings.favorite_mods.clone();
        self.browse.apply_filter();
        self.save_app_settings();
    }

    pub(crate) fn set_browse_view_mode(&mut self, mode: BrowseViewMode) {
        self.browse.set_view_mode(mode);
        let list_view = mode == BrowseViewMode::List;
        if self.prefs.browse_list_view != list_view {
            self.prefs.browse_list_view = list_view;
            if !self.boot.is_sample() {
                self.prefs_saver.schedule_save(self.prefs);
            }
        }
    }

    pub(crate) fn toggle_sidebar_collapsed(&mut self) {
        self.prefs.sidebar_collapsed = !self.prefs.sidebar_collapsed;
        if !self.boot.is_sample() {
            self.prefs_saver.schedule_save(self.prefs);
        }
    }

    pub(crate) fn toggle_always_on_top(&mut self) {
        let next = !self.crosshair.always_on_top;
        self.crosshair.always_on_top = next;
        if let Some(win) = &self.window_handle {
            win.set_always_on_top(next);
        }
    }

    pub(crate) fn set_nav_layout(&mut self, layout: NavLayout) {
        if self.app_settings.nav_layout != layout {
            self.app_settings.nav_layout = layout;
            self.save_app_settings();
        }
    }

    pub(crate) fn toggle_section(&mut self, section: HiddenSection, show: bool) {
        let hide = !show;
        let hidden = &mut self.app_settings.hidden;
        let fallback_screen = match section {
            HiddenSection::Crosshair => {
                hidden.crosshair = hide;
                Some(Screen::Crosshair)
            }
            HiddenSection::CompLock => {
                hidden.complock = hide;
                Some(Screen::CompLock)
            }
            HiddenSection::Performance => {
                hidden.performance = hide;
                Some(Screen::Performance)
            }
            HiddenSection::Repair => {
                hidden.repair = hide;
                Some(Screen::Repair)
            }
            HiddenSection::Profiles => {
                hidden.profiles = hide;
                Some(Screen::Profiles)
            }
            HiddenSection::Activity => {
                hidden.activity = hide;
                Some(Screen::Activity)
            }
            HiddenSection::TrackerLinks => {
                hidden.tracker_links = hide;
                None
            }
        };
        if hide && fallback_screen == Some(self.screen) {
            if self.screen == Screen::CompLock {
                self.complock.trim_previews();
            }
            self.screen = Screen::Browse;
        }
        self.save_app_settings();
    }

    pub(crate) fn set_auto_updates(&mut self, on: bool) {
        if self.app_settings.auto_check_updates != on {
            self.app_settings.auto_check_updates = on;
            self.save_app_settings();
        }
    }

    pub(crate) fn set_auto_fix_mods(&mut self, on: bool) {
        if self.app_settings.auto_fix_mods != on {
            self.app_settings.auto_fix_mods = on;
            self.save_app_settings();
        }
    }

    pub(crate) fn set_close_on_launch(&mut self, on: bool) {
        if self.app_settings.close_on_launch != on {
            self.app_settings.close_on_launch = on;
            self.save_app_settings();
        }
    }

    /// Discord RPC tails `console.log`, so launches must pass `-condebug` while it is on.
    pub(crate) fn launch_needs_condebug(&self) -> bool {
        self.app_settings.discord_rpc.enabled
    }

    pub(crate) fn set_steam_launch_options(&mut self, options: String, managed: bool) {
        if self.app_settings.steam_launch_options != options
            || self.app_settings.steam_launch_options_managed != managed
        {
            self.app_settings.steam_launch_options = options;
            self.app_settings.steam_launch_options_managed = managed;
            self.save_app_settings();
        }
    }

    pub(crate) fn toggle_uri_handler(&mut self) {
        if self.boot.is_sample() || self.settings_ui.uri_busy {
            return;
        }
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let unregister = self.settings_ui.uri_registered;
        self.settings_ui.uri_busy = true;
        self.settings_ui.uri_error = None;
        spawn_worker(
            "shiv-rune-uri-reg",
            move || -> Result<bool, String> {
                if unregister {
                    shiv_core::uri_handler::unregister().map_err(|e| e.to_string())?;
                    Ok(false)
                } else {
                    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
                    shiv_core::uri_handler::register(&exe).map_err(|e| e.to_string())?;
                    Ok(true)
                }
            },
            move |res| {
                handle.update(move |s, _| {
                    s.settings_ui.uri_busy = false;
                    match res {
                        Ok(Ok(registered)) => {
                            s.settings_ui.uri_registered = registered;
                            s.settings_ui.uri_error = None;
                        }
                        Ok(Err(err)) | Err(err) => {
                            s.settings_ui.uri_error = Some(err);
                        }
                    }
                });
            },
        );
    }

    pub(crate) fn set_browse_source(&mut self, key: SourceKey) {
        self.browse.set_source(key.clone());
        if !self.boot.is_sample() {
            self.source_writer.spawn_save(
                "shiv-rune-src-filter",
                move || {
                    source_filter::save(&key);
                    Ok(())
                },
                |_| {},
            );
        }
    }

    pub(crate) fn set_gamebanana_enabled(&mut self, enabled: bool) {
        if self.browse.gamebanana_enabled != enabled {
            self.browse.gamebanana_enabled = enabled;
            self.browse.refresh_active_sources();
            if !self.boot.is_sample() {
                self.source_writer.spawn_save(
                    "shiv-rune-gb-filter",
                    move || {
                        source_filter::save_gamebanana_enabled(enabled);
                        Ok(())
                    },
                    |_| {},
                );
            }
        }
    }

    pub(crate) fn check_updates_manual(&mut self) {
        if self.boot.is_sample() {
            return;
        }
        updater::check_for_updates(
            self,
            false,
            Arc::clone(&self.pack_store),
            |s| &mut s.updater,
            Some(Self::clear_update_dismissal),
            self.handle.clone(),
        );
    }

    pub(crate) fn dismiss_update_toast(&mut self, tag: String) {
        if self.app_settings.dismissed_update_tag.as_deref() != Some(tag.as_str()) {
            self.app_settings.dismissed_update_tag = Some(tag);
            self.save_app_settings();
        }
    }

    pub(crate) fn clear_update_dismissal(&mut self, tag: &str) {
        if self.app_settings.dismissed_update_tag.as_deref() == Some(tag) {
            self.app_settings.dismissed_update_tag = None;
            self.save_app_settings();
        }
    }

    pub(crate) fn open_updates_settings(&mut self) {
        self.settings_ui.active_section = SettingsSection::Updates;
        self.settings_ui.open_popover = None;
        self.set_screen(Screen::Settings);
    }

    pub(crate) fn apply_update(&mut self) {
        if !self.boot.is_sample() {
            updater::start_apply(self, |s| &mut s.updater, self.handle.clone());
        }
    }

    pub(crate) fn cancel_update(&mut self) {
        if !self.boot.is_sample() {
            self.updater.cancel_apply();
        }
    }

    pub(crate) fn restart_update(&mut self) {
        if !self.boot.is_sample() {
            self.instance_server = None;
            updater::restart_if_ready(self, |s| &mut s.updater);
        }
    }

    pub(crate) fn browse_game_path(&mut self) {
        if self.boot.is_sample() {
            return;
        }
        let Some(handle) = self.handle.clone() else {
            return;
        };
        spawn_worker(
            "shiv-rune-game-picker",
            || rfd::FileDialog::new().pick_folder(),
            move |res| {
                if let Ok(Some(folder)) = res {
                    handle.update(move |s, _| {
                        s.settings_ui.game_path_input = TextEdit::new(folder.to_string_lossy());
                        s.apply_game_path();
                    });
                }
            },
        );
    }

    pub(crate) fn apply_game_path(&mut self) {
        let trimmed = self.settings_ui.game_path_input.text.trim().to_owned();
        let next = (!trimmed.is_empty()).then_some(trimmed);
        self.app_settings.game_path_override.clone_from(&next);
        set_game_root_override(next.as_deref().map(PathBuf::from));
        self.save_app_settings();
        self.reload_game_and_sources();
        self.on_mods_changed();
    }

    pub(crate) fn reset_game_path(&mut self) {
        self.settings_ui.game_path_input = TextEdit::new("");
        self.app_settings.game_path_override = None;
        set_game_root_override(None);
        self.save_app_settings();
        self.reload_game_and_sources();
        self.on_mods_changed();
    }

    pub(crate) fn rescan_steam(&mut self) {
        if self.boot.is_sample() {
            return;
        }
        let Some(handle) = self.handle.clone() else {
            return;
        };
        spawn_worker("shiv-rune-steam-rescan", discover_accounts, move |res| {
            if let Ok(accounts) = res {
                handle.update(move |s, _| {
                    s.settings_ui.steam_accounts = accounts;
                    s.sync_discord_rpc();
                });
            }
        });
    }

    pub(crate) fn apply_steam_id(&mut self) {
        let trimmed = self.settings_ui.steam_id_input.text.trim();
        if trimmed.is_empty() {
            self.app_settings.tracker.player_id_override = None;
            self.save_app_settings();
            self.sync_discord_rpc();
        } else if parse_account_id(trimmed).is_some() {
            self.app_settings.tracker.player_id_override = Some(trimmed.to_owned());
            self.save_app_settings();
            self.sync_discord_rpc();
        }
    }

    pub(crate) fn clear_steam_id(&mut self) {
        self.settings_ui.steam_id_input = TextEdit::new("");
        self.app_settings.tracker.player_id_override = None;
        self.save_app_settings();
        self.sync_discord_rpc();
    }

    pub(crate) fn pick_steam_account(&mut self, account_id: u32) {
        let id_str = account_id.to_string();
        self.settings_ui.steam_id_input = TextEdit::new(&id_str);
        self.app_settings.tracker.player_id_override = Some(id_str);
        self.save_app_settings();
        self.sync_discord_rpc();
    }

    pub(crate) fn toggle_tracker_site(&mut self, site: TrackerSite, visible: bool) {
        self.app_settings.tracker.set_site_visible(site, visible);
        self.save_app_settings();
    }

    pub(crate) fn save_complock_ui_prefs(&mut self) {
        self.app_settings.complock = self.complock.ui_prefs();
        self.save_app_settings();
    }

    pub(crate) fn open_delete_all_mods_confirm(&mut self) {
        self.peek_danger_preview(false);
    }

    pub(crate) fn open_reset_all_configs_confirm(&mut self) {
        self.peek_danger_preview(true);
    }

    fn peek_danger_preview(&mut self, for_configs: bool) {
        if self.boot.is_sample()
            || self.settings_ui.danger_peeking
            || self.settings_ui.danger_modal.is_busy()
            || self.launch.is_running()
        {
            return;
        }
        let Some(handle) = self.handle.clone() else {
            return;
        };
        self.settings_ui.danger_peeking = true;
        self.settings_ui.danger_banner = None;

        spawn_worker(
            "shiv-rune-danger-peek",
            move || -> Result<DangerPreview, String> {
                let paths = locate_game().map_err(|e| e.to_string())?;
                Ok(danger::peek(&paths))
            },
            move |res| {
                handle.update(move |s, _| {
                    s.settings_ui.danger_peeking = false;
                    match res {
                        Ok(Ok(preview)) => {
                            s.settings_ui.danger_modal = if for_configs {
                                DangerZoneModal::ConfirmResetAllConfigs {
                                    has_gameinfo_backup: preview.has_gameinfo_backup,
                                    has_autoexec: preview.has_autoexec,
                                    busy: false,
                                    error: None,
                                }
                            } else {
                                DangerZoneModal::ConfirmDeleteAllMods {
                                    mod_count: preview.installed_mods,
                                    busy: false,
                                    error: None,
                                }
                            };
                        }
                        Ok(Err(err)) | Err(err) => {
                            s.settings_ui.danger_banner = Some((Tone::Danger, err));
                        }
                    }
                });
            },
        );
    }

    pub(crate) fn cancel_danger_modal(&mut self) {
        if !self.settings_ui.danger_modal.is_busy() {
            self.settings_ui.danger_modal = DangerZoneModal::Closed;
        }
    }

    pub(crate) fn confirm_danger_action(&mut self) {
        if self.boot.is_sample() || self.launch.is_running() {
            return;
        }
        let Some(handle) = self.handle.clone() else {
            return;
        };
        match &mut self.settings_ui.danger_modal {
            DangerZoneModal::Closed => {}
            DangerZoneModal::ConfirmDeleteAllMods { busy, error, .. } => {
                if *busy {
                    return;
                }
                *busy = true;
                *error = None;
                spawn_worker(
                    "shiv-rune-danger-delete-mods",
                    move || -> Result<DeleteAllModsReport, String> {
                        let paths = locate_game().map_err(|e| e.to_string())?;
                        let guard =
                            InstallGuard::acquire(&paths.addons).map_err(|e| e.to_string())?;
                        danger::delete_all_mods_with(
                            &paths,
                            || game::running_at(&paths.root),
                            guard.permit(),
                        )
                        .map_err(|e| e.to_string())
                    },
                    move |res| {
                        handle.update(move |s, _| s.finish_delete_all_mods(res));
                    },
                );
            }
            DangerZoneModal::ConfirmResetAllConfigs { busy, error, .. } => {
                if *busy {
                    return;
                }
                *busy = true;
                *error = None;
                let detected = self
                    .settings_ui
                    .steam_accounts
                    .first()
                    .map(|a| a.account_id);
                let account_id = self.app_settings.resolved_account_id(detected);
                spawn_worker(
                    "shiv-rune-danger-reset-configs",
                    move || -> Result<ResetConfigsReport, String> {
                        let paths = locate_game().map_err(|e| e.to_string())?;
                        danger::reset_all_configs(&paths, account_id).map_err(|e| e.to_string())
                    },
                    move |res| {
                        handle.update(move |s, _| s.finish_reset_all_configs(res));
                    },
                );
            }
        }
    }

    fn finish_delete_all_mods(&mut self, res: Result<Result<DeleteAllModsReport, String>, String>) {
        match res {
            Ok(Ok(report)) => {
                self.settings_ui.danger_modal = DangerZoneModal::Closed;
                let (tone, msg) = if report.failures.is_empty() {
                    (
                        Tone::Ok,
                        i18n::settings_danger_deleted_mods_done(report.removed),
                    )
                } else {
                    (
                        Tone::Warn,
                        i18n::settings_danger_deleted_mods_partial(
                            report.removed,
                            report.failures.len(),
                        ),
                    )
                };
                self.settings_ui.danger_banner = Some((tone, msg.clone()));
                if report.removed > 0 {
                    self.activity.record_entry(
                        ActivityKind::Removed,
                        i18n::settings_danger_delete_mods(),
                        msg,
                        None,
                        None,
                        None,
                        None,
                        None,
                    );
                }
                self.on_mods_changed();
                if self.profiles.availability.is_set_up() {
                    profiles::refresh(self, true, profiles_hooks());
                }
                performance::refresh_disk_state(self, false, perf_hooks());
            }
            Ok(Err(err)) | Err(err) => {
                if let DangerZoneModal::ConfirmDeleteAllMods { busy, error, .. } =
                    &mut self.settings_ui.danger_modal
                {
                    *busy = false;
                    *error = Some(err);
                }
            }
        }
    }

    fn finish_reset_all_configs(
        &mut self,
        res: Result<Result<ResetConfigsReport, String>, String>,
    ) {
        match res {
            Ok(Ok(report)) => {
                self.settings_ui.danger_modal = DangerZoneModal::Closed;
                self.app_settings.steam_launch_options.clear();
                self.app_settings.steam_launch_options_managed = matches!(
                    report.launch_options,
                    LaunchOptionsResetOutcome::DeferredSteamRunning
                );
                self.save_app_settings();
                self.config.hydrate_from_settings(&self.app_settings);
                self.perf.discard_all();

                let summary = format_reset_configs_summary(report);
                let tone = if matches!(
                    report.launch_options,
                    LaunchOptionsResetOutcome::DeferredSteamRunning
                ) {
                    Tone::Warn
                } else {
                    Tone::Ok
                };
                self.settings_ui.danger_banner = Some((tone, summary.clone()));
                self.activity.record_entry(
                    ActivityKind::Restored,
                    i18n::settings_danger_reset_configs(),
                    summary,
                    None,
                    None,
                    None,
                    None,
                    None,
                );

                performance::refresh_disk_state(self, true, perf_hooks());
                config::reload_autoexec(self, true, config_hooks());
                config::reload_launch_options(self, true, config_hooks());
                crosshair::reload(self, true, crosshair_hooks());
                self.on_mods_changed();
                if self.profiles.availability.is_set_up() {
                    profiles::refresh(self, true, profiles_hooks());
                }
            }
            Ok(Err(err)) | Err(err) => {
                if let DangerZoneModal::ConfirmResetAllConfigs { busy, error, .. } =
                    &mut self.settings_ui.danger_modal
                {
                    *busy = false;
                    *error = Some(err);
                }
            }
        }
    }
}

fn format_reset_configs_summary(report: ResetConfigsReport) -> String {
    let mut parts = Vec::with_capacity(3);
    parts.push(match report.gameinfo {
        GameinfoResetOutcome::RestoredFromBackup => i18n::settings_danger_done_gameinfo_restored(),
        GameinfoResetOutcome::AlreadyStockNoBackup => i18n::settings_danger_done_gameinfo_stock(),
    });
    if report.autoexec_removed {
        parts.push(i18n::settings_danger_done_autoexec_removed());
    }
    parts.push(match report.launch_options {
        LaunchOptionsResetOutcome::Cleared => i18n::settings_danger_done_launch_cleared(),
        LaunchOptionsResetOutcome::DeferredSteamRunning => {
            i18n::settings_danger_done_launch_steam_running()
        }
        LaunchOptionsResetOutcome::NotFound => i18n::settings_danger_done_launch_not_found(),
    });
    parts.join(" ")
}
