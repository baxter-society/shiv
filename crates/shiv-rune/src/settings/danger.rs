//! Settings Danger Zone page and `anomaly_rune_ui::ModalPanel::alert` confirmation dialog.

use anomaly_rune_ui::{
    Button, ButtonSize, ButtonTone, Callout, ModalPanel, ModalSheet, ModalWidth, ScrimBounds,
    Tone as UiTone,
};
use rune::{El, col, text};

use super::kit::{footnote, page, row_button, setting_row, tinted_card};
use super::{DangerZoneModal, Hooks, ViewCtx};
use crate::i18n;
use crate::icons;
use crate::theme::{Palette, paint_from_palette};
use crate::ui_kit;

pub(super) fn danger_zone_page<S: 'static>(ctx: &ViewCtx<'_>, hooks: &Hooks<S>) -> El {
    let (p, kit, paint, ui) = (ctx.p, ctx.kit, ctx.paint, ctx.ui);
    let busy = ctx.game_running || ui.danger_peeking || ui.danger_modal.is_busy();

    let open_del_cb = hooks.open_delete_all_mods;
    let open_rst_cb = hooks.open_reset_all_configs;

    let mut sections = Vec::new();
    if let Some((tone, msg)) = &ui.danger_banner {
        let dismiss_cb = hooks.dismiss_danger_banner;
        sections.push(ui_kit::banner(
            "settings-danger-banner",
            *tone,
            msg.clone(),
            None,
            None,
            Some(Box::new(move |s: &mut S| dismiss_cb(s))),
            p,
            kit,
        ));
    }
    if ctx.game_running {
        sections.push(
            Callout::warning(
                "settings-danger-running",
                i18n::settings_danger_game_running(),
            )
            .build(paint),
        );
    }

    let rows = [
        setting_row(
            "danger-row-delete-mods",
            Some(&icons::TRASH),
            i18n::settings_danger_delete_mods(),
            i18n::settings_danger_delete_mods_desc(),
            row_button(
                "settings-danger-delete-mods",
                i18n::settings_danger_delete_mods_btn(),
                ButtonTone::Danger,
                Some(&icons::TRASH),
                busy,
                paint,
                move |s: &mut S| open_del_cb(s),
            ),
            paint,
        ),
        setting_row(
            "danger-row-reset-configs",
            Some(&icons::ALERT),
            i18n::settings_danger_reset_configs(),
            i18n::settings_danger_reset_configs_desc(),
            row_button(
                "settings-danger-reset-configs",
                i18n::settings_danger_reset_configs_btn(),
                ButtonTone::Danger,
                Some(&icons::ALERT),
                busy,
                paint,
                move |s: &mut S| open_rst_cb(s),
            ),
            paint,
        ),
    ];

    sections.push(
        col()
            .key("danger-section")
            .w_full()
            .gap(paint.m.label_gap)
            .child(tinted_card(
                "danger-card",
                rows,
                paint,
                p.danger.alpha(0.35),
            ))
            .child(footnote(
                "danger-footnote",
                i18n::settings_danger_gameinfo_footnote(),
                paint,
            )),
    );

    page(paint, "settings-page-danger", sections)
}

struct ModalCopy<'a> {
    title: &'static str,
    body_lines: Vec<String>,
    confirm_label: &'static str,
    confirm_disabled: bool,
    busy: bool,
    error: Option<&'a str>,
}

fn modal_copy_for(modal: &DangerZoneModal, game_running: bool) -> Option<ModalCopy<'_>> {
    match modal {
        DangerZoneModal::Closed => None,
        DangerZoneModal::ConfirmDeleteAllMods {
            mod_count,
            busy,
            error,
        } => {
            let line = if *mod_count == 0 {
                i18n::settings_danger_delete_mods_none().to_owned()
            } else {
                i18n::settings_danger_delete_mods_confirm_body(*mod_count)
            };
            let confirm_label = if *busy {
                i18n::settings_danger_deleting_mods()
            } else {
                i18n::settings_danger_delete_mods_confirm_btn()
            };
            Some(ModalCopy {
                title: i18n::settings_danger_delete_mods(),
                body_lines: vec![line],
                confirm_label,
                confirm_disabled: *busy || game_running || *mod_count == 0,
                busy: *busy,
                error: error.as_deref(),
            })
        }
        DangerZoneModal::ConfirmResetAllConfigs {
            has_gameinfo_backup,
            has_autoexec,
            busy,
            error,
        } => {
            let body_lines = vec![
                if *has_gameinfo_backup {
                    i18n::settings_danger_reset_gameinfo_restore().to_owned()
                } else {
                    i18n::settings_danger_reset_gameinfo_stock().to_owned()
                },
                if *has_autoexec {
                    i18n::settings_danger_reset_autoexec_delete().to_owned()
                } else {
                    i18n::settings_danger_reset_autoexec_none().to_owned()
                },
                i18n::settings_danger_reset_launch_clear().to_owned(),
            ];
            let confirm_label = if *busy {
                i18n::settings_danger_resetting_configs()
            } else {
                i18n::settings_danger_reset_configs_confirm_btn()
            };
            Some(ModalCopy {
                title: i18n::settings_danger_reset_configs(),
                body_lines,
                confirm_label,
                confirm_disabled: *busy || game_running,
                busy: *busy,
                error: error.as_deref(),
            })
        }
    }
}

/// Confirmation dialog for Settings Danger Zone actions using `ModalPanel::alert` + `ModalSheet`.
pub(crate) fn danger_confirm_modal<S: 'static>(
    ui: &super::SettingsUiState,
    game_running: bool,
    p: &Palette,
    _kit: &rune_kit::Kit,
    hooks: &Hooks<S>,
) -> Option<El> {
    let paint = paint_from_palette(p);
    let cancel_cb = hooks.cancel_danger_modal;
    let confirm_cb = hooks.confirm_danger_action;
    let copy = modal_copy_for(&ui.danger_modal, game_running)?;

    let mut details = col().w_full().gap(6.0);
    for (idx, line) in copy.body_lines.into_iter().enumerate() {
        details = details.child(
            text(line)
                .key(format!("danger-line-{idx}"))
                .font(paint.row_title())
                .color(paint.muted())
                .w_full()
                .wrap(),
        );
    }

    let cancel_btn = Button::new(i18n::cancel())
        .key("settings-danger-cancel")
        .tone(ButtonTone::Neutral)
        .size(ButtonSize::Regular)
        .disabled(copy.busy)
        .on_press(move |s: &mut S| cancel_cb(s))
        .build(paint);

    let confirm_btn = Button::new(copy.confirm_label)
        .key("settings-danger-confirm")
        .tone(ButtonTone::Danger)
        .size(ButtonSize::Regular)
        .disabled(copy.confirm_disabled)
        .on_press(move |s: &mut S| confirm_cb(s))
        .build(paint);

    let mut panel = ModalPanel::alert("settings-danger-panel", copy.title, ModalWidth::Narrow)
        .icon(&icons::ALERT, UiTone::Danger)
        .body(details);
    if let Some(err) = copy.error {
        panel = panel.body(Callout::danger("settings-danger-err", err).build(paint));
    }
    let built = panel.button(cancel_btn).button(confirm_btn).build(paint);

    let mut layer = Vec::with_capacity(2);
    ModalSheet::new("settings-danger-modal", built)
        .bounds(ScrimBounds::Window)
        .click_outside(false)
        .close_disabled(copy.busy)
        .on_close(move |s: &mut S| cancel_cb(s))
        .mount(paint, &mut layer);

    Some(
        rune::el()
            .key("settings-danger-modal")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .children(layer),
    )
}
