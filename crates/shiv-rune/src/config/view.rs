//! Unified Config view routing between `Gameinfo.gi`, `Autoexec.cfg`, and `Launch Options` tabs.

use anomaly_rune_ui::{Button as UiButton, ButtonSize, ButtonTone, Segmented};
use rune::{El, col, row, text};
use rune_kit::Kit;

use super::worker::{reload_autoexec, reload_launch_options};
use super::{ConfigState, ConfigTab, Hooks, autoexec_view, launch_options_view};
use crate::i18n;
use crate::icons;
use crate::performance::{self, PerfState};
use crate::theme::{Palette, paint_from_palette};
use crate::ui_kit::{self, DialogSize};

fn header_actions<S: 'static>(
    config: &ConfigState,
    perf: &PerfState,
    p: &Palette,
    _kit: &Kit,
    cfg_hooks: Hooks<S>,
    perf_hooks: performance::Hooks<S>,
) -> El {
    let paint = paint_from_palette(p);
    match config.tab {
        ConfigTab::Gameinfo => performance::presets_bar(perf, p, perf_hooks),
        ConfigTab::Autoexec => {
            let mut r = row().gap(8.0).center_y();
            if let Some(status) = &config.autoexec.status {
                let (label, fill, border, fg) = if status.exists {
                    (
                        i18n::autoexec_status_active(),
                        p.ok_soft,
                        p.ok.alpha(0.45),
                        p.ok,
                    )
                } else {
                    (
                        i18n::autoexec_status_missing(),
                        p.warn_soft,
                        p.warn.alpha(0.45),
                        p.warn,
                    )
                };
                r = r.child(ui_kit::pill(label, fill, border, fg));
            }
            r.child(
                UiButton::new(i18n::config_refresh())
                    .key("ax-refresh")
                    .tone(ButtonTone::Neutral)
                    .size(ButtonSize::Regular)
                    .icon(&icons::REFRESH)
                    .disabled(config.autoexec.loading)
                    .on_press(move |s: &mut S| reload_autoexec(s, true, cfg_hooks))
                    .build(paint),
            )
        }
        ConfigTab::LaunchOptions => row().gap(8.0).center_y().child(
            UiButton::new(i18n::config_refresh())
                .key("lo-refresh")
                .tone(ButtonTone::Neutral)
                .size(ButtonSize::Regular)
                .icon(&icons::REFRESH)
                .disabled(config.launch_opts.loading)
                .on_press(move |s: &mut S| reload_launch_options(s, true, cfg_hooks))
                .build(paint),
        ),
    }
}

/// Renders the unified Config screen with `Gameinfo.gi`, `Autoexec.cfg`, and `Launch Options` tabs.
#[allow(
    clippy::too_many_arguments,
    reason = "screen view takes ConfigState, PerfState, palette, kit, width, and hooks for Gameinfo & Config"
)]
pub(crate) fn view<S: 'static>(
    config: &ConfigState,
    perf: &PerfState,
    game_running: bool,
    stage_width: f32,
    p: &Palette,
    kit: &Kit,
    cfg_hooks: Hooks<S>,
    perf_hooks: performance::Hooks<S>,
) -> El {
    let write_cfg = cfg_hooks.write;
    let tab_labels = [
        i18n::config_tab_gameinfo(),
        i18n::config_tab_autoexec(),
        i18n::config_tab_launch_options(),
    ];
    let active_idx = match config.tab {
        ConfigTab::Gameinfo => 0,
        ConfigTab::Autoexec => 1,
        ConfigTab::LaunchOptions => 2,
    };
    let paint = paint_from_palette(p);
    let tabs = row().w_full().child(
        Segmented::new("config-tabs", &tab_labels, Some(active_idx))
            .fit()
            .label(i18n::config_tab_group())
            .on_pick(move |s: &mut S, i, _| {
                let next = match i {
                    0 => ConfigTab::Gameinfo,
                    1 => ConfigTab::Autoexec,
                    _ => ConfigTab::LaunchOptions,
                };
                write_cfg(s).tab = next;
                match next {
                    ConfigTab::Gameinfo => performance::refresh_disk_state(s, true, perf_hooks),
                    ConfigTab::Autoexec => reload_autoexec(s, false, cfg_hooks),
                    ConfigTab::LaunchOptions => reload_launch_options(s, false, cfg_hooks),
                }
            })
            .build(paint),
    );

    let subtitle = match config.tab {
        ConfigTab::Gameinfo => i18n::performance_subtitle(),
        ConfigTab::Autoexec | ConfigTab::LaunchOptions => i18n::config_subtitle(),
    };
    let actions = header_actions(config, perf, p, kit, cfg_hooks, perf_hooks);

    let body = match config.tab {
        ConfigTab::Gameinfo => performance::tab_content(perf, game_running, p, kit, perf_hooks),
        ConfigTab::Autoexec => autoexec_view::view(config, stage_width, p, kit, cfg_hooks),
        ConfigTab::LaunchOptions => launch_options_view::view(config, p, kit, cfg_hooks),
    };

    col()
        .key("config-root")
        .w_full()
        .h_full()
        .child(
            col()
                .w_full()
                .px(22.0)
                .pt(22.0)
                .pb(14.0)
                .gap(12.0)
                .child(ui_kit::page_header(
                    i18n::nav_performance(),
                    Some(subtitle),
                    p,
                    actions,
                ))
                .child(tabs),
        )
        .child(body)
}

/// Confirmation modal for clearing staged `autoexec.cfg` commands.
pub(crate) fn dialog_view<S: 'static>(
    config: &ConfigState,
    p: &Palette,
    _kit: &Kit,
    hooks: Hooks<S>,
) -> Option<El> {
    if !(config.tab == ConfigTab::Autoexec && config.autoexec.clear_confirm_open) {
        return None;
    }
    let paint = paint_from_palette(p);
    let write = hooks.write;
    let body = col()
        .w_full()
        .gap(10.0)
        .child(
            text(i18n::autoexec_clear_title())
                .font(ui_kit::CARD_TITLE)
                .color(p.text),
        )
        .child(
            text(i18n::autoexec_confirm_clear_body(
                config.autoexec.commands.len(),
            ))
            .font(rune::tok::type_::BODY)
            .color(p.text_muted)
            .w_full()
            .wrap(),
        )
        .child(ui_kit::modal_footer(vec![
            UiButton::new(i18n::cancel())
                .tone(ButtonTone::Ghost)
                .size(ButtonSize::Regular)
                .on_press(move |s: &mut S| write(s).autoexec.clear_confirm_open = false)
                .build(paint),
            UiButton::new(i18n::autoexec_clear())
                .key("ax-clear-confirm")
                .tone(ButtonTone::Primary)
                .size(ButtonSize::Regular)
                .on_press(move |s: &mut S| write(s).autoexec.clear_commands())
                .build(paint),
        ]));

    Some(ui_kit::modal_backdrop(
        "ax-clear-modal",
        DialogSize::Normal,
        p,
        body,
        Some(Box::new(move |s: &mut S| {
            write(s).autoexec.clear_confirm_open = false;
        })),
    ))
}
