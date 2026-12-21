//! Settings Game and Updates pages built on `anomaly-rune-ui`.

use std::sync::{Arc, OnceLock};

use anomaly_rune_ui::{
    Button, ButtonSize, ButtonTone, Callout, FactRow, SettingsRow, StatusPill, Tone,
};
use rune::{Cursor, El, col, el, icon, row, spacer, text};
use rune_kit::Progress;
use shiv_app::changelog::{ChangelogRelease, parse_keep_a_changelog, parse_release_notes};
use shiv_app::runtime::{open_system_link, spawn_open_link};

use super::kit::{
    ChipTone, GROUP_CAPS, HELPER, MONO_SMALL, ROW_LABEL, ROW_LABEL_MED, disclosure_row, footnote,
    page, row_button, section, setting_row, state_chip, switch_row, tint,
};
use super::{Hooks, MICRO_MONO, ViewCtx};
use crate::i18n;
use crate::icons;
use crate::theme::Palette;
use crate::ui_kit::InputSpec;
use crate::updater::{RELEASES_URL, UpdateStatus};

const BUNDLED_CHANGELOG: &str = include_str!("../../../../CHANGELOG.md");
const DEFAULT_VISIBLE_RELEASES: usize = 2;

pub(super) fn game_page<S: 'static>(ctx: &ViewCtx<'_>, hooks: &Hooks<S>) -> El {
    let paint = ctx.paint;
    let mut sections = vec![
        game_folder_section(ctx, hooks),
        launch_behavior_section(ctx, hooks),
    ];

    let mut browser_rows = Vec::new();
    if cfg!(any(target_os = "linux", windows)) {
        browser_rows.push(uri_handler_row(ctx, hooks));
        if let Some(err) = &ctx.ui.uri_error {
            browser_rows.push(
                el().key("settings-uri-error")
                    .px(paint.m.row_px)
                    .py(8.0)
                    .child(Callout::danger("settings-uri-err-callout", err.clone()).build(paint)),
            );
        }
    }
    browser_rows.push(registries_disclosure_row(ctx, hooks));
    sections.push(section(
        "settings-sec-sources",
        i18n::settings_label_mod_sources(),
        browser_rows,
        [],
        paint,
    ));

    page(paint, "settings-page-game", sections)
}

pub(super) fn updates_page<S: 'static>(ctx: &ViewCtx<'_>, hooks: &Hooks<S>) -> El {
    let paint = ctx.paint;
    page(
        paint,
        "settings-page-updates",
        [
            updates_section(ctx, hooks),
            changelog_section(ctx, hooks),
            runtime_section(ctx),
        ],
    )
}

fn game_folder_section<S: 'static>(ctx: &ViewCtx<'_>, hooks: &Hooks<S>) -> El {
    let (p, kit, paint, ui, app) = (ctx.p, ctx.kit, ctx.paint, ctx.ui, ctx.app);
    let path_line = ui.detected_game_path.as_ref().map_or_else(
        || i18n::game_not_found().to_owned(),
        |path| i18n::game_detected(&path.display().to_string()),
    );
    let (chip_label, chip_tone) = if ui.detected_game_path.is_some() {
        (i18n::settings_state_detected(), ChipTone::Good)
    } else {
        (i18n::settings_state_not_found(), ChipTone::Attention)
    };

    let status_row = setting_row(
        "game-row-status",
        Some(&icons::FOLDER),
        i18n::settings_game_folder_label(),
        &path_line,
        state_chip("settings-game-status", chip_label, chip_tone, paint),
        paint,
    );

    let browse_cb = hooks.browse_game_path;
    let apply_cb = hooks.apply_game_path;
    let reset_cb = hooks.reset_game_path;

    let input = InputSpec::new(
        "settings-game-path-input",
        &ui.game_path_input,
        i18n::game_override_placeholder(),
        hooks.game_path_edit,
    )
    .label(i18n::settings_game_folder_label())
    .invalid(ui.game_path_error.is_some())
    .height(32.0)
    .on_submit(move |s: &mut S, _| apply_cb(s))
    .build(p, kit);

    let override_col = col()
        .key("game-row-override")
        .w_full()
        .gap(6.0)
        .px(paint.m.row_px)
        .py(10.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(el().grow(1.0).min_w(0.0).child(input))
                .child(row_button(
                    "settings-game-browse",
                    i18n::game_browse(),
                    ButtonTone::Neutral,
                    Some(&icons::FOLDER),
                    false,
                    paint,
                    move |s: &mut S| browse_cb(s),
                ))
                .child(row_button(
                    "settings-game-apply",
                    i18n::game_apply(),
                    ButtonTone::Neutral,
                    None,
                    false,
                    paint,
                    move |s: &mut S| apply_cb(s),
                ))
                .child(row_button(
                    "settings-game-reset",
                    i18n::game_reset(),
                    ButtonTone::Ghost,
                    None,
                    app.game_path_override.is_none(),
                    paint,
                    move |s: &mut S| reset_cb(s),
                )),
        )
        .child(anomaly_rune_ui::field_error(
            paint,
            "settings-game-path-error",
            ui.game_path_error.as_deref(),
        ));

    section(
        "settings-sec-game-folder",
        i18n::settings_label_game_folder(),
        [status_row, override_col],
        [footnote(
            "game-override-hint",
            i18n::game_override_hint(),
            paint,
        )],
        paint,
    )
}

fn launch_behavior_section<S: 'static>(ctx: &ViewCtx<'_>, hooks: &Hooks<S>) -> El {
    let (paint, app) = (ctx.paint, ctx.app);
    let af_cb = hooks.auto_fix_mods;
    let col_cb = hooks.close_on_launch;

    section(
        "settings-sec-launch",
        i18n::settings_label_launch_behavior(),
        [
            switch_row(
                "settings-auto-fix-mods",
                None,
                i18n::repair_auto_fix_toggle(),
                i18n::settings_game_auto_fix_desc(),
                app.auto_fix_mods,
                false,
                paint,
                move |s: &mut S, next| af_cb(s, next),
            ),
            switch_row(
                "settings-close-on-launch",
                None,
                i18n::settings_close_on_launch(),
                i18n::settings_game_close_on_launch_desc(),
                app.close_on_launch,
                false,
                paint,
                move |s: &mut S, next| col_cb(s, next),
            ),
        ],
        [],
        paint,
    )
}

fn uri_handler_row<S: 'static>(ctx: &ViewCtx<'_>, hooks: &Hooks<S>) -> El {
    let (paint, ui) = (ctx.paint, ctx.ui);
    let toggle_cb = hooks.toggle_uri_handler;
    let status_text = if ui.uri_registered {
        i18n::settings_uri_registered()
    } else {
        i18n::settings_uri_unregistered()
    };
    let (chip_label, chip_tone) = if ui.uri_registered {
        (i18n::settings_state_registered(), ChipTone::Good)
    } else {
        (i18n::settings_state_unregistered(), ChipTone::Off)
    };
    let btn_label = if ui.uri_registered {
        i18n::settings_uri_unregister_btn()
    } else {
        i18n::settings_uri_register_btn()
    };
    let trailing = row()
        .gap(8.0)
        .center_y()
        .child(state_chip(
            "settings-uri-state",
            chip_label,
            chip_tone,
            paint,
        ))
        .child(row_button(
            "settings-uri-toggle",
            btn_label,
            if ui.uri_registered {
                ButtonTone::Ghost
            } else {
                ButtonTone::Neutral
            },
            None,
            ui.uri_busy,
            paint,
            move |s: &mut S| toggle_cb(s),
        ));

    setting_row(
        "settings-row-uri",
        Some(&icons::LINK),
        i18n::settings_label_browser_links(),
        status_text,
        trailing,
        paint,
    )
}

fn registries_disclosure_row<S: 'static>(ctx: &ViewCtx<'_>, hooks: &Hooks<S>) -> El {
    disclosure_row(
        "settings-manage-registries",
        Some(&icons::DATABASE),
        i18n::settings_label_mod_sources(),
        &i18n::settings_sources_configured_count(ctx.registries_count),
        i18n::settings_sources_manage_in_browse(),
        ctx.paint,
        hooks.open_registries_in_browse,
    )
}

fn update_actions<S: 'static>(
    status: &UpdateStatus,
    paint: anomaly_rune_ui::Paint,
    hooks: &Hooks<S>,
) -> El {
    let release_url = match status {
        UpdateStatus::Available { url, .. } => Some(url.clone()),
        UpdateStatus::Checking
        | UpdateStatus::Downloading { .. }
        | UpdateStatus::Verifying { .. } => None,
        _ => Some(RELEASES_URL.to_owned()),
    };
    let busy = matches!(
        status,
        UpdateStatus::Checking | UpdateStatus::Downloading { .. } | UpdateStatus::Verifying { .. }
    );
    let check_cb = hooks.check_updates;
    let mut actions = row().gap(8.0).center_y().child(row_button(
        "settings-check-update",
        if matches!(status, UpdateStatus::Checking) {
            i18n::updates_checking()
        } else {
            i18n::updates_check()
        },
        ButtonTone::Neutral,
        Some(&icons::REFRESH),
        busy,
        paint,
        move |s: &mut S| check_cb(s),
    ));

    if matches!(status, UpdateStatus::Downloading { .. }) {
        let cancel_cb = hooks.cancel_update;
        actions = actions.child(row_button(
            "settings-cancel-update",
            i18n::cancel(),
            ButtonTone::Ghost,
            None,
            false,
            paint,
            move |s: &mut S| cancel_cb(s),
        ));
    }

    if let UpdateStatus::Available {
        can_apply: true, ..
    } = status
    {
        let apply_cb = hooks.apply_update;
        actions = actions.child(row_button(
            "settings-apply-update",
            i18n::settings_updates_download_apply(),
            ButtonTone::Primary,
            None,
            false,
            paint,
            move |s: &mut S| apply_cb(s),
        ));
    }
    if let UpdateStatus::ReadyToRestart { tag, .. } = status {
        let restart_cb = hooks.restart_update;
        actions = actions.child(row_button(
            "settings-restart-update",
            i18n::updates_restart(tag),
            ButtonTone::Primary,
            None,
            false,
            paint,
            move |s: &mut S| restart_cb(s),
        ));
    }
    if let Some(url) = release_url {
        actions = actions.child(
            Button::new(i18n::updates_open_release())
                .key("settings-open-release")
                .tone(ButtonTone::Ghost)
                .size(ButtonSize::Small)
                .icon(&icons::EXTERNAL)
                .on_press(move |_: &mut S| {
                    spawn_open_link(
                        "shiv-rune-release",
                        url.clone(),
                        Arc::new(open_system_link),
                        |_| {},
                    );
                })
                .build(paint),
        );
    }
    actions
}

fn update_version_row<S: 'static>(ctx: &ViewCtx<'_>, hooks: &Hooks<S>) -> El {
    let (p, paint) = (ctx.p, ctx.paint);
    let status = &ctx.updater.status;

    let chip = match status {
        UpdateStatus::UpToDate(_) => Some((
            "settings-update-chip",
            i18n::settings_state_up_to_date().to_owned(),
            ChipTone::Good,
        )),
        UpdateStatus::Available { .. } => Some((
            "settings-update-chip",
            i18n::settings_state_update_available().to_owned(),
            ChipTone::Attention,
        )),
        UpdateStatus::ReadyToRestart { tag, .. } => Some((
            "settings-update-chip",
            i18n::settings_updates_staged_ready(tag),
            ChipTone::Good,
        )),
        UpdateStatus::Idle
        | UpdateStatus::Checking
        | UpdateStatus::Downloading { .. }
        | UpdateStatus::Verifying { .. }
        | UpdateStatus::Error(_) => None,
    };

    let mut title_row = row().gap(8.0).center_y().child(
        text(i18n::updates_current(env!("CARGO_PKG_VERSION")))
            .font(paint.row_title())
            .color(paint.text()),
    );
    if let Some((key, label, tone)) = chip {
        title_row = title_row.child(state_chip(key, &label, tone, paint));
    }

    let subtitle = match status {
        UpdateStatus::Checking => Some(i18n::updates_checking().to_owned()),
        UpdateStatus::Available { tag, .. } => Some(i18n::updates_available(tag)),
        _ => None,
    };

    let mut words = col()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .gap(2.0)
        .child(title_row);
    if let Some(sub) = subtitle {
        words = words.child(
            text(sub)
                .font(paint.description())
                .color(paint.muted())
                .w_full()
                .wrap(),
        );
    }

    row()
        .key("update-row-version")
        .w_full()
        .min_h(paint.m.row_h_described)
        .px(paint.m.row_px)
        .py(paint.m.row_py)
        .gap(12.0)
        .center_y()
        .child(icons::shiv_logo(p, 24.0))
        .child(words)
        .child(update_actions(status, paint, hooks))
}

fn updates_section<S: 'static>(ctx: &ViewCtx<'_>, hooks: &Hooks<S>) -> El {
    let (paint, kit, app) = (ctx.paint, ctx.kit, ctx.app);
    let status = &ctx.updater.status;
    let mut rows = vec![update_version_row(ctx, hooks)];
    let mut below = Vec::new();

    match status {
        UpdateStatus::Available { .. } => {
            if let Some(note) = ctx.updater.target_note() {
                below.push(Callout::info("settings-update-note", note).build(paint));
            }
        }
        UpdateStatus::Downloading { tag, progress_pct } => {
            rows.push(
                col()
                    .key("update-row-progress")
                    .w_full()
                    .px(paint.m.row_px)
                    .py(10.0)
                    .gap(6.0)
                    .child(
                        text(i18n::settings_updates_downloading_pct(tag, *progress_pct))
                            .font(paint.row_title())
                            .color(paint.accent())
                            .w_full()
                            .wrap(),
                    )
                    .child(
                        el().w_full().child(
                            Progress::new(Some(f32::from(*progress_pct) / 100.0)).build(kit),
                        ),
                    ),
            );
        }
        UpdateStatus::Verifying { tag } => {
            rows.push(
                el().key("update-row-verifying")
                    .w_full()
                    .px(paint.m.row_px)
                    .py(10.0)
                    .child(
                        text(i18n::settings_updates_verifying(tag))
                            .font(paint.row_title())
                            .color(paint.accent())
                            .w_full()
                            .wrap(),
                    ),
            );
        }
        UpdateStatus::Error(err) => {
            below.push(Callout::danger("settings-update-error", err.clone()).build(paint));
        }
        UpdateStatus::Idle
        | UpdateStatus::Checking
        | UpdateStatus::UpToDate(_)
        | UpdateStatus::ReadyToRestart { .. } => {}
    }

    let auto_cb = hooks.auto_updates;
    rows.push(switch_row(
        "settings-auto-updates",
        None,
        i18n::updates_auto_check(),
        i18n::settings_updates_auto_check_desc(),
        app.auto_check_updates,
        false,
        paint,
        move |s: &mut S, next| auto_cb(s, next),
    ));

    section(
        "settings-sec-updates",
        i18n::settings_label_updates(),
        rows,
        below,
        paint,
    )
}

#[derive(Clone, Copy)]
enum ReleaseBadge {
    Current,
    Available,
}

fn bundled_changelog() -> &'static [ChangelogRelease] {
    static PARSED: OnceLock<Vec<ChangelogRelease>> = OnceLock::new();
    PARSED.get_or_init(|| parse_keep_a_changelog(BUNDLED_CHANGELOG))
}

fn changelog_heading_color(heading: &str, p: &Palette) -> rune::Color {
    if heading.eq_ignore_ascii_case("features") {
        p.accent
    } else if heading.eq_ignore_ascii_case("fixes") {
        p.ok
    } else {
        p.text_muted
    }
}

fn changelog_release_row(
    rel: &ChangelogRelease,
    badge: Option<ReleaseBadge>,
    p: &Palette,
    paint: anomaly_rune_ui::Paint,
) -> El {
    let mut header = row().w_full().gap(8.0).center_y().child(
        text(i18n::settings_updates_version_tag(&rel.version))
            .font(ROW_LABEL_MED)
            .color(paint.text()),
    );
    if let Some(kind) = badge {
        let (label, tone) = match kind {
            ReleaseBadge::Current => (i18n::settings_updates_changelog_current(), Tone::Success),
            ReleaseBadge::Available => (i18n::settings_updates_changelog_new(), Tone::Warning),
        };
        header = header.child(
            StatusPill::new(label)
                .key(format!("changelog-badge-{}", rel.version))
                .tone(tone)
                .compact(true)
                .build(paint),
        );
    }
    header = header.child(spacer());
    if let Some(date) = rel.date.as_deref() {
        header = header.child(text(date.to_owned()).font(MONO_SMALL).color(paint.faint()));
    }

    let mut block = col()
        .key(format!("changelog-rel-{}", rel.version))
        .w_full()
        .px(paint.m.row_px)
        .py(12.0)
        .gap(8.0)
        .child(header);
    for group in &rel.sections {
        let mut group_col = col().w_full().gap(4.0);
        if !group.heading.is_empty() {
            group_col = group_col.child(
                text(group.heading.to_ascii_uppercase())
                    .font(GROUP_CAPS)
                    .color(changelog_heading_color(&group.heading, p)),
            );
        }
        for item in &group.items {
            let mut item_row = row()
                .w_full()
                .gap(6.0)
                .pl(2.0)
                .child(text("\u{2022}").font(HELPER).color(paint.faint()));
            if let Some(scope) = item.scope.as_deref() {
                item_row = item_row.child(
                    el().px(5.0)
                        .py(1.0)
                        .radius(4.0)
                        .fill(tint(p, 0.06))
                        .child(text(scope.to_owned()).font(MICRO_MONO).color(paint.muted())),
                );
            }
            item_row = item_row.child(
                text(item.summary.clone())
                    .font(HELPER)
                    .color(paint.muted())
                    .grow(1.0)
                    .min_w(0.0)
                    .shrink()
                    .wrap(),
            );
            group_col = group_col.child(item_row);
        }
        block = block.child(group_col);
    }
    block
}

fn whats_new_row<S: 'static>(
    prev: &str,
    current_ver: &str,
    paint: anomaly_rune_ui::Paint,
    dismiss_cb: fn(&mut S),
) -> El {
    row()
        .key("settings-whats-new-row")
        .w_full()
        .min_h(paint.m.row_h)
        .px(paint.m.row_px)
        .py(8.0)
        .gap(10.0)
        .center_y()
        .fill(paint.k.c.bg_accent.alpha(0.08))
        .child(icon(&icons::UPDATE_ARROW, 14.0).color(paint.accent()))
        .child(
            text(i18n::settings_updates_whats_new_since(prev, current_ver))
                .font(ROW_LABEL)
                .color(paint.text())
                .grow(1.0)
                .min_w(0.0)
                .shrink()
                .wrap(),
        )
        .child(
            el().key("settings-whats-new-dismiss")
                .role("button")
                .label(i18n::close_label())
                .size(24.0, 24.0)
                .center()
                .radius(6.0)
                .cursor(Cursor::Pointer)
                .hover(paint.k.c.hover)
                .child(icon(&icons::CLOSE, 13.0).color(paint.muted()))
                .on_press(move |s: &mut S| dismiss_cb(s)),
        )
}

fn changelog_section<S: 'static>(ctx: &ViewCtx<'_>, hooks: &Hooks<S>) -> El {
    let (p, paint) = (ctx.p, ctx.paint);
    let current_ver = env!("CARGO_PKG_VERSION");
    let live_parsed = ctx
        .updater
        .latest_release()
        .filter(|rel| shiv_api::tag_is_newer(&rel.tag, current_ver))
        .and_then(|rel| parse_release_notes(&rel.tag, &rel.notes));
    let bundled = bundled_changelog();

    let mut entries: Vec<(&ChangelogRelease, Option<ReleaseBadge>)> =
        Vec::with_capacity(bundled.len() + 1);
    if let Some(ref live) = live_parsed
        && bundled.first().is_none_or(|b| b.version != live.version)
    {
        entries.push((live, Some(ReleaseBadge::Available)));
    }
    for rel in bundled {
        let badge = (rel.version == current_ver).then_some(ReleaseBadge::Current);
        entries.push((rel, badge));
    }

    if entries.is_empty() {
        let empty = el()
            .key("changelog-empty")
            .px(paint.m.row_px)
            .py(12.0)
            .child(
                text(i18n::settings_updates_changelog_empty())
                    .font(paint.description())
                    .color(paint.muted()),
            );
        return section(
            "settings-sec-changelog",
            i18n::settings_updates_changelog(),
            [empty],
            [],
            paint,
        );
    }

    let total = entries.len();
    let expanded = ctx.ui.changelog_expanded;
    let min_for_whats_new = ctx.ui.updated_from_version.as_deref().map_or(0, |prev| {
        entries
            .iter()
            .take_while(|(rel, _)| shiv_api::tag_is_newer(&rel.version, prev))
            .count()
    });
    let default_visible = DEFAULT_VISIBLE_RELEASES.max(min_for_whats_new);
    let visible = if expanded {
        total
    } else {
        total.min(default_visible)
    };

    let mut rows: Vec<El> = Vec::with_capacity(visible + 2);
    if let Some(prev) = ctx.ui.updated_from_version.as_deref() {
        rows.push(whats_new_row(
            prev,
            current_ver,
            paint,
            hooks.dismiss_whats_new,
        ));
    }
    rows.extend(
        entries
            .into_iter()
            .take(visible)
            .map(|(rel, badge)| changelog_release_row(rel, badge, p, paint)),
    );

    if total > default_visible {
        let toggle_cb = hooks.toggle_changelog_expanded;
        let label = if expanded {
            i18n::settings_updates_changelog_show_less().to_owned()
        } else {
            i18n::settings_updates_changelog_show_all(total)
        };
        rows.push(
            SettingsRow::new("settings-changelog-toggle", label)
                .link(move |s: &mut S, _| toggle_cb(s))
                .build(paint),
        );
    }

    section(
        "settings-sec-changelog",
        i18n::settings_updates_changelog(),
        rows,
        [],
        paint,
    )
}

fn runtime_section(ctx: &ViewCtx<'_>) -> El {
    let paint = ctx.paint;
    let (browse_px, preview_px) = ctx.cache_counts;
    section(
        "settings-sec-runtime",
        i18n::settings_label_runtime(),
        [
            FactRow::new(
                "runtime-renderer",
                i18n::settings_runtime_renderer_label(),
                i18n::settings_runtime_renderer_value(),
            )
            .monospace(true)
            .build(paint),
            FactRow::new(
                "runtime-cache",
                i18n::settings_runtime_cache_label(),
                i18n::settings_runtime_cache_value(browse_px, preview_px),
            )
            .monospace(true)
            .tabular(true)
            .build(paint),
        ],
        [],
        paint,
    )
}
