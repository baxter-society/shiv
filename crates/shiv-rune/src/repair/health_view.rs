//! Folder Health and Backups tab view for Mod Repair.

use anomaly_rune_ui::{Button as UiButton, ButtonSize, ButtonTone};
use rune::tok::{radius, type_};
use rune::{El, ScrollSpec, col, row, spacer, text};
use rune_kit::{Kit, ScrollBar};
use shiv_app::format::fmt_bytes;
use shiv_core::health::FindingKind;

use super::worker::{
    clean_partials, delete_quarantined, fix_all_safe_health, fix_gameinfo_mount,
    open_backups_folder, restore_quarantined,
};
use super::{ConfirmAction, Hooks, RepairState};
use crate::i18n;
use crate::icons;
use crate::theme::{Palette, paint_from_palette};
use crate::ui_kit::{self, KICKER, MICRO_MONO};

fn folder_health_actions<S: 'static>(
    state: &RepairState,
    locked: bool,
    p: &Palette,
    hooks: Hooks<S>,
) -> El {
    let paint = paint_from_palette(p);
    let write = hooks.write;
    let has_missing_mount = state.folder_findings.iter().any(|f| {
        matches!(
            f.kind,
            FindingKind::MissingSearchPath | FindingKind::GameinfoReset
        )
    });
    let partials_count = state
        .folder_findings
        .iter()
        .filter(|f| f.kind == FindingKind::PartialDownload)
        .count();
    let broken_vpk_count = state
        .folder_findings
        .iter()
        .filter(|f| {
            matches!(
                f.kind,
                FindingKind::UnreadableVpk | FindingKind::TruncatedVpk | FindingKind::ZeroByte
            )
        })
        .count();

    let mut folder_actions = row().gap(8.0).center_y();
    if has_missing_mount && partials_count > 0 {
        folder_actions = folder_actions.child(
            UiButton::new(i18n::repair_health_fix_all_btn())
                .key("health-fix-all")
                .tone(ButtonTone::Primary)
                .size(ButtonSize::Small)
                .disabled(locked)
                .on_press(move |s: &mut S| fix_all_safe_health(s, hooks))
                .build(paint),
        );
    } else if has_missing_mount {
        folder_actions = folder_actions.child(
            UiButton::new(i18n::launch_fix_mount())
                .key("health-fix-mount")
                .tone(ButtonTone::Primary)
                .size(ButtonSize::Small)
                .disabled(locked)
                .on_press(move |s: &mut S| fix_gameinfo_mount(s, hooks))
                .build(paint),
        );
    } else if partials_count > 0 {
        folder_actions = folder_actions.child(
            UiButton::new(i18n::repair_health_clean_partials_btn(partials_count))
                .key("health-clean-part")
                .tone(ButtonTone::Neutral)
                .size(ButtonSize::Small)
                .disabled(locked)
                .on_press(move |s: &mut S| clean_partials(s, hooks))
                .build(paint),
        );
    }
    if broken_vpk_count > 0 {
        folder_actions = folder_actions.child(
            UiButton::new(i18n::repair_health_quarantine_btn(broken_vpk_count))
                .key("health-quarantine")
                .tone(ButtonTone::Neutral)
                .size(ButtonSize::Small)
                .disabled(locked)
                .on_press(move |s: &mut S| {
                    write(s).confirm = Some(ConfirmAction::QuarantineBroken);
                })
                .build(paint),
        );
    }
    folder_actions
}

fn folder_health_card<S: 'static>(
    state: &RepairState,
    locked: bool,
    p: &Palette,
    hooks: Hooks<S>,
) -> El {
    let folder_actions = folder_health_actions(state, locked, p, hooks);

    let mut health_card = col()
        .w_full()
        .padding(14.0)
        .gap(8.0)
        .radius(radius::MD)
        .continuous_corners()
        .fill(p.surface)
        .border(1.0, p.border)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    text(i18n::repair_health_folder_kicker())
                        .font(KICKER)
                        .color(p.text_subtle),
                )
                .child(spacer())
                .child(folder_actions),
        );

    if state.folder_findings.is_empty() {
        health_card = health_card.child(
            text(i18n::launch_all_passed())
                .font(type_::LABEL)
                .color(p.ok),
        );
    } else {
        for (i, finding) in state.folder_findings.iter().enumerate() {
            let mut item = col()
                .key(format!("health-find-{i}"))
                .w_full()
                .padding(8.0)
                .gap(2.0)
                .radius(radius::SM)
                .fill(p.sunken)
                .border(1.0, p.border)
                .child(
                    text(i18n::launch_finding_title(finding.kind))
                        .font(type_::LABEL)
                        .color(p.danger),
                );
            if let Some(file) = &finding.file {
                item = item.child(
                    text(file.display().to_string())
                        .font(MICRO_MONO)
                        .color(p.text)
                        .w_full()
                        .truncate(),
                );
            }
            item = item.child(
                text(finding.detail.clone())
                    .font(MICRO_MONO)
                    .color(p.text_muted)
                    .wrap(),
            );
            health_card = health_card.child(item);
        }
    }

    if !state.quarantined.is_empty() {
        health_card = append_quarantine_rows(health_card, state, locked, p, hooks);
    }
    health_card
}

fn append_quarantine_rows<S: 'static>(
    mut health_card: El,
    state: &RepairState,
    locked: bool,
    p: &Palette,
    hooks: Hooks<S>,
) -> El {
    let paint = paint_from_palette(p);
    health_card = health_card.child(
        text(i18n::repair_health_quarantine_kicker(
            state.quarantined.len(),
        ))
        .font(KICKER)
        .color(p.text_subtle),
    );
    for q in &state.quarantined {
        let r_name = q.name.clone();
        let d_name = q.name.clone();
        let res_btn = UiButton::new(i18n::repair_restore_btn())
            .tone(ButtonTone::Neutral)
            .size(ButtonSize::Small)
            .disabled(locked)
            .on_press(move |s: &mut S| restore_quarantined(s, r_name.clone(), hooks))
            .build(paint);
        let del_btn = UiButton::new(i18n::delete_label())
            .tone(ButtonTone::Ghost)
            .size(ButtonSize::Small)
            .disabled(locked)
            .on_press(move |s: &mut S| delete_quarantined(s, d_name.clone(), hooks))
            .build(paint);
        health_card = health_card.child(
            row()
                .w_full()
                .padding(8.0)
                .gap(8.0)
                .center_y()
                .radius(radius::SM)
                .fill(p.sunken)
                .border(1.0, p.border)
                .child(
                    text(q.name.clone())
                        .font(MICRO_MONO)
                        .color(p.text)
                        .grow(1.0)
                        .min_w(0.0)
                        .truncate(),
                )
                .child(
                    text(fmt_bytes(q.size_bytes))
                        .font(MICRO_MONO)
                        .color(p.text_subtle),
                )
                .child(res_btn)
                .child(del_btn),
        );
    }
    health_card
}

fn backup_row_card<S: 'static>(
    b: &shiv_repair::BackupSummary,
    expanded: bool,
    locked: bool,
    p: &Palette,
    write: fn(&mut S) -> &mut RepairState,
) -> El {
    let paint = paint_from_palette(p);
    let toggle_name = b.name.clone();
    let r_name = b.name.clone();
    let d_name = b.name.clone();
    let restore_btn = UiButton::new(i18n::repair_restore_btn())
        .tone(ButtonTone::Neutral)
        .size(ButtonSize::Small)
        .disabled(locked)
        .on_press(move |s: &mut S| {
            write(s).confirm = Some(ConfirmAction::RestoreBackup(r_name.clone()));
        })
        .build(paint);
    let delete_btn = UiButton::new(i18n::delete_label())
        .tone(ButtonTone::Ghost)
        .size(ButtonSize::Small)
        .disabled(locked)
        .on_press(move |s: &mut S| {
            write(s).confirm = Some(ConfirmAction::DeleteBackup(d_name.clone()));
        })
        .build(paint);

    let mut top = row().w_full().gap(10.0).center_y().child(
        col()
            .grow(1.0)
            .min_w(0.0)
            .gap(2.0)
            .child(
                text(b.created_label.clone())
                    .font(type_::LABEL)
                    .color(p.text),
            )
            .child(
                text(i18n::repair_backup_meta(
                    b.file_count,
                    &fmt_bytes(b.total_bytes),
                ))
                .font(MICRO_MONO)
                .color(p.text_subtle),
            ),
    );
    if !b.files.is_empty() {
        let lbl = if expanded {
            i18n::repair_backup_hide_files().to_owned()
        } else {
            i18n::repair_backup_show_files(b.files.len())
        };
        top = top.child(
            UiButton::new(lbl)
                .tone(ButtonTone::Ghost)
                .size(ButtonSize::Small)
                .on_press(move |s: &mut S| write(s).toggle_expanded_backup(&toggle_name))
                .build(paint),
        );
    }
    top = top.child(restore_btn).child(delete_btn);

    let mut bk_card = col()
        .key(format!("backup-{}", b.name))
        .w_full()
        .padding(10.0)
        .gap(6.0)
        .radius(radius::SM)
        .fill(p.sunken)
        .border(1.0, p.border)
        .child(top);
    if expanded && !b.files.is_empty() {
        let mut flist = col()
            .w_full()
            .pt(6.0)
            .gap(2.0)
            .border_sides([1.0, 0.0, 0.0, 0.0], p.border);
        for f in &b.files {
            flist = flist.child(
                text(f.clone())
                    .font(MICRO_MONO)
                    .color(p.text_muted)
                    .w_full()
                    .truncate(),
            );
        }
        bk_card = bk_card.child(flist);
    }
    bk_card
}

fn backups_section<S: 'static>(
    state: &RepairState,
    locked: bool,
    p: &Palette,
    hooks: Hooks<S>,
) -> El {
    let paint = paint_from_palette(p);
    let write = hooks.write;
    let mut backups_card = col()
        .w_full()
        .padding(14.0)
        .gap(8.0)
        .radius(radius::MD)
        .continuous_corners()
        .fill(p.surface)
        .border(1.0, p.border)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    text(i18n::repair_backups_kicker(state.backups.len()))
                        .font(KICKER)
                        .color(p.text_subtle),
                )
                .child(spacer())
                .child(
                    UiButton::new(i18n::activity_open_folder())
                        .tone(ButtonTone::Ghost)
                        .size(ButtonSize::Small)
                        .icon(&icons::FOLDER)
                        .on_press(move |s: &mut S| open_backups_folder(s, hooks))
                        .build(paint),
                ),
        );

    if state.backups.is_empty() {
        backups_card = backups_card.child(
            text(i18n::repair_backups_empty())
                .font(type_::LABEL)
                .color(p.text_muted),
        );
    } else {
        for b in &state.backups {
            let expanded = state.expanded_backups.contains(&b.name);
            backups_card = backups_card.child(backup_row_card(b, expanded, locked, p, write));
        }
    }
    backups_card
}

pub(super) fn health_and_backups_tab<S: 'static>(
    state: &RepairState,
    locked: bool,
    p: &Palette,
    kit: &Kit,
    hooks: Hooks<S>,
) -> El {
    let health_card = folder_health_card(state, locked, p, hooks);
    let backups_card = backups_section(state, locked, p, hooks);

    col()
        .key("repair-health-scroll")
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(
            col()
                .w_full()
                .pr(14.0)
                .gap(12.0)
                .child(health_card)
                .child(backups_card),
        )
        .scroll_bar_styled(ui_kit::scrollbar_style(p, kit))
}
