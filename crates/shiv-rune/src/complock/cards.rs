//! CompLock cards: pack options, HUD damage numbers, gameinfo, preview drawer, and before/after compare.

use std::sync::Arc;

use anomaly_rune_ui::{Button as UiButton, ButtonSize, ButtonTone, Segmented};
use rune::tok::{radius, type_};
use rune::{Cursor, El, Link, LinkPaint, Span, SurfaceFit, col, el, icon, rich, row, spacer, text};
use rune_kit::{Collapsible, Divider, Kit, Switch};
use shiv_app::runtime::{open_system_link, spawn_open_link};
use shiv_core::complock::{
    Choice, DISCORD_URL, GameinfoCard, HOPPCX_URL, Hud, JCSTANI_URL, KOFI_URL, PackLoad,
    PackOption, SITE_URL, site_url,
};

use super::fov_receipt::fov_studio;
use super::preview::{choice_tile, hpbars_action_bar, option_preview_drawer};
use super::{
    CARD_TITLE, CompLockLayout, CompLockSection, CompLockState, Hooks, KICKER, METRIC, MICRO_MONO,
    PAGE_TITLE,
};
use crate::i18n;
use crate::icons;
use crate::performance::{self, PerfState};
use crate::theme::{Palette, paint_from_palette};
use crate::ui_kit;

pub(super) fn section_bar<S: 'static>(
    active_section: CompLockSection,
    feed_w: f32,
    p: &Palette,
    _kit: &Kit,
    lens: fn(&mut S) -> &mut CompLockState,
) -> El {
    let paint = paint_from_palette(p);
    if feed_w < 540.0 {
        let mut bar = row().key("complock-sections").w_full().gap(6.0).flex_wrap();
        for (i, &sec) in CompLockSection::ALL.iter().enumerate() {
            let active = sec == active_section;
            bar = bar.child(
                el().key(format!("cl-sec-tab-{i}"))
                    .h(28.0)
                    .px(10.0)
                    .center()
                    .cursor(Cursor::Pointer)
                    .radius(radius::SM)
                    .fill(if active { p.accent_soft } else { p.pill })
                    .border(
                        1.0,
                        if active {
                            p.accent.alpha(0.55)
                        } else {
                            p.border
                        },
                    )
                    .hover_fill(if active {
                        p.accent.alpha(0.22)
                    } else {
                        p.pill_hover
                    })
                    .child(text(sec.label()).font(type_::LABEL).color(if active {
                        p.accent
                    } else {
                        p.text_muted
                    }))
                    .on_press(move |s: &mut S| {
                        let c = lens(s);
                        c.section = sec;
                        c.sync_damage_anim();
                    }),
            );
        }
        return bar;
    }

    let labels: Vec<&'static str> = CompLockSection::ALL
        .into_iter()
        .map(CompLockSection::label)
        .collect();
    let idx = CompLockSection::ALL
        .iter()
        .position(|&sec| sec == active_section)
        .unwrap_or(0);
    Segmented::new("complock-sections", &labels, Some(idx))
        .fit()
        .on_pick(move |s: &mut S, i, _| {
            if let Some(&sec) = CompLockSection::ALL.get(i) {
                let c = lens(s);
                c.section = sec;
                c.sync_damage_anim();
            }
        })
        .build(paint)
}

pub(super) fn build_complock_intro() -> (String, Vec<(std::ops::Range<usize>, &'static str)>) {
    let sponsor = i18n::complock_sponsor_link();
    let mut sentence = String::new();
    let mut links = Vec::with_capacity(5);
    for part in rune_i18n::parts(i18n::complock_intro_template()) {
        match part {
            rune_i18n::Part::Text(literal) => sentence.push_str(literal),
            rune_i18n::Part::Arg(name) => {
                let target = match name {
                    "hoppcx" => Some(("HoppCX", HOPPCX_URL)),
                    "jcstani" => Some(("jcStani", JCSTANI_URL)),
                    "site" => Some(("deadlockconfig.com", SITE_URL)),
                    "discord" => Some(("Discord", DISCORD_URL)),
                    "sponsor" => Some((sponsor, KOFI_URL)),
                    _ => None,
                };
                if let Some((label, url)) = target {
                    let start = sentence.len();
                    sentence.push_str(label);
                    links.push((start..sentence.len(), url));
                }
            }
        }
    }
    (sentence, links)
}

pub(super) fn complock_header<S: 'static>(
    state: &CompLockState,
    p: &Palette,
    _kit: &Kit,
    hooks: Hooks<S>,
) -> El {
    let paint = paint_from_palette(p);
    let pack = &state.pack;
    let mut top = row().w_full().gap(12.0).center_y().flex_wrap().child(
        el().grow(1.0)
            .min_w(0.0)
            .child(text(i18n::complock_title()).font(PAGE_TITLE).color(p.text)),
    );
    if !pack.game().is_empty() {
        top = top.child(
            el().h(28.0)
                .px(11.0)
                .center()
                .radius(radius::SM)
                .fill(p.pill)
                .border(1.0, p.border)
                .child(
                    text(i18n::build_pill(pack.game(), pack.fetched()))
                        .font(MICRO_MONO)
                        .color(p.text_muted),
                ),
        );
    }
    let busy = state.pack_store.is_busy();
    let refresh_fn = hooks.refresh_pack;
    let refresh_btn = UiButton::new(if busy {
        i18n::updates_checking()
    } else {
        i18n::installed_check_updates()
    })
    .key("complock-refresh")
    .icon(&icons::REFRESH)
    .tone(ButtonTone::Neutral)
    .size(ButtonSize::Regular)
    .disabled(busy)
    .on_press(move |s: &mut S| refresh_fn(s))
    .build(paint);
    top = top.child(refresh_btn);

    let (intro_text, intro_links) = build_complock_intro();
    let spans: Vec<Span> = intro_links
        .iter()
        .map(|(range, _)| {
            Span::new(range.start, range.end)
                .color(p.accent)
                .weight(550.0)
        })
        .collect();
    let hover = LinkPaint::new().color(p.accent).underline(p.accent);
    let mut intro = rich(intro_text, spans)
        .key("complock-intro")
        .font(type_::BODY)
        .color(p.text_muted)
        .w_full()
        .wrap()
        .on_link(|_: &mut S, url, _| {
            spawn_open_link(
                "shiv-rune-link",
                url.to_owned(),
                Arc::new(open_system_link),
                |_| {},
            );
        });
    for (range, url) in intro_links {
        intro = intro.link(Link::new(range, url).href(url).hover(hover));
    }

    col().w_full().gap(5.0).child(top).child(intro)
}

#[allow(
    clippy::too_many_arguments,
    reason = "card builder passes studio state, perf state, theme, kit, and action hooks"
)]
pub(super) fn option_group<S: 'static>(
    state: &CompLockState,
    perf: &PerfState,
    pack: &Arc<PackLoad>,
    grp: &shiv_core::complock::Group,
    group_opts: &[&PackOption],
    game_running: bool,
    layout: CompLockLayout,
    p: &Palette,
    kit: &Kit,
    hooks: Hooks<S>,
    perf_hooks: performance::Hooks<S>,
) -> El {
    let lens = hooks.write;
    let group_id = grp.id.clone();
    let open = !state.collapsed_groups.contains(&group_id);
    let active_in_group = group_opts
        .iter()
        .filter(|o| state.enabled.contains(&o.id))
        .count();
    let title = i18n::group_title(&grp.id, &grp.title).into_owned();

    let cards = if open {
        let desc = i18n::group_desc(&grp.id, &grp.text).into_owned();
        let mut group_card = col()
            .w_full()
            .radius(radius::MD)
            .continuous_corners()
            .fill(p.surface)
            .border(1.0, p.border);
        for (idx, opt) in group_opts.iter().enumerate() {
            if idx > 0 {
                group_card = group_card.child(
                    row()
                        .w_full()
                        .px(16.0)
                        .child(Divider::horizontal().build(kit)),
                );
            }
            group_card = group_card.child(option_card(
                state,
                perf,
                Arc::clone(pack),
                opt,
                game_running,
                layout,
                p,
                kit,
                hooks,
                perf_hooks,
            ));
        }
        col()
            .w_full()
            .gap(10.0)
            .pt(6.0)
            .child(
                text(desc)
                    .font(type_::LABEL)
                    .color(p.text_muted)
                    .w_full()
                    .wrap(),
            )
            .child(group_card)
    } else {
        el()
    };

    el().key(format!("group-{}", grp.id))
        .w_full()
        .pt(4.0)
        .child(
            Collapsible::new(title, open)
                .arrow_always()
                .arrow_end()
                .trailing(
                    text(format!("{active_in_group}/{}", group_opts.len()))
                        .font(MICRO_MONO)
                        .color(if active_in_group > 0 {
                            p.accent
                        } else {
                            p.text_subtle
                        }),
                )
                .child(cards)
                .on_toggle(move |s: &mut S| {
                    lens(s).toggle_group_collapsed(&group_id);
                    (hooks.save_ui_prefs)(s);
                })
                .build(kit),
        )
}

pub(super) fn gameinfo_card<S: 'static>(
    state: &CompLockState,
    gi: &GameinfoCard,
    layout: CompLockLayout,
    p: &Palette,
    kit: &Kit,
    lens: fn(&mut S) -> &mut CompLockState,
) -> El {
    let hdr = card_header_row(
        &gi.title,
        gi.text.as_deref(),
        gi.avg.as_deref(),
        gi.low.as_deref(),
        None,
        p,
    );

    let mut card = col()
        .key("card-gameinfo")
        .w_full()
        .padding(18.0)
        .gap(12.0)
        .radius(radius::MD)
        .continuous_corners()
        .fill(p.surface)
        .border(1.0, p.border)
        .child(hdr);

    if let Some(fov) = &gi.fov {
        card = card.child(fov_studio(
            state,
            fov,
            layout.card_inner_w,
            layout.fov_preview_w,
            layout.fov_preview_h,
            p,
            kit,
            lens,
        ));
    }

    card
}

fn hud_choices_grid<S: 'static>(
    state: &CompLockState,
    hud: &Hud,
    card_inner_w: f32,
    p: &Palette,
    hooks: Hooks<S>,
) -> El {
    let lens = hooks.write;
    let mut choices_row = if card_inner_w < 460.0 {
        col().w_full().gap(8.0)
    } else {
        row().w_full().gap(10.0)
    };
    for (idx, choice) in hud.choices.iter().enumerate() {
        let active = state.hud_choice == idx;
        choices_row = choices_row.child(damage_choice_card(
            state,
            choice,
            active,
            p,
            move |s: &mut S| {
                lens(s).select_hud_choice(idx);
                (hooks.save_ui_prefs)(s);
            },
        ));
    }
    choices_row
}

fn hud_bottom_bar<S: 'static>(
    state: &CompLockState,
    hud: &Hud,
    p: &Palette,
    kit: &Kit,
    hooks: Hooks<S>,
) -> El {
    let lens = hooks.write;
    let extra_flags = state.active_hud_flags();
    let enhanced_el = hud_enhanced_row(state, hud, &extra_flags, p, kit, hooks);
    let shots_open = state.hud_gallery_open;
    let mut bar = row()
        .w_full()
        .gap(12.0)
        .center_y()
        .flex_wrap()
        .child(el().grow(1.0).min_w(220.0).child(enhanced_el));
    if !hud.shots.is_empty() {
        let chevron = if shots_open {
            &icons::CHEVRON_DOWN
        } else {
            &icons::CHEVRON_RIGHT
        };
        bar = bar.child(
            UiButton::new(if shots_open {
                i18n::hud_shots_hide()
            } else {
                i18n::hud_shots_show()
            })
            .key("hud-gallery-toggle")
            .tone(ButtonTone::Ghost)
            .size(ButtonSize::Regular)
            .icon(chevron)
            .on_press(move |s: &mut S| {
                let c = lens(s);
                c.hud_gallery_open = !c.hud_gallery_open;
                (hooks.save_ui_prefs)(s);
            })
            .build(paint_from_palette(p)),
        );
    }
    bar
}

#[allow(
    clippy::too_many_arguments,
    reason = "card builder passes studio state, perf state, layout, theme, kit, and action hooks"
)]
pub(super) fn hud_card<S: 'static>(
    state: &CompLockState,
    perf: &PerfState,
    pack: Arc<PackLoad>,
    hud: &Hud,
    game_running: bool,
    layout: CompLockLayout,
    p: &Palette,
    kit: &Kit,
    hooks: Hooks<S>,
    perf_hooks: performance::Hooks<S>,
) -> El {
    let choices_row = hud_choices_grid(state, hud, layout.card_inner_w, p, hooks);

    let extra_flags = state.active_hud_flags();
    let hud_pak_action = state.selected_hud_pak().map_or_else(el, |pak| {
        let btn_title = if state.hud_enhanced {
            pak.title.as_str()
        } else {
            hud.title.as_str()
        };
        performance::pack_action_button(
            perf,
            "complock-hud",
            btn_title,
            pak,
            performance::PackSource::HudChoice {
                choice: state.hud_choice,
                enhanced: state.hud_enhanced,
                extra_flags,
            },
            &state.fov_value,
            pack,
            game_running,
            p,
            kit,
            perf_hooks,
        )
    });

    let header_actions = row().gap(8.0).center_y().child(hud_pak_action);
    let hud_hdr = card_header_row(
        &hud.title,
        hud.text.as_deref(),
        hud.avg.as_deref(),
        hud.low.as_deref(),
        None,
        p,
    );
    let hud_header_block = if layout.card_inner_w < 520.0 {
        col()
            .w_full()
            .gap(10.0)
            .child(hud_hdr)
            .child(header_actions)
    } else {
        row()
            .w_full()
            .gap(12.0)
            .center_y()
            .child(el().grow(1.0).min_w(0.0).child(hud_hdr))
            .child(header_actions)
    };

    let mut card = col()
        .key("card-hud")
        .w_full()
        .padding(18.0)
        .gap(12.0)
        .radius(radius::MD)
        .continuous_corners()
        .fill(p.surface)
        .border(1.0, p.border)
        .child(hud_header_block)
        .child(
            text(i18n::damage_numbers())
                .font(KICKER)
                .color(p.text_subtle),
        )
        .child(choices_row)
        .child(Divider::horizontal().build(kit))
        .child(hud_bottom_bar(state, hud, p, kit, hooks));

    if state.hud_gallery_open && !hud.shots.is_empty() {
        card = card
            .child(Divider::horizontal().build(kit))
            .child(hud_shots_strip(state, hud, layout.card_inner_w, p));
    }

    card
}

fn hud_enhanced_row<S: 'static>(
    state: &CompLockState,
    hud: &Hud,
    extra_flags: &[String],
    p: &Palette,
    kit: &Kit,
    hooks: Hooks<S>,
) -> El {
    let lens = hooks.write;
    let active = state.hud_enhanced;
    let refs: Vec<&str> = extra_flags.iter().map(String::as_str).collect();
    let enhanced_info = state.pack.enhanced_hud().and_then(|enh| {
        enh.pak_for_flags(hud, state.hud_choice, &refs)?;
        Some((enh, enh.matches_upstream(hud, state.hud_choice, &refs)))
    });
    let available = enhanced_info.is_some();
    let mut toggle = Switch::new(active && available)
        .label(i18n::complock_hud_enhanced())
        .hide_label()
        .on_toggle(move |s: &mut S| {
            lens(s).toggle_hud_enhanced();
            (hooks.save_ui_prefs)(s);
        });
    if !available {
        toggle = toggle.state(rune_kit::State::Disabled);
    }

    let mut title_row = row().w_full().gap(8.0).center_y().flex_wrap().child(
        text(i18n::complock_hud_enhanced())
            .font(type_::LABEL)
            .color(if active && available {
                p.accent
            } else {
                p.text
            }),
    );
    if let Some((enh, matches_upstream)) = enhanced_info {
        for item in &enh.enhancements {
            title_row = title_row.child(status_chip(&item.title, active, p));
        }
        if !matches_upstream {
            title_row = title_row.child(ui_kit::pill(
                i18n::complock_hud_enhanced_syncing(),
                p.warn_soft,
                p.warn.alpha(0.4),
                p.warn,
            ));
        }
    } else {
        title_row = title_row.child(status_chip(
            i18n::complock_hud_enhanced_unavailable(),
            false,
            p,
        ));
    }

    row()
        .key("hud-enhanced-row")
        .w_full()
        .py(2.0)
        .gap(12.0)
        .center_y()
        .child(el().key("hud-enhanced-toggle").child(toggle.build(kit)))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .shrink()
                .gap(3.0)
                .child(title_row)
                .child(
                    text(i18n::complock_hud_enhanced_desc())
                        .font(type_::LABEL)
                        .color(p.text_muted)
                        .w_full()
                        .wrap(),
                ),
        )
}

fn damage_choice_card<S: 'static>(
    state: &CompLockState,
    choice: &Choice,
    active: bool,
    p: &Palette,
    on_pick: impl Fn(&mut S) + 'static,
) -> El {
    let mut poster_inner = el().w_full().h_full().fill(p.sunken);

    if let Some(anim_px) = state.damage_anim.pixels_for(&choice.id) {
        poster_inner = poster_inner.pixels_fit(anim_px, SurfaceFit::Fill);
    } else if let Some(poster) = choice.poster.as_deref()
        && let Some(url) = site_url(poster)
    {
        if let Some(px) = state.preview_pixels.get(&url) {
            poster_inner = poster_inner.pixels_fit(px, SurfaceFit::Fill);
        } else {
            state.preview_pool.request(&url);
        }
    }
    let poster_box = el()
        .w_full()
        .h(98.0)
        .radius(radius::SM)
        .clip_rounded(radius::SM)
        .fill(p.sunken)
        .child(poster_inner);

    let gain = match (choice.avg.as_deref(), choice.low.as_deref()) {
        (Some(a), Some(l)) => Some(format!(
            "{a} {}  /  {l} {}",
            i18n::avg_metric(),
            i18n::low_metric()
        )),
        (Some(a), None) => Some(format!("{a} {}", i18n::avg_metric())),
        _ => None,
    };

    let mut title_row = row().w_full().gap(6.0).center_y().child(
        text(choice.title.clone())
            .font(type_::LABEL)
            .color(if active { p.accent } else { p.text })
            .grow(1.0)
            .min_w(0.0)
            .shrink()
            .truncate(),
    );
    if let Some(raw_clip) = choice.clip_mp4.as_deref().or(choice.clip_webm.as_deref())
        && let Some(clip_url) = site_url(raw_clip)
    {
        title_row = title_row.child(
            el().key(format!("dmg-clip-{}", choice.id))
                .size(22.0, 22.0)
                .center()
                .cursor(rune::Cursor::Pointer)
                .radius(4.0)
                .fill(p.pill)
                .border(1.0, p.border)
                .hover_fill(p.pill_hover)
                .label(i18n::complock_damage_preview_watch_clip())
                .help(i18n::complock_damage_preview_watch_clip())
                .child(icon(&icons::EXTERNAL, 11.0).color(p.text_muted))
                .on_press(move |_: &mut S| {
                    spawn_open_link(
                        "shiv-rune-clip",
                        clip_url.clone(),
                        Arc::new(open_system_link),
                        |_| {},
                    );
                }),
        );
    }

    let mut card = col()
        .key(format!("dmg-card-{}", choice.id))
        .grow(1.0)
        .min_w(0.0)
        .padding(10.0)
        .gap(8.0)
        .cursor(rune::Cursor::Pointer)
        .radius(radius::SM)
        .fill(if active { p.accent_soft } else { p.sunken })
        .border(1.0, if active { p.accent } else { p.border })
        .hover_fill(if active {
            p.accent_soft
        } else {
            p.surface_raised
        })
        .child(poster_box)
        .child(title_row);

    if let Some(g) = gain {
        card = card.child(text(g).font(MICRO_MONO).color(p.ok));
    }

    card.on_press(on_pick)
}

fn hud_shots_strip(state: &CompLockState, hud: &Hud, card_inner_w: f32, p: &Palette) -> El {
    let cols = if card_inner_w < 420.0 { 2 } else { 4 };
    let mut rows = col().w_full().gap(10.0);
    for chunk in hud.shots.chunks(cols) {
        let mut strip = row().w_full().gap(10.0);
        for shot in chunk {
            let mut img_inner = el().w_full().h_full().fill(p.sunken);
            if let Some(url) = site_url(&shot.src) {
                if let Some(px) = state.preview_pixels.get(&url) {
                    img_inner = img_inner.pixels_fit(px, SurfaceFit::Fit);
                } else {
                    state.preview_pool.request(&url);
                }
            }
            let img_box = ui_kit::framed_media(radius::SM, 1.0, p.border, p.sunken, img_inner)
                .w_full()
                .h(92.0);
            strip = strip.child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .shrink()
                    .gap(5.0)
                    .child(img_box)
                    .child(
                        text(shot.title.clone())
                            .font(type_::LABEL)
                            .color(p.text)
                            .w_full()
                            .truncate(),
                    )
                    .child(
                        text(shot.caption.clone())
                            .font(MICRO_MONO)
                            .color(p.text_muted)
                            .w_full()
                            .wrap(),
                    ),
            );
        }
        rows = rows.child(strip);
    }
    rows
}

fn option_choices_row<S: 'static>(
    state: &CompLockState,
    opt: &PackOption,
    enabled: bool,
    card_inner_w: f32,
    p: &Palette,
    lens: fn(&mut S) -> &mut CompLockState,
) -> El {
    let active_choice = state.option_choices.get(&opt.id).map(String::as_str);
    let mut choice_row = if card_inner_w < 460.0 {
        col().w_full().gap(8.0)
    } else {
        row().w_full().gap(10.0)
    };
    for c in &opt.choices {
        let selected = enabled && active_choice == Some(c.id.as_str());
        let oid = opt.id.clone();
        let cid = c.id.clone();
        choice_row = choice_row.child(choice_tile(
            format!("opt-choice-{}-{}", opt.id, c.id),
            c,
            selected,
            p,
            move |s: &mut S| lens(s).select_option_choice(&oid, &cid),
        ));
    }
    choice_row
}

fn option_card_info(
    opt: &PackOption,
    disk_status: performance::OptionDiskStatus,
    p: &Palette,
) -> El {
    let mut title_row = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .flex_wrap()
        .child(text(opt.title.clone()).font(CARD_TITLE).color(p.text));
    match disk_status {
        performance::OptionDiskStatus::InstalledEnabled => {
            title_row = title_row.child(status_chip(i18n::installed_label(), true, p));
        }
        performance::OptionDiskStatus::InstalledDisabled => {
            title_row = title_row.child(status_chip(i18n::disabled_label(), false, p));
        }
        performance::OptionDiskStatus::NotInstalled => {}
    }
    col()
        .grow(1.0)
        .min_w(0.0)
        .shrink()
        .gap(3.0)
        .child(title_row)
        .child(
            text(opt.text.clone().unwrap_or_default())
                .font(type_::BODY)
                .color(p.text_muted)
                .w_full()
                .wrap(),
        )
}

#[allow(
    clippy::too_many_arguments,
    reason = "card builder passes studio state, perf state, layout, theme, kit, and action hooks"
)]
fn option_card<S: 'static>(
    state: &CompLockState,
    perf: &PerfState,
    pack: Arc<PackLoad>,
    opt: &PackOption,
    game_running: bool,
    layout: CompLockLayout,
    p: &Palette,
    kit: &Kit,
    hooks: Hooks<S>,
    perf_hooks: performance::Hooks<S>,
) -> El {
    let lens = hooks.write;
    let disk_status = perf.option_disk_status(&opt.id);
    let enabled = state.enabled.contains(&opt.id);
    let toggling = perf.toggling_options.contains(&opt.id);
    let touches_disk = disk_status.is_installed() || !shiv_app::complock_calc::option_has_pak(opt);
    let has_preview = (opt.before.is_some() && opt.after.is_some()) || !opt.pics.is_empty();
    let preview_open = has_preview && !state.collapsed_previews.contains(&opt.id);
    let flags = OptionRowFlags {
        disk_status,
        enabled,
        has_preview,
        preview_open,
        switch_disabled: toggling || (game_running && touches_disk),
        game_running,
    };

    let mut row_root = col()
        .key(format!("opt-{}", opt.id))
        .w_full()
        .px(16.0)
        .py(14.0)
        .gap(10.0)
        .child(option_card_top(
            state,
            perf,
            pack,
            opt,
            flags,
            layout.card_inner_w,
            p,
            kit,
            hooks,
            perf_hooks,
        ));

    let indent = if layout.card_inner_w >= 520.0 {
        44.0
    } else {
        0.0
    };
    let mut details = col().w_full().pl(indent).gap(10.0);
    let mut has_details = false;

    if opt.id == "hpbars" {
        has_details = true;
        details = details.child(hpbars_action_bar(
            perf,
            &opt.title,
            game_running,
            p,
            kit,
            hooks,
        ));
    }

    if let Some(warn) = opt.warn.as_deref() {
        has_details = true;
        details = details.child(
            el().w_full()
                .px(10.0)
                .py(7.0)
                .radius(radius::SM)
                .fill(p.warn_soft)
                .border(1.0, p.warn.alpha(0.35))
                .child(
                    text(warn.to_owned())
                        .font(type_::LABEL)
                        .color(p.warn)
                        .w_full()
                        .wrap(),
                ),
        );
    }

    if !opt.choices.is_empty() {
        has_details = true;
        details = details.child(option_choices_row(
            state,
            opt,
            enabled,
            layout.card_inner_w - indent,
            p,
            lens,
        ));
    }

    if preview_open {
        has_details = true;
        details = details.child(option_preview_drawer(
            state,
            opt,
            layout.compare_w,
            layout.compare_h,
            p,
            kit,
            lens,
        ));
    }

    if has_details {
        row_root = row_root.child(details);
    }

    row_root
}

#[derive(Clone, Copy)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "per-row presentation, toggle lock, and game-running lock flags"
)]
struct OptionRowFlags {
    disk_status: performance::OptionDiskStatus,
    enabled: bool,
    has_preview: bool,
    preview_open: bool,
    switch_disabled: bool,
    game_running: bool,
}

fn option_preview_toggle<S: 'static>(
    opt: &PackOption,
    preview_open: bool,
    p: &Palette,
    hooks: Hooks<S>,
) -> El {
    let lens = hooks.write;
    let opt_id_prev = opt.id.clone();
    let split_default = opt.split.unwrap_or(50);
    let chevron = if preview_open {
        &icons::CHEVRON_DOWN
    } else {
        &icons::CHEVRON_RIGHT
    };
    UiButton::new(if preview_open {
        i18n::preview_hide()
    } else {
        i18n::preview_show()
    })
    .key(format!("opt-preview-btn-{}", opt.id))
    .tone(ButtonTone::Ghost)
    .size(ButtonSize::Small)
    .icon(chevron)
    .on_press(move |s: &mut S| {
        lens(s).toggle_preview(&opt_id_prev, split_default);
        (hooks.save_ui_prefs)(s);
    })
    .build(paint_from_palette(p))
}

#[allow(
    clippy::too_many_arguments,
    reason = "option row header builder passes studio state, perf state, width, theme, kit, and action hooks"
)]
fn option_card_top<S: 'static>(
    state: &CompLockState,
    perf: &PerfState,
    pack: Arc<PackLoad>,
    opt: &PackOption,
    flags: OptionRowFlags,
    card_inner_w: f32,
    p: &Palette,
    kit: &Kit,
    hooks: Hooks<S>,
    perf_hooks: performance::Hooks<S>,
) -> El {
    let opt_id = opt.id.clone();
    let toggle_fn = hooks.toggle_option;
    let mut sw = Switch::new(flags.enabled)
        .label(opt.title.clone())
        .hide_label()
        .on_toggle(move |s: &mut S| toggle_fn(s, opt_id.clone()));
    if flags.switch_disabled {
        sw = sw.state(rune_kit::State::Disabled);
    }
    let toggle = el()
        .key(format!("opt-toggle-{}", opt.id))
        .child(sw.build(kit));

    let active_choice = state.option_choices.get(&opt.id).map(String::as_str);
    let selected_pak = opt.pak.as_ref().or_else(|| {
        active_choice.and_then(|cid| {
            opt.choices
                .iter()
                .find(|c| c.id == cid)
                .and_then(|c| c.pak.as_ref())
        })
    });

    let info_col = option_card_info(opt, flags.disk_status, p);
    let preview_btn = flags
        .has_preview
        .then(|| option_preview_toggle(opt, flags.preview_open, p, hooks));

    let action_btn = selected_pak.map(|pak| {
        let source = performance::PackSource::Option {
            opt_id: opt.id.clone(),
            choice_id: opt
                .pak
                .is_none()
                .then(|| active_choice.map(ToOwned::to_owned))
                .flatten(),
        };
        performance::pack_action_button(
            perf,
            &format!("complock-{}", opt.id),
            &opt.title,
            pak,
            source,
            &state.fov_value,
            pack,
            flags.game_running,
            p,
            kit,
            perf_hooks,
        )
    });

    if card_inner_w < 540.0 {
        let mut right_row = row().w_full().gap(8.0).center_y().flex_wrap().pl(40.0);
        if let Some(pbtn) = preview_btn {
            right_row = right_row.child(pbtn);
        }
        if let Some(btn) = action_btn {
            right_row = right_row.child(btn);
        }
        right_row = right_row.child(spacer()).child(metrics_column(
            opt.avg.as_deref(),
            opt.low.as_deref(),
            p,
        ));
        col()
            .w_full()
            .gap(8.0)
            .child(
                row()
                    .w_full()
                    .gap(12.0)
                    .center_y()
                    .child(toggle)
                    .child(info_col),
            )
            .child(right_row)
    } else {
        let mut top = row()
            .w_full()
            .gap(12.0)
            .center_y()
            .child(toggle)
            .child(info_col)
            .child(metrics_column(opt.avg.as_deref(), opt.low.as_deref(), p));

        if let Some(pbtn) = preview_btn {
            top = top.child(pbtn);
        }
        if let Some(btn) = action_btn {
            top = top.child(btn);
        }

        top
    }
}

pub(super) fn card_header_row(
    title: &str,
    subtitle: Option<&str>,
    avg: Option<&str>,
    low: Option<&str>,
    badge: Option<&str>,
    p: &Palette,
) -> El {
    let mut title_row = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(text(title.to_owned()).font(CARD_TITLE).color(p.text));
    if let Some(b) = badge {
        title_row = title_row.child(status_chip(b, true, p));
    }

    let mut left = col()
        .grow(1.0)
        .min_w(0.0)
        .shrink()
        .gap(3.0)
        .child(title_row);
    if let Some(sub) = subtitle {
        left = left.child(
            text(sub.to_owned())
                .font(type_::BODY)
                .color(p.text_muted)
                .w_full()
                .wrap(),
        );
    }

    row()
        .w_full()
        .gap(12.0)
        .center_y()
        .child(left)
        .child(metrics_column(avg, low, p))
}

pub(super) fn status_chip(label: &str, active: bool, p: &Palette) -> El {
    el().px(7.0)
        .py(2.0)
        .radius(4.0)
        .fill(if active { p.ok_soft } else { p.pill })
        .border(1.0, if active { p.ok.alpha(0.45) } else { p.border })
        .child(text(label.to_owned()).font(MICRO_MONO).color(if active {
            p.ok
        } else {
            p.text_subtle
        }))
}

pub(super) fn metrics_column(avg: Option<&str>, low: Option<&str>, p: &Palette) -> El {
    let mut c = col().gap(2.0);
    if let Some(v) = avg {
        c = c.child(
            text(format!("{v} {}", i18n::avg_metric()))
                .font(METRIC)
                .color(metric_color(v, p)),
        );
    }
    if let Some(v) = low {
        c = c.child(
            text(format!("{v} {}", i18n::low_metric()))
                .font(MICRO_MONO)
                .color(metric_color(v, p)),
        );
    }
    c
}

fn metric_color(v: &str, p: &Palette) -> rune::Color {
    if v.starts_with('+') {
        p.ok
    } else if v.starts_with('\u{00b1}') {
        p.text_muted
    } else {
        p.danger
    }
}
