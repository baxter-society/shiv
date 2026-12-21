//! Settings Danger Zone page and explicit confirmation dialog.

use rune::tok::type_;
use rune::{El, col, icon, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit, State as KitState};

use super::kit::{CARD_RADIUS, HELPER, INSET, footnote, page, section, setting_row_leading, tint};
use super::{DangerZoneModal, Hooks, ViewCtx};
use crate::i18n;
use crate::icons;
use crate::theme::Palette;
use crate::ui_kit::{self, CARD_TITLE, DialogSize, KICKER, Tone};

fn danger_card(rows: impl IntoIterator<Item = El>, p: &Palette) -> El {
    let mut c = col()
        .w_full()
        .radius(CARD_RADIUS)
        .continuous_corners()
        .fill(p.surface)
        .border(1.0, p.danger.alpha(0.35));
    for (idx, row_el) in rows.into_iter().enumerate() {
        if idx > 0 {
            c = c.child(
                rune::row()
                    .key(format!("sep-{idx}"))
                    .w_full()
                    .px(INSET)
                    .child(
                        rune::el()
                            .role("separator")
                            .grow(1.0)
                            .h(1.0)
                            .fill(tint(p, 0.07)),
                    ),
            );
        }
        c = c.child(row_el);
    }
    c
}

pub(super) fn danger_zone_page<S: 'static>(ctx: &ViewCtx<'_>, hooks: &Hooks<S>) -> El {
    let (p, kit, ui) = (ctx.p, ctx.kit, ctx.ui);
    let busy = ctx.game_running || ui.danger_peeking || ui.danger_modal.is_busy();

    let open_del_cb = hooks.open_delete_all_mods;
    let mut del_btn = Button::new(i18n::settings_danger_delete_mods_btn())
        .variant(ButtonVariant::Danger)
        .control_size(ControlSize::Regular)
        .icon(&icons::TRASH)
        .on_press(move |s: &mut S| open_del_cb(s));
    if busy {
        del_btn = del_btn.state(KitState::Disabled);
    }

    let open_rst_cb = hooks.open_reset_all_configs;
    let mut rst_btn = Button::new(i18n::settings_danger_reset_configs_btn())
        .variant(ButtonVariant::Danger)
        .control_size(ControlSize::Regular)
        .icon(&icons::ALERT)
        .on_press(move |s: &mut S| open_rst_cb(s));
    if busy {
        rst_btn = rst_btn.state(KitState::Disabled);
    }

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
        sections.push(ui_kit::banner::<S>(
            "settings-danger-running",
            Tone::Warn,
            i18n::settings_danger_game_running(),
            None,
            None,
            None,
            p,
            kit,
        ));
    }

    let rows = [
        setting_row_leading(
            icon(&icons::TRASH, 15.0).color(p.danger),
            i18n::settings_danger_delete_mods(),
            i18n::settings_danger_delete_mods_desc(),
            rune::el()
                .key("settings-danger-delete-mods")
                .child(del_btn.build(kit)),
            p,
        ),
        setting_row_leading(
            icon(&icons::ALERT, 15.0).color(p.danger),
            i18n::settings_danger_reset_configs(),
            i18n::settings_danger_reset_configs_desc(),
            rune::el()
                .key("settings-danger-reset-configs")
                .child(rst_btn.build(kit)),
            p,
        ),
    ];

    sections.push(
        section(
            "",
            [
                danger_card(rows, p),
                footnote(i18n::settings_danger_gameinfo_footnote(), p),
            ],
            p,
        )
        .key("danger-section"),
    );

    page(sections)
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

/// Confirmation dialog for Settings Danger Zone actions.
pub(crate) fn danger_confirm_modal<S: 'static>(
    ui: &super::SettingsUiState,
    game_running: bool,
    p: &Palette,
    kit: &Kit,
    hooks: &Hooks<S>,
) -> Option<El> {
    let cancel_cb = hooks.cancel_danger_modal;
    let confirm_cb = hooks.confirm_danger_action;
    let copy = modal_copy_for(&ui.danger_modal, game_running)?;

    let mut details = col().w_full().gap(6.0);
    for line in copy.body_lines {
        details = details.child(
            text(line)
                .font(type_::BODY)
                .color(p.text_muted)
                .w_full()
                .wrap(),
        );
    }

    let mut cancel_btn = Button::new(i18n::cancel())
        .variant(ButtonVariant::Ghost)
        .control_size(ControlSize::Regular)
        .on_press(move |s: &mut S| cancel_cb(s));
    if copy.busy {
        cancel_btn = cancel_btn.state(KitState::Disabled);
    }

    let mut confirm_btn = Button::new(copy.confirm_label)
        .variant(ButtonVariant::Danger)
        .control_size(ControlSize::Regular)
        .on_press(move |s: &mut S| confirm_cb(s));
    if copy.confirm_disabled {
        confirm_btn = confirm_btn.state(KitState::Disabled);
    }

    let mut card_body = col()
        .w_full()
        .gap(12.0)
        .child(
            text(i18n::settings_nav_danger().to_uppercase())
                .font(KICKER)
                .color(p.danger),
        )
        .child(text(copy.title).font(CARD_TITLE).color(p.text))
        .child(details);

    if let Some(err) = copy.error {
        card_body = card_body.child(
            text(err.to_owned())
                .font(HELPER)
                .color(p.danger)
                .w_full()
                .wrap(),
        );
    }

    card_body = card_body.child(ui_kit::modal_footer(vec![
        cancel_btn.build(kit).key("settings-danger-cancel"),
        confirm_btn.build(kit).key("settings-danger-confirm"),
    ]));

    let dismiss: Option<ui_kit::VoidCallback<S>> = if copy.busy {
        None
    } else {
        Some(Box::new(move |s: &mut S| cancel_cb(s)))
    };

    Some(ui_kit::modal_backdrop(
        "settings-danger-modal",
        DialogSize::Normal,
        p,
        card_body,
        dismiss,
    ))
}
