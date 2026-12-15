//! CompLock FOV studio preview widget and compact pack summary & action bar.

use std::sync::Arc;

use rune::tok::{TextStyle, radius, type_};
use rune::{Cursor, Curve, Easing, El, SurfaceFit, col, el, icon, row, spacer, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Divider, Kit, RollingText, Slider};
use shiv_app::format::fmt_size;
use shiv_core::complock::{Fov, site_url};

use super::{
    CompLockState, KICKER, METRIC, MICRO_MONO, ManifestEntry, format_signed_pct, fov_degrees,
    fov_stock_box_ratio, fov_zoom_scale,
};
use crate::i18n;
use crate::icons;
use crate::performance::{self, PerfState};
use crate::theme::Palette;
use crate::ui_kit;

const SUMMARY_METRIC: TextStyle = TextStyle::new(18.0, 700.0).mono();

#[allow(
    clippy::too_many_arguments,
    reason = "FOV studio takes state, fov metadata, responsive dimensions, theme, kit, and lens"
)]
pub(super) fn fov_studio<S: 'static>(
    state: &CompLockState,
    fov: &Fov,
    card_inner_w: f32,
    preview_w: f32,
    preview_h: f32,
    p: &Palette,
    kit: &Kit,
    lens: fn(&mut S) -> &mut CompLockState,
) -> El {
    let stops = state.cached_fov_stops();
    let current = if stops.iter().any(|s| s == &state.fov_value) {
        state.fov_value.as_str()
    } else {
        fov.default.as_str()
    };
    let deg = fov_degrees(current);
    let cur_idx = stops.iter().position(|s| s == current).unwrap_or(0);
    #[allow(
        clippy::cast_precision_loss,
        reason = "discrete FOV stop count fits well within f32 mantissa"
    )]
    let max_idx = stops.len().saturating_sub(1) as f32;
    #[allow(
        clippy::cast_precision_loss,
        reason = "discrete FOV stop index fits well within f32 mantissa"
    )]
    let cur_idx_f = cur_idx as f32;

    let side_by_side = card_inner_w >= 720.0;
    let controls_w = if side_by_side {
        (card_inner_w - preview_w - 20.0).max(220.0)
    } else {
        preview_w
    };

    let slider = el().key("fov-slider-box").child(
        Slider::new("fov-slider", cur_idx_f)
            .range(0.0..=max_idx.max(1.0))
            .step(1.0)
            .width(controls_w)
            .hide_label()
            .label(i18n::field_of_view())
            .value_text(format!("{deg}\u{00b0} ({current})"))
            .on_change(move |s: &mut S, val, _| lens(s).set_fov_index(val))
            .build(kit),
    );

    let controls_hdr = row()
        .w(controls_w)
        .gap(8.0)
        .center_y()
        .child(
            text(i18n::field_of_view())
                .font(KICKER)
                .color(p.text_subtle),
        )
        .child(spacer())
        .child(
            RollingText::new("fov-deg-roll", format!("{deg}\u{00b0}"))
                .value(f64::from(deg))
                .font(METRIC)
                .color(p.text)
                .build(kit),
        )
        .child(
            text(format!("{} {current}", fov.cvar))
                .font(MICRO_MONO)
                .color(p.accent),
        );

    let controls_col = col()
        .w(controls_w)
        .gap(12.0)
        .child(controls_hdr)
        .child(slider)
        .child(fov_controls(stops, fov, current, controls_w, kit, lens))
        .child(
            text(i18n::complock_stage_hint())
                .font(type_::LABEL)
                .color(p.text_subtle)
                .w_full()
                .wrap(),
        );

    let viewport = fov_viewport(state, fov, current, preview_w, preview_h, p);
    let body = if side_by_side {
        row()
            .w_full()
            .gap(20.0)
            .center_y()
            .child(viewport)
            .child(controls_col)
    } else {
        col().w_full().gap(10.0).child(viewport).child(controls_col)
    };

    col()
        .w_full()
        .gap(12.0)
        .pt(6.0)
        .child(Divider::horizontal().build(kit))
        .child(body)
}

fn fov_viewport(
    state: &CompLockState,
    fov: &Fov,
    current: &str,
    preview_w: f32,
    preview_h: f32,
    p: &Palette,
) -> El {
    let deg = fov_degrees(current);
    let delta_deg = deg.saturating_sub(fov_degrees("0"));
    let src_at = fov.src_at.unwrap_or(2.6);
    let zoom = fov_zoom_scale(current, src_at);
    let stock_ratio = fov_stock_box_ratio(current);
    let inner_w = (preview_w - 2.0).max(160.0);
    let inner_h = (preview_h - 2.0).max(90.0);

    let mut inner_img = el()
        .key("fov-preview-img")
        .w(inner_w)
        .h(inner_h)
        .fill(p.sunken)
        .scale(zoom)
        .scale_motion(Curve::tween(0.18, Easing::EASE_OUT));

    if let Some(src) = fov.src.as_deref()
        && let Some(url) = site_url(src)
    {
        if let Some(px) = state.preview_pixels.get(&url) {
            inner_img = inner_img.pixels_fit(px, SurfaceFit::Fill);
        } else {
            state.preview_pool.request(&url);
        }
    }

    let mut inner = el().w(inner_w).h(inner_h).fill(p.sunken).child(inner_img);

    if current != "0" && stock_ratio < 0.995 {
        let box_w = inner_w * stock_ratio;
        let box_h = inner_h * stock_ratio;
        let left = (inner_w - box_w) * 0.5;
        let top = (inner_h - box_h) * 0.5;
        inner = inner.child(
            el().absolute(left, top)
                .size(box_w, box_h)
                .border(1.5, p.accent)
                .border_dash(6.0, 4.0)
                .child(
                    el().absolute(6.0, 6.0)
                        .px(6.0)
                        .py(2.0)
                        .radius(3.0)
                        .fill(p.sunken.alpha(0.86))
                        .child(text(i18n::stock_16_9()).font(MICRO_MONO).color(p.accent)),
                ),
        );
    }

    let telemetry = row()
        .absolute(10.0, (inner_h - 34.0).max(8.0))
        .max_w((inner_w - 20.0).max(120.0))
        .px(10.0)
        .py(4.0)
        .gap(8.0)
        .center_y()
        .radius(4.0)
        .fill(p.sunken.alpha(0.88))
        .border(1.0, p.border_strong)
        .child(text(format!("{deg}\u{00b0}")).font(METRIC).color(p.text))
        .child(
            text(i18n::over_stock_deg(delta_deg))
                .font(MICRO_MONO)
                .color(if delta_deg > 0 { p.ok } else { p.text_muted })
                .shrink()
                .truncate(),
        );
    inner = inner.child(telemetry);

    ui_kit::framed_media(radius::MD, 1.0, p.border_strong, p.sunken, inner)
        .key("fov-viewport")
        .w(preview_w)
        .h(preview_h)
}

fn fov_controls<S: 'static>(
    stops: &[String],
    fov: &Fov,
    current: &str,
    controls_w: f32,
    kit: &Kit,
    lens: fn(&mut S) -> &mut CompLockState,
) -> El {
    let last_val = stops.last().map_or("2.60", String::as_str);
    let presets = row()
        .gap(6.0)
        .center_y()
        .wrap()
        .child(fov_preset_btn(
            "fov-stock",
            i18n::stock_label(),
            "0",
            current,
            kit,
            lens,
        ))
        .child(fov_preset_btn(
            "fov-default",
            i18n::complock_preset(),
            &fov.default,
            current,
            kit,
            lens,
        ))
        .child(fov_preset_btn(
            "fov-widest",
            i18n::widest_preset(),
            last_val,
            current,
            kit,
            lens,
        ));
    let stepper = row()
        .gap(6.0)
        .center_y()
        .child(
            el().key("fov-minus").child(
                Button::new("-")
                    .variant(ButtonVariant::Neutral)
                    .control_size(ControlSize::Regular)
                    .on_press(move |s: &mut S| lens(s).step_fov(-1))
                    .build(kit),
            ),
        )
        .child(
            el().key("fov-plus").child(
                Button::new("+")
                    .variant(ButtonVariant::Neutral)
                    .control_size(ControlSize::Regular)
                    .on_press(move |s: &mut S| lens(s).step_fov(1))
                    .build(kit),
            ),
        );
    if controls_w < 320.0 {
        col().w(controls_w).gap(8.0).child(presets).child(stepper)
    } else {
        row()
            .w(controls_w)
            .gap(8.0)
            .center_y()
            .child(presets)
            .child(spacer())
            .child(stepper)
    }
}

fn fov_preset_btn<S: 'static>(
    key: &'static str,
    label: &'static str,
    target: &str,
    current: &str,
    kit: &Kit,
    lens: fn(&mut S) -> &mut CompLockState,
) -> El {
    let active = current == target;
    let val = target.to_owned();
    el().key(key).child(
        Button::new(label)
            .variant(if active {
                ButtonVariant::Submit
            } else {
                ButtonVariant::Neutral
            })
            .control_size(ControlSize::Regular)
            .on_press(move |s: &mut S| lens(s).set_fov(&val))
            .build(kit),
    )
}

fn summary_actions<S: 'static>(
    state: &CompLockState,
    perf: &PerfState,
    game_running: bool,
    p: &Palette,
    kit: &Kit,
    hooks: super::Hooks<S>,
    perf_hooks: performance::Hooks<S>,
) -> El {
    let lens = hooks.write;
    let pw = perf_hooks.write;
    let pack_stage = Arc::clone(&state.pack);
    let fov_stage = state.fov_value.clone();
    let applying = perf.apply_phase.is_applying();
    let has_any_complock = !perf.installed_packs.is_empty()
        || perf.builder_hpbars.is_some()
        || perf.builder_hitsound
        || perf.complock_disk.is_active()
        || perf.has_gameinfo_backup;

    let mut actions = row().gap(8.0).center_y().wrap();
    if perf.complock_disk.is_outdated() {
        actions = actions.child(ui_kit::pill(
            i18n::installed_badge_update_available(),
            p.warn_soft,
            p.warn.alpha(0.45),
            p.warn,
        ));
    }

    actions = actions.child(
        el().key("complock-stage-all").child(
            Button::new(if perf.complock_disk.is_active() {
                i18n::complock_restage_gameinfo()
            } else {
                i18n::complock_stage_gameinfo_profile()
            })
            .variant(ButtonVariant::Submit)
            .control_size(ControlSize::Regular)
            .on_press(move |s: &mut S| pw(s).stage_complock_profile(&pack_stage, &fov_stage))
            .build(kit),
        ),
    );

    if perf.has_gameinfo_backup {
        let mut undo_btn = Button::new(i18n::complock_undo_gameinfo())
            .variant(ButtonVariant::Outline)
            .control_size(ControlSize::Regular)
            .on_press(move |s: &mut S| performance::restore_gameinfo(s, perf_hooks));
        if game_running || applying {
            undo_btn = undo_btn.state(rune_kit::State::Disabled);
        }
        actions = actions.child(
            el().key("complock-undo-gameinfo")
                .child(undo_btn.build(kit)),
        );
    }

    if has_any_complock {
        if perf.remove_complock_confirm {
            let mut confirm_btn = Button::new(i18n::complock_confirm_remove())
                .variant(ButtonVariant::Danger)
                .control_size(ControlSize::Regular)
                .on_press(move |s: &mut S| performance::remove_all_complock(s, perf_hooks));
            if game_running || applying {
                confirm_btn = confirm_btn.state(rune_kit::State::Disabled);
            }
            actions = actions
                .child(
                    el().key("complock-remove-confirm")
                        .child(confirm_btn.build(kit)),
                )
                .child(
                    Button::new(i18n::cancel())
                        .variant(ButtonVariant::Ghost)
                        .control_size(ControlSize::Regular)
                        .on_press(move |s: &mut S| pw(s).remove_complock_confirm = false)
                        .build(kit),
                );
        } else {
            let mut rm_btn = Button::new(i18n::complock_remove_all())
                .variant(ButtonVariant::Danger)
                .control_size(ControlSize::Regular)
                .on_press(move |s: &mut S| pw(s).remove_complock_confirm = true);
            if game_running || applying {
                rm_btn = rm_btn.state(rune_kit::State::Disabled);
            }
            actions = actions.child(el().key("complock-remove-all").child(rm_btn.build(kit)));
        }
    }

    actions.child(
        el().key("complock-reset").child(
            Button::new(i18n::reset_defaults())
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Regular)
                .on_press(move |s: &mut S| {
                    let c = lens(s);
                    c.reset_defaults();
                    c.mark_hud_user_overridden();
                    (hooks.save_ui_prefs)(s);
                })
                .build(kit),
        ),
    )
}

fn manifest_drawer(manifest: &[ManifestEntry], p: &Palette, kit: &Kit) -> El {
    let mut grid = col().w_full().gap(6.0);
    for pair in manifest.chunks(2) {
        let mut r = row().w_full().gap(20.0);
        for item in pair {
            r = r.child(
                row()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(8.0)
                    .center_y()
                    .child(
                        text(item.title.clone())
                            .font(type_::LABEL)
                            .color(p.text)
                            .grow(1.0)
                            .min_w(0.0)
                            .shrink()
                            .truncate(),
                    )
                    .child(
                        text(item.detail.clone())
                            .font(MICRO_MONO)
                            .color(p.text_muted),
                    ),
            );
        }
        if pair.len() == 1 {
            r = r.child(el().grow(1.0).min_w(0.0));
        }
        grid = grid.child(r);
    }

    col()
        .key("complock-manifest-drawer")
        .w_full()
        .gap(10.0)
        .pt(4.0)
        .child(Divider::horizontal().build(kit))
        .child(grid)
}

fn fps_summary_cluster(avg_gain: f64, low_gain: f64, p: &Palette, kit: &Kit) -> El {
    col()
        .gap(2.0)
        .child(
            text(i18n::estimated_fps_gain())
                .font(KICKER)
                .color(p.text_subtle),
        )
        .child(
            row()
                .gap(12.0)
                .center_y()
                .child(
                    row()
                        .gap(5.0)
                        .center_y()
                        .child(
                            RollingText::new("receipt-avg", format_signed_pct(avg_gain))
                                .value(avg_gain * 100.0)
                                .font(SUMMARY_METRIC)
                                .color(p.ok)
                                .build(kit),
                        )
                        .child(
                            text(i18n::avg_metric())
                                .font(MICRO_MONO)
                                .color(p.text_muted),
                        ),
                )
                .child(
                    row()
                        .gap(5.0)
                        .center_y()
                        .child(
                            RollingText::new("receipt-low", format_signed_pct(low_gain))
                                .value(low_gain * 100.0)
                                .font(SUMMARY_METRIC)
                                .color(p.ok)
                                .build(kit),
                        )
                        .child(
                            text(i18n::low_metric())
                                .font(MICRO_MONO)
                                .color(p.text_muted),
                        ),
                ),
        )
}

pub(super) fn pack_summary_bar<S: 'static>(
    state: &CompLockState,
    perf: &PerfState,
    game_running: bool,
    p: &Palette,
    kit: &Kit,
    hooks: super::Hooks<S>,
    perf_hooks: performance::Hooks<S>,
) -> El {
    let lens = hooks.write;
    let (avg_gain, low_gain) = state.cached_fps_gain();
    let manifest = state.cached_manifest();
    let total_bytes = state.cached_total_bytes();
    let deg = fov_degrees(&state.fov_value);

    let fps_cluster = fps_summary_cluster(avg_gain, low_gain, p, kit);

    let chevron = if state.manifest_open {
        &icons::CHEVRON_DOWN
    } else {
        &icons::CHEVRON_RIGHT
    };
    let stats_line = format!(
        "{deg}\u{00b0} FOV \u{00b7} {} \u{00b7} {}",
        i18n::active_options_count(state.enabled.len()),
        fmt_size(Some(total_bytes))
    );
    let pack_meta_cluster = col()
        .gap(4.0)
        .child(text(stats_line).font(type_::LABEL).color(p.text_muted))
        .child(
            row()
                .key("complock-manifest-toggle")
                .role("button")
                .label(i18n::complock_pack_contents_count(manifest.len()))
                .px(6.0)
                .py(2.0)
                .ml(-6.0)
                .radius(4.0)
                .gap(5.0)
                .center_y()
                .hover_fill(p.accent_soft)
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut S| lens(s).toggle_manifest_open())
                .child(icon(chevron, 12.0).color(p.accent))
                .child(
                    text(i18n::complock_pack_contents_count(manifest.len()))
                        .font(type_::LABEL)
                        .color(p.accent),
                ),
        );

    let left = row()
        .gap(16.0)
        .center_y()
        .wrap()
        .child(fps_cluster)
        .child(el().w(1.0).h(30.0).fill(p.border))
        .child(pack_meta_cluster);

    let actions = summary_actions(state, perf, game_running, p, kit, hooks, perf_hooks);

    let top_row = row()
        .w_full()
        .gap(14.0)
        .center_y()
        .wrap()
        .child(left)
        .child(spacer())
        .child(actions);

    let mut card = col()
        .key("complock-receipt")
        .w_full()
        .px(16.0)
        .py(12.0)
        .gap(10.0)
        .radius(radius::MD)
        .continuous_corners()
        .fill(p.surface)
        .border(1.0, p.border)
        .child(top_row);

    if state.manifest_open && !manifest.is_empty() {
        card = card.child(manifest_drawer(manifest, p, kit));
    }

    card
}
