//! Settings Steam & Trackers and Discord Rich Presence pages built on `anomaly-rune-ui`.

use anomaly_rune_ui::{
    ButtonTone, CopyButton, FactRow, Picker, PickerOption, PickerStyle, SettingsRow, Tone,
};
use rune::tok::radius;
use rune::{Cursor, El, col, el, row, text};
use shiv_app::rpc::RpcStatus;
use shiv_core::settings::HeroPortraitStyle;
use shiv_core::steam_user::{TrackerSite, parse_account_id};

use super::kit::{INSET, footnote, page, row_button, section, setting_row, switch_row};
use super::{HiddenSection, Hooks, MICRO_MONO, SettingsUiState, ViewCtx};
use crate::i18n;
use crate::icons;
use crate::theme::Palette;
use crate::ui_kit::InputSpec;

pub(super) fn steam_trackers_page<S: 'static>(ctx: &ViewCtx<'_>, hooks: &Hooks<S>) -> El {
    page(
        ctx.paint,
        "settings-page-trackers",
        [
            steam_account_section(ctx, hooks),
            tracker_links_section(ctx, hooks),
        ],
    )
}

pub(super) fn discord_page<S: 'static>(
    ctx: &ViewCtx<'_>,
    hooks: &Hooks<S>,
    select_layer: &mut Vec<El>,
) -> El {
    page(
        ctx.paint,
        "settings-page-discord",
        [discord_rpc_section(ctx, hooks, select_layer)],
    )
}

fn tracker_links_section<S: 'static>(ctx: &ViewCtx<'_>, hooks: &Hooks<S>) -> El {
    let (paint, app) = (ctx.paint, ctx.app);
    let on_toggle_master = hooks.toggle_section;
    let shown = !app.hidden.tracker_links;
    let mut rows = vec![switch_row(
        "settings-show-trackers",
        Some(&icons::EXTERNAL),
        i18n::trackers_show_panel(),
        "",
        shown,
        false,
        paint,
        move |s: &mut S, next| on_toggle_master(s, HiddenSection::TrackerLinks, next),
    )];

    if shown {
        let toggle_site = hooks.toggle_tracker_site;
        for site in TrackerSite::ALL {
            let on = app.tracker.is_site_visible(site);
            let sw = rune_kit::Switch::new(on)
                .label(site.label())
                .hide_label()
                .on_toggle(move |s: &mut S| toggle_site(s, site, !on))
                .build(paint.k)
                .key(format!("tracker-toggle-{}", site.id()));
            rows.push(
                row()
                    .key(format!("tracker-row-{}", site.id()))
                    .w_full()
                    .min_h(paint.m.row_h)
                    .px(paint.m.row_px)
                    .py(paint.m.row_py)
                    .gap(paint.m.icon_lead - 17.0)
                    .center_y()
                    .child(icons::tracker_favicon_el(site, 17.0))
                    .child(
                        text(site.label())
                            .font(paint.row_title())
                            .color(paint.text())
                            .grow(1.0)
                            .truncate(),
                    )
                    .child(sw),
            );
        }
    }

    section(
        "settings-sec-trackers",
        i18n::settings_label_tracker_links(),
        rows,
        [],
        paint,
    )
}

fn steam_account_section<S: 'static>(ctx: &ViewCtx<'_>, hooks: &Hooks<S>) -> El {
    let (p, kit, paint, ui, app) = (ctx.p, ctx.kit, ctx.paint, ctx.ui, ctx.app);
    let detected = ui.steam_accounts.first().map(|a| a.account_id);
    let resolved = app.resolved_account_id(detected);

    let raw_input = ui.steam_id_input.text.trim();
    let input_valid = raw_input.is_empty() || parse_account_id(raw_input).is_some();

    let detected_line = ui.steam_accounts.first().map_or_else(
        || i18n::trackers_none_detected().to_owned(),
        |acc| i18n::trackers_detected(&acc.display_label()),
    );
    let rescan_cb = hooks.rescan_steam;
    let status_row = setting_row(
        "steam-row-status",
        Some(&icons::USER),
        i18n::settings_label_steam_account(),
        &detected_line,
        row_button(
            "settings-steam-rescan",
            i18n::trackers_rescan(),
            ButtonTone::Ghost,
            Some(&icons::REFRESH),
            false,
            paint,
            move |s: &mut S| rescan_cb(s),
        ),
        paint,
    );

    let mut rows = vec![status_row];
    if !ui.steam_accounts.is_empty() {
        rows.push(
            steam_accounts_strip(p, ui, resolved, hooks.pick_steam_account)
                .key("steam-row-accounts"),
        );
    }

    let apply_cb = hooks.apply_steam_id;
    let clear_cb = hooks.clear_steam_id;
    let input = InputSpec::new(
        "settings-steam-id-input",
        &ui.steam_id_input,
        i18n::trackers_override_placeholder(),
        hooks.steam_id_edit,
    )
    .label(i18n::settings_trackers_override_label())
    .invalid(!input_valid)
    .height(32.0)
    .on_submit(move |s: &mut S, _| apply_cb(s))
    .build(p, kit);

    let err_msg = (!input_valid).then(i18n::trackers_invalid);
    let mut override_block = col()
        .key("steam-row-override")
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
                    "settings-steam-apply",
                    i18n::game_apply(),
                    ButtonTone::Neutral,
                    None,
                    false,
                    paint,
                    move |s: &mut S| apply_cb(s),
                ))
                .child(row_button(
                    "settings-steam-clear",
                    i18n::game_reset(),
                    ButtonTone::Ghost,
                    None,
                    app.tracker.player_id_override.is_none(),
                    paint,
                    move |s: &mut S| clear_cb(s),
                )),
        )
        .child(anomaly_rune_ui::field_error(
            paint,
            "settings-steam-error",
            err_msg,
        ));
    if input_valid && let Some(id) = resolved {
        override_block = override_block.child(
            text(i18n::trackers_resolved(id))
                .font(paint.mono())
                .color(paint.success()),
        );
    }
    rows.push(override_block);

    section(
        "settings-sec-steam",
        i18n::settings_label_steam_account(),
        rows,
        [],
        paint,
    )
}

fn steam_accounts_strip<S: 'static>(
    p: &Palette,
    ui: &SettingsUiState,
    resolved: Option<u32>,
    pick_cb: fn(&mut S, u32),
) -> El {
    let mut strip = row().w_full().px(INSET).py(8.0).gap(6.0).center_y();
    for acc in ui.steam_accounts.iter().take(4) {
        let aid = acc.account_id;
        let selected = resolved == Some(aid);
        strip = strip.child(
            el().key(format!("steam-acc-{aid}"))
                .h(26.0)
                .px(10.0)
                .center()
                .cursor(Cursor::Pointer)
                .radius(radius::SM)
                .fill(if selected { p.accent_soft } else { p.pill })
                .border(1.0, if selected { p.accent } else { p.border })
                .hover_fill(p.pill_hover)
                .child(
                    text(acc.display_label())
                        .font(MICRO_MONO)
                        .color(if selected { p.accent } else { p.text_muted }),
                )
                .on_press(move |s: &mut S| pick_cb(s, aid)),
        );
    }
    strip
}

fn rpc_status_line(status: &RpcStatus) -> (String, Tone) {
    match status {
        RpcStatus::Disabled => (i18n::settings_rpc_off().to_owned(), Tone::Muted),
        RpcStatus::Idle => (i18n::settings_rpc_status_idle().to_owned(), Tone::Muted),
        RpcStatus::WaitingForLog => (
            i18n::settings_rpc_status_waiting_log().to_owned(),
            Tone::Warning,
        ),
        RpcStatus::ConnectingDiscord { summary } => {
            (i18n::settings_rpc_status_connecting(summary), Tone::Warning)
        }
        RpcStatus::Connected { summary } => {
            (i18n::settings_rpc_status_connected(summary), Tone::Success)
        }
    }
}

fn portrait_style_id(style: HeroPortraitStyle) -> &'static str {
    match style {
        HeroPortraitStyle::Normal => "normal",
        HeroPortraitStyle::Gloat => "gloat",
        HeroPortraitStyle::Critical => "critical",
        HeroPortraitStyle::Icon => "icon",
        HeroPortraitStyle::FullBody => "full-body",
    }
}

fn portrait_style_from_id(id: &str) -> HeroPortraitStyle {
    match id {
        "gloat" => HeroPortraitStyle::Gloat,
        "critical" => HeroPortraitStyle::Critical,
        "icon" => HeroPortraitStyle::Icon,
        "full-body" => HeroPortraitStyle::FullBody,
        _ => HeroPortraitStyle::Normal,
    }
}

fn discord_rpc_section<S: 'static>(
    ctx: &ViewCtx<'_>,
    hooks: &Hooks<S>,
    select_layer: &mut Vec<El>,
) -> El {
    let (paint, ui, app) = (ctx.paint, ctx.ui, ctx.app);
    let rpc = &app.discord_rpc;
    let on_enabled = hooks.rpc_enabled;
    let (status_text, status_tone) = rpc_status_line(&ui.rpc_status);
    let enable_row = SettingsRow::new("rpc-row-enable", i18n::settings_rpc_enable())
        .status(status_text, status_tone)
        .switch(rpc.enabled, move |s: &mut S, next| on_enabled(s, next))
        .build(paint);

    let mut rows = vec![enable_row];
    if !rpc.enabled {
        return section(
            "settings-sec-rpc",
            i18n::settings_label_discord_rpc(),
            rows,
            [],
            paint,
        );
    }

    rows.extend(discord_rpc_detail_rows(ctx, hooks, select_layer));

    section(
        "settings-sec-rpc",
        i18n::settings_label_discord_rpc(),
        rows,
        [footnote(
            "rpc-footnote",
            i18n::settings_rpc_steam_hint(),
            paint,
        )],
        paint,
    )
}

fn discord_rpc_detail_rows<S: 'static>(
    ctx: &ViewCtx<'_>,
    hooks: &Hooks<S>,
    select_layer: &mut Vec<El>,
) -> [El; 5] {
    let (paint, ui, rpc) = (ctx.paint, ctx.ui, &ctx.app.discord_rpc);
    let on_hero_img = hooks.rpc_show_hero_image;
    let on_timer = hooks.rpc_show_match_timer;
    let on_portrait = hooks.rpc_portrait_style;

    let portrait_opts: Vec<PickerOption> = HeroPortraitStyle::ALL
        .into_iter()
        .map(|s| PickerOption::new(portrait_style_id(s), s.label()))
        .collect();
    let portrait_picker = Picker::new(
        "settings-rpc-portrait-picker",
        &portrait_opts,
        Some(portrait_style_id(rpc.hero_portrait_style)),
        &ui.picker_rpc_portrait,
        hooks.picker_rpc_portrait,
    )
    .style(PickerStyle::Inline)
    .label(i18n::settings_rpc_portrait_style())
    .min_width(196.0)
    .on_choose(move |s: &mut S, id, _| on_portrait(s, portrait_style_from_id(id)))
    .build(paint, select_layer);

    let profile_picker = discord_rpc_profile_picker(ctx, hooks, select_layer);

    let copy_btn = CopyButton::new(
        "settings-rpc-copy-cmd",
        ui.rpc_steam_launch_cmd.clone(),
        &ui.copy_rpc_cmd,
        hooks.copy_rpc_cmd,
    )
    .label(i18n::settings_rpc_copy())
    .copied_label(i18n::settings_rpc_copied())
    .show_label(true)
    .compact()
    .build(paint);

    [
        switch_row(
            "settings-rpc-hero",
            None,
            i18n::settings_rpc_show_hero(),
            "",
            rpc.show_hero_image,
            false,
            paint,
            move |s: &mut S, next| on_hero_img(s, next),
        ),
        switch_row(
            "settings-rpc-timer",
            None,
            i18n::settings_rpc_show_timer(),
            "",
            rpc.show_match_timer,
            false,
            paint,
            move |s: &mut S, next| on_timer(s, next),
        ),
        setting_row(
            "rpc-row-portrait",
            None,
            i18n::settings_rpc_portrait_style(),
            "",
            portrait_picker,
            paint,
        ),
        setting_row(
            "rpc-row-profile",
            None,
            i18n::settings_rpc_profile_button(),
            "",
            profile_picker,
            paint,
        ),
        FactRow::new(
            "rpc-row-cmd",
            i18n::settings_rpc_steam_hint(),
            ui.rpc_steam_launch_cmd.clone(),
        )
        .monospace(true)
        .wrap(true)
        .trailing(copy_btn)
        .build(paint),
    ]
}

fn discord_rpc_profile_picker<S: 'static>(
    ctx: &ViewCtx<'_>,
    hooks: &Hooks<S>,
    select_layer: &mut Vec<El>,
) -> El {
    let (paint, ui, rpc) = (ctx.paint, ctx.ui, &ctx.app.discord_rpc);
    let on_site = hooks.rpc_profile_site;
    let mut profile_opts = Vec::with_capacity(TrackerSite::ALL.len() + 1);
    profile_opts.push(PickerOption::new("off", i18n::settings_rpc_off()));
    for site in TrackerSite::ALL {
        profile_opts.push(PickerOption::new(site.id(), site.label()));
    }
    let current_profile_id = rpc.profile_button_site.map_or("off", TrackerSite::id);
    Picker::new(
        "settings-rpc-profile-picker",
        &profile_opts,
        Some(current_profile_id),
        &ui.picker_rpc_profile,
        hooks.picker_rpc_profile,
    )
    .style(PickerStyle::Inline)
    .label(i18n::settings_rpc_profile_button())
    .min_width(196.0)
    .on_choose(move |s: &mut S, id, _| {
        let site = if id == "off" {
            None
        } else {
            TrackerSite::ALL.into_iter().find(|t| t.id() == id)
        };
        on_site(s, site);
    })
    .build(paint, select_layer)
}
