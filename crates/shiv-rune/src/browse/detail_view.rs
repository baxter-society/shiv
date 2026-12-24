//! Browse Mod Detail screen, 24-image gallery, metadata card, download picker, and registries modals.

use std::borrow::Cow;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use anomaly_rune_ui::{
    Button as UiButton, ButtonSize, ButtonTone, ModalPanel, ModalSheet, ModalWidth, ScrimBounds,
    Segmented,
};
use rune::tok::{TextStyle, radius, type_};
use rune::{
    Color, Cursor, El, ScrollPos, ScrollSpec, SurfaceFit, col, el, icon, row, spacer, text,
};
use rune_kit::{Checkbox, Kit, ScrollBar, Switch};
use shiv_api::ModDto;
use shiv_app::format::{fmt_count, fmt_size};
use shiv_app::runtime::{open_system_link, spawn_open_link};
use shiv_app::thumbs::thumb_url_cow;
use shiv_core::link::is_web_link;

use super::list_view::install_control;
use super::worker::{confirm_component_picker, download_and_install_files};
use super::{BrowseState, DETAIL_TITLE, DetailOrigin, Hooks, LocalDetailMeta, PickerInstallMode};
use crate::detail_tabs;
use crate::i18n;
use crate::icons;
use crate::settings::{self, SettingsUiState, SourcesHooks};
use crate::theme::{Palette, paint_from_palette};
use crate::ui_kit::{self, MICRO_MONO};

const DETAIL_METRIC_FIT: TextStyle = TextStyle::new(15.5, 700.0).mono();

fn format_detail_version(raw: &str) -> (Cow<'_, str>, Option<String>) {
    if raw.len() > 16
        && raw.as_bytes().get(4) == Some(&b'-')
        && raw.as_bytes().get(7) == Some(&b'-')
        && raw.as_bytes().get(10) == Some(&b'T')
    {
        return (Cow::Borrowed(&raw[..10]), Some(raw.to_owned()));
    }
    (Cow::Borrowed(raw), None)
}

pub(super) fn detail_view<S: 'static>(
    state: &BrowseState,
    game_running: bool,
    p: &Palette,
    kit: &Kit,
    hooks: Hooks<S>,
) -> El {
    let close_cb = hooks.close_detail;
    let back_label = if state.detail_origin == DetailOrigin::Installed {
        i18n::back_to_installed()
    } else {
        i18n::back_to_browse()
    };
    let paint = paint_from_palette(p);
    let back_btn = UiButton::new(back_label)
        .key("back")
        .tone(ButtonTone::Neutral)
        .size(ButtonSize::Regular)
        .icon(&icons::ARROW_LEFT)
        .on_press(move |s: &mut S| close_cb(s))
        .build(paint);

    if let Some(session) = state.detail.as_ref()
        && let Some(local_meta) = session.local_meta.as_ref()
    {
        return local_detail_view(
            state,
            &session.name,
            &session.gallery,
            session.gallery_idx,
            local_meta,
            back_btn,
            game_running,
            p,
            kit,
            hooks,
        );
    }

    let Some(id) = state.selected_id.as_deref() else {
        return el();
    };
    let Some(m) = state.find_mod(id) else {
        return col()
            .key("detail-root")
            .w_full()
            .h_full()
            .padding(22.0)
            .gap(14.0)
            .child(back_btn)
            .child(
                text(i18n::mod_not_found())
                    .font(type_::BODY)
                    .color(p.text_muted),
            );
    };

    let gallery_box = detail_gallery(state, m, p, hooks);
    let side_col = detail_meta_card(state, m, game_running, p, kit, hooks);
    let top_bar = detail_top_bar::<S>(state, m, back_btn, p, kit, hooks);

    col()
        .key("detail-root")
        .w_full()
        .h_full()
        .padding(22.0)
        .gap(14.0)
        .child(top_bar)
        .child(row().w_full().gap(16.0).child(gallery_box).child(side_col))
        .child(detail_tabs::tabs_panel(
            &state.detail_tabs,
            p,
            kit,
            hooks.read_tabs,
            hooks.write_tabs,
            hooks.handle_of,
        ))
}

#[allow(
    clippy::too_many_arguments,
    reason = "local/CompLock unified detail layout"
)]
fn local_detail_view<S: 'static>(
    state: &BrowseState,
    name: &str,
    gallery: &[String],
    gallery_idx: usize,
    meta: &LocalDetailMeta,
    back_btn: El,
    game_running: bool,
    p: &Palette,
    kit: &Kit,
    hooks: Hooks<S>,
) -> El {
    let mut top_bar = row().w_full().gap(10.0).center_y().child(back_btn).child(
        text(name.to_owned())
            .font(DETAIL_TITLE)
            .color(p.text)
            .grow(1.0)
            .min_w(0.0)
            .shrink()
            .truncate(),
    );
    if let Some(web_url) = meta
        .source_url
        .as_deref()
        .filter(|u| is_web_link(u))
        .map(ToOwned::to_owned)
    {
        let paint = paint_from_palette(p);
        top_bar = top_bar.child(
            UiButton::new(i18n::detail_open_source())
                .key("detail-web-link")
                .tone(ButtonTone::Neutral)
                .size(ButtonSize::Regular)
                .icon(&icons::EXTERNAL)
                .on_press(move |_: &mut S| {
                    spawn_open_link(
                        "shiv-rune-link",
                        web_url.clone(),
                        Arc::new(open_system_link),
                        |_| {},
                    );
                })
                .build(paint),
        );
    }

    let gallery_box = detail_gallery_for_urls(
        state,
        gallery,
        gallery_idx,
        None,
        false,
        meta.is_audio,
        p,
        hooks,
    );
    let side_col = local_detail_meta_card(meta, game_running, p, hooks);

    col()
        .key("detail-root")
        .w_full()
        .h_full()
        .padding(22.0)
        .gap(14.0)
        .child(top_bar)
        .child(row().w_full().gap(16.0).child(gallery_box).child(side_col))
        .child(detail_tabs::tabs_panel(
            &state.detail_tabs,
            p,
            kit,
            hooks.read_tabs,
            hooks.write_tabs,
            hooks.handle_of,
        ))
}

fn local_detail_pills<S: 'static>(
    meta: &LocalDetailMeta,
    game_running: bool,
    p: &Palette,
    hooks: Hooks<S>,
) -> El {
    let paint = paint_from_palette(p);
    let mut pills = row().w_full().gap(6.0).center_y();
    if meta.is_complock {
        pills = pills.child(ui_kit::pill(
            &meta.source_label,
            p.accent_soft,
            p.accent.alpha(0.45),
            p.accent,
        ));
    } else {
        pills = pills.child(ui_kit::pill(
            &meta.source_label,
            p.pill,
            p.border,
            p.text_muted,
        ));
    }
    if let Some(cat) = meta
        .category
        .as_deref()
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("CompLock"))
    {
        pills = pills.child(ui_kit::pill(cat, p.pill, p.border, p.text_muted));
    }
    pills = pills.child(spacer()).child(ui_kit::pill(
        i18n::installed_label(),
        p.ok_soft,
        p.ok.alpha(0.45),
        p.ok,
    ));

    if meta.has_update {
        let upd_id = meta.mod_id.clone();
        let upd_cb = hooks.update_mod;
        pills = pills.child(
            UiButton::new(i18n::update_label())
                .key("local-detail-update")
                .icon(&icons::DOWNLOAD)
                .tone(ButtonTone::Primary)
                .size(ButtonSize::Small)
                .disabled(game_running)
                .on_press(move |s: &mut S| upd_cb(s, upd_id.clone()))
                .build(paint),
        );
    } else if let Some(kind) = meta.builder_kind {
        let open_builder = hooks.open_builder;
        pills = pills.child(
            UiButton::new(i18n::installed_customize_builder())
                .key("local-detail-builder")
                .icon(&icons::COMPLOCK)
                .tone(ButtonTone::Neutral)
                .size(ButtonSize::Small)
                .on_press(move |s: &mut S| open_builder(s, kind))
                .build(paint),
        );
    } else if meta.is_complock {
        let open_complock = hooks.open_complock;
        pills = pills.child(
            UiButton::new(i18n::complock_open_studio())
                .key("local-detail-complock")
                .icon(&icons::COMPLOCK)
                .tone(ButtonTone::Neutral)
                .size(ButtonSize::Small)
                .on_press(move |s: &mut S| open_complock(s))
                .build(paint),
        );
    }
    pills
}

fn local_detail_meta_card<S: 'static>(
    meta: &LocalDetailMeta,
    game_running: bool,
    p: &Palette,
    hooks: Hooks<S>,
) -> El {
    let pills = local_detail_pills(meta, game_running, p, hooks);

    let author = meta
        .author
        .as_deref()
        .unwrap_or_else(|| i18n::unknown_author());
    let category = meta
        .category
        .as_deref()
        .unwrap_or_else(|| i18n::none_label());

    let mut card = col()
        .grow(1.0)
        .min_w(0.0)
        .shrink()
        .padding(16.0)
        .gap(8.0)
        .radius(radius::MD)
        .continuous_corners()
        .fill(p.surface)
        .border(1.0, p.border)
        .child(pills)
        .child(meta_pair(i18n::detail_author(), author, p))
        .child(meta_pair(i18n::detail_category(), category, p));

    if let Some(date) = meta.updated.as_deref().map(|s| s.get(..10).unwrap_or(s)) {
        card = card.child(meta_pair(i18n::detail_added(), date, p));
    }
    if let Some(ver) = meta.version.as_deref() {
        let (short_ver, full_tip) = format_detail_version(ver);
        card = card.child(meta_pair_with_help(
            i18n::browse_detail_version(),
            &short_ver,
            full_tip.as_deref(),
            p,
        ));
    }

    if meta.fps_avg.is_some() || meta.fps_low.is_some() {
        let avg_val = meta
            .fps_avg
            .clone()
            .unwrap_or_else(|| "\u{2014}".to_owned());
        let low_val = meta
            .fps_low
            .clone()
            .unwrap_or_else(|| "\u{2014}".to_owned());
        card = card.child(
            row()
                .w_full()
                .gap(10.0)
                .pt(4.0)
                .child(detail_metric_tile(
                    &icons::COMPLOCK,
                    avg_val,
                    i18n::detail_fps_avg(),
                    p.ok,
                    p,
                ))
                .child(detail_metric_tile(
                    &icons::GAMEINFO,
                    low_val,
                    i18n::detail_fps_low(),
                    p.accent,
                    p,
                )),
        );
    }

    card
}

fn detail_top_bar<S: 'static>(
    state: &BrowseState,
    m: &ModDto,
    back_btn: El,
    p: &Palette,
    kit: &Kit,
    hooks: Hooks<S>,
) -> El {
    let toggle_nsfw = hooks.toggle_nsfw;
    let nsfw_on = state.show_nsfw;

    let mut top_bar = row().w_full().gap(10.0).center_y().child(back_btn).child(
        text(m.name.clone())
            .font(DETAIL_TITLE)
            .color(p.text)
            .grow(1.0)
            .min_w(0.0)
            .shrink()
            .truncate(),
    );

    if m.is_nsfw {
        top_bar = top_bar
            .child(ui_kit::pill(
                i18n::nsfw_label(),
                p.danger_soft,
                p.danger.alpha(0.45),
                p.danger,
            ))
            .child(
                el().key("detail-nsfw-sw").child(
                    Switch::new(nsfw_on)
                        .label(i18n::show_nsfw_label())
                        .on_toggle(move |s: &mut S| toggle_nsfw(s, !nsfw_on))
                        .build(kit),
                ),
            );
    }

    let paint = paint_from_palette(p);
    if let Some((platform, don_url)) = m.donation_link() {
        let u = don_url.to_owned();
        top_bar = top_bar.child(
            UiButton::new(i18n::browse_detail_support_on(platform))
                .key("detail-donate")
                .tone(ButtonTone::Neutral)
                .size(ButtonSize::Regular)
                .on_press(move |_: &mut S| {
                    spawn_open_link(
                        "shiv-rune-donate",
                        u.clone(),
                        Arc::new(open_system_link),
                        |_| {},
                    );
                })
                .build(paint),
        );
    }

    if let Some(web_url) = m
        .remote_url
        .as_deref()
        .filter(|u| is_web_link(u))
        .map(ToOwned::to_owned)
    {
        top_bar = top_bar.child(
            UiButton::new(i18n::detail_open_source())
                .key("detail-web-link")
                .tone(ButtonTone::Neutral)
                .size(ButtonSize::Regular)
                .icon(&icons::EXTERNAL)
                .on_press(move |_: &mut S| {
                    spawn_open_link(
                        "shiv-rune-link",
                        web_url.clone(),
                        Arc::new(open_system_link),
                        |_| {},
                    );
                })
                .build(paint),
        );
    }

    top_bar
}

fn detail_gallery<S: 'static>(state: &BrowseState, m: &ModDto, p: &Palette, hooks: Hooks<S>) -> El {
    let obscure = m.is_nsfw && !state.show_nsfw;
    let (urls, active_idx) = state
        .detail
        .as_ref()
        .map_or((&[][..], 0), |d| (d.gallery.as_slice(), d.gallery_idx));
    let fallback_thumb = state.find_thumb_url(&m.id).or_else(|| thumb_url_cow(m));

    detail_gallery_for_urls(
        state,
        urls,
        active_idx,
        fallback_thumb.as_deref(),
        obscure,
        m.is_audio,
        p,
        hooks,
    )
}

#[allow(
    clippy::too_many_arguments,
    reason = "shared gallery builder for catalog and local/CompLock details"
)]
fn detail_gallery_for_urls<S: 'static>(
    state: &BrowseState,
    urls: &[String],
    active_idx: usize,
    fallback_thumb: Option<&str>,
    obscure: bool,
    is_audio: bool,
    p: &Palette,
    hooks: Hooks<S>,
) -> El {
    let write = hooks.write;
    let active_url = urls.get(active_idx).map(String::as_str).or(fallback_thumb);

    let mut inner_media = el().w_full().h_full().fill(p.sunken);
    let mut has_pixels = false;
    if let Some(url) = active_url {
        if let Some(px) = state.gallery_pixels.get_display(url, obscure) {
            inner_media = inner_media.pixels_fit(px, SurfaceFit::Fit);
            has_pixels = true;
        } else {
            state.gallery_thumbs.request_with_blur(url, obscure);
            if let Some(px) = state.thumb_pixels.get_display(url, obscure) {
                inner_media = inner_media.pixels_fit(px, SurfaceFit::Fit);
                has_pixels = true;
            }
        }
    }
    if !has_pixels && active_url.is_none() {
        let glyph = if is_audio {
            &icons::MUSIC
        } else {
            &icons::CUBE
        };
        inner_media = inner_media
            .center()
            .child(icon(glyph, 32.0).color(p.text_subtle));
    }

    if urls.len() > 1 {
        let prev = urls[(active_idx + urls.len() - 1) % urls.len()].as_str();
        let next = urls[(active_idx + 1) % urls.len()].as_str();
        if state.gallery_pixels.get_display(prev, obscure).is_none() {
            state.gallery_thumbs.request_with_blur(prev, obscure);
        }
        if state.gallery_pixels.get_display(next, obscure).is_none() {
            state.gallery_thumbs.request_with_blur(next, obscure);
        }
    }

    let main_img = ui_kit::framed_media(radius::MD, 1.0, p.border_strong, p.sunken, inner_media)
        .size(416.0, 234.0);

    let mut box_col = col().w(416.0).gap(8.0).child(main_img);
    if urls.len() > 1 {
        let paint = paint_from_palette(p);
        let nav = row()
            .w_full()
            .gap(8.0)
            .center_y()
            .child(
                UiButton::new(i18n::previous_label())
                    .tone(ButtonTone::Neutral)
                    .size(ButtonSize::Small)
                    .on_press(move |s: &mut S| write(s).step_gallery(-1))
                    .build(paint),
            )
            .child(spacer())
            .child(
                text(format!("{} / {}", active_idx + 1, urls.len()))
                    .font(MICRO_MONO)
                    .color(p.text_muted),
            )
            .child(spacer())
            .child(
                UiButton::new(i18n::next_label())
                    .tone(ButtonTone::Neutral)
                    .size(ButtonSize::Small)
                    .on_press(move |s: &mut S| write(s).step_gallery(1))
                    .build(paint),
            );
        let mut strip = row().w_full().gap(6.0);
        for (i, u) in urls.iter().take(6).enumerate() {
            let sel = i == active_idx;
            let bw = if sel { 2.0 } else { 1.0 };
            let bcol = if sel { p.accent } else { p.border };
            let mut tile_inner = el().w_full().h_full().fill(p.sunken);
            if let Some(px) = state
                .gallery_pixels
                .get_display(u, obscure)
                .or_else(|| state.thumb_pixels.get_display(u, obscure))
            {
                tile_inner = tile_inner.pixels_fit(px, SurfaceFit::Fill);
            } else {
                state.gallery_thumbs.request_with_blur(u, obscure);
            }
            let tile = ui_kit::framed_media(4.0, bw, bcol, p.sunken, tile_inner)
                .key(format!("gthumb-{i}"))
                .size(64.0, 36.0)
                .cursor(Cursor::Pointer);
            strip = strip.child(tile.on_press(move |s: &mut S| {
                if let Some(d) = &mut write(s).detail {
                    d.gallery_idx = i;
                }
            }));
        }
        box_col = box_col.child(nav).child(strip);
    }
    box_col
}

fn detail_author_row<S: 'static>(
    m: &ModDto,
    author: &str,
    p: &Palette,
    write: fn(&mut S) -> &mut BrowseState,
) -> El {
    let author_el = if let Some(a) = m.author.clone() {
        el().grow(1.0)
            .min_w(0.0)
            .shrink()
            .cursor(Cursor::Pointer)
            .child(
                text(a.clone())
                    .font(type_::BODY)
                    .color(p.accent)
                    .w_full()
                    .truncate(),
            )
            .on_press(move |s: &mut S| {
                let b = write(s);
                b.close_detail();
                b.author_filter = Some(a.clone());
                b.apply_filter();
            })
    } else {
        text(author.to_owned())
            .font(type_::BODY)
            .color(p.text)
            .grow(1.0)
            .min_w(0.0)
            .shrink()
            .truncate()
    };
    row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            text(i18n::detail_author())
                .font(MICRO_MONO)
                .color(p.text_subtle)
                .w(88.0),
        )
        .child(author_el)
}

fn detail_hero_head(
    state: &BrowseState,
    scope: &str,
    hero: &str,
    edge: f32,
    p: &Palette,
) -> Option<El> {
    let (px, url) = state.hero_icon_for_name(hero)?;
    if px.is_none() {
        state.hero_icons.request(url);
    }
    Some(crate::mod_cards::hero_head_box(
        format!("detail-hero-{scope}-{hero}"),
        edge,
        px,
        p,
    ))
}

fn detail_favorite_button<S: 'static>(
    is_fav: bool,
    mod_id: &str,
    p: &Palette,
    toggle_favorite: fn(&mut S, String),
) -> El {
    let fav_id = mod_id.to_owned();
    let star_icon = if is_fav {
        &icons::STAR_FILLED
    } else {
        &icons::STAR
    };
    el().key(format!("detail-fav-{mod_id}"))
        .size(30.0, 30.0)
        .center()
        .cursor(Cursor::Pointer)
        .radius(radius::SM)
        .fill(if is_fav { p.accent_soft } else { p.pill })
        .border(
            1.0,
            if is_fav {
                p.accent.alpha(0.55)
            } else {
                p.border
            },
        )
        .hover_fill(p.pill_hover)
        .label(i18n::browse_favorites())
        .help(i18n::browse_favorites())
        .child(icon(star_icon, 15.0).color(if is_fav { p.accent } else { p.text_muted }))
        .on_press(move |s: &mut S| toggle_favorite(s, fav_id.clone()))
}

fn detail_hero_row(state: &BrowseState, raw_hero: Option<&str>, label: &str, p: &Palette) -> El {
    let head = raw_hero
        .filter(|s| !s.is_empty())
        .and_then(|h| detail_hero_head(state, "row", h, 20.0, p));
    let mut val_row = row().grow(1.0).min_w(0.0).shrink().gap(6.0).center_y();
    if let Some(hd) = head {
        val_row = val_row.child(hd);
    }
    val_row = val_row.child(
        text(label.to_owned())
            .font(type_::BODY)
            .color(p.text)
            .grow(1.0)
            .min_w(0.0)
            .shrink()
            .truncate(),
    );
    row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            text(i18n::detail_hero())
                .font(MICRO_MONO)
                .color(p.text_subtle)
                .w(88.0),
        )
        .child(val_row)
}

fn detail_meta_pills<S: 'static>(
    state: &BrowseState,
    m: &ModDto,
    detected_hero: Option<&str>,
    game_running: bool,
    p: &Palette,
    kit: &Kit,
    hooks: Hooks<S>,
) -> El {
    let mut pills = row().w_full().gap(6.0).center_y();
    if m.is_wip_submission() {
        pills = pills.child(ui_kit::pill(
            i18n::browse_wip_badge(),
            p.warn_soft,
            p.warn.alpha(0.45),
            p.warn,
        ));
    }
    if let Some(cat) = m.category.as_deref().filter(|s| !s.is_empty()) {
        pills = pills.child(ui_kit::pill(cat, p.pill, p.border, p.text_muted));
    }
    if let Some(h) = detected_hero {
        let mut inner = row().gap(5.0).center_y();
        if let Some(hd) = detail_hero_head(state, "pill", h, 14.0, p) {
            inner = inner.child(hd);
        }
        inner = inner.child(text(h.to_owned()).font(MICRO_MONO).color(p.accent));
        pills = pills.child(
            el().px(8.0)
                .py(3.0)
                .radius(4.0)
                .fill(p.accent_soft)
                .border(1.0, p.accent.alpha(0.4))
                .child(inner),
        );
    }
    let is_fav = state.favorites.contains(&m.id);
    pills
        .child(spacer())
        .child(detail_favorite_button(
            is_fav,
            &m.id,
            p,
            hooks.toggle_favorite,
        ))
        .child(install_control(state, m, game_running, p, kit, hooks))
}

fn detail_meta_card<S: 'static>(
    state: &BrowseState,
    m: &ModDto,
    game_running: bool,
    p: &Palette,
    kit: &Kit,
    hooks: Hooks<S>,
) -> El {
    let write = hooks.write;
    let author = m
        .author
        .as_deref()
        .unwrap_or_else(|| i18n::unknown_author());
    let category = m.category.as_deref().unwrap_or_else(|| i18n::none_label());
    let detected_hero = m
        .hero
        .as_deref()
        .filter(|s| !s.is_empty())
        .or_else(|| state.find_row_meta(&m.id).and_then(|rm| rm.canonical_hero));
    let hero = detected_hero.unwrap_or_else(|| i18n::all_heroes());

    let pills = detail_meta_pills(state, m, detected_hero, game_running, p, kit, hooks);

    let mut card = col()
        .grow(1.0)
        .min_w(0.0)
        .shrink()
        .padding(16.0)
        .gap(8.0)
        .radius(radius::MD)
        .continuous_corners()
        .fill(p.surface)
        .border(1.0, p.border)
        .child(pills)
        .child(detail_author_row(m, author, p, write))
        .child(meta_pair(i18n::detail_category(), category, p))
        .child(detail_hero_row(state, detected_hero, hero, p));

    if let Some(date) = m
        .remote_added_at
        .as_deref()
        .map(|s| s.get(..10).unwrap_or(s))
    {
        card = card.child(meta_pair(i18n::detail_added(), date, p));
    }
    if let Some(ver) = m.version() {
        let (short_ver, full_tip) = format_detail_version(ver);
        card = card.child(meta_pair_with_help(
            i18n::browse_detail_version(),
            &short_ver,
            full_tip.as_deref(),
            p,
        ));
    }

    let hydrated_dl = state.detail.as_ref().and_then(|d| d.hydrated_downloads);
    let dl_count = hydrated_dl.unwrap_or(m.download_count);
    let dl_label = if m.is_wip_submission() && dl_count == 0 && hydrated_dl.is_none() {
        "\u{2014}".to_owned()
    } else {
        fmt_count(dl_count)
    };

    card.child(
        row()
            .w_full()
            .gap(10.0)
            .pt(4.0)
            .child(detail_metric_tile(
                &icons::DOWNLOAD,
                dl_label,
                i18n::downloads_label(),
                p.accent,
                p,
            ))
            .child(detail_metric_tile(
                &icons::HEART,
                fmt_count(m.likes),
                i18n::likes_label(),
                p.ok,
                p,
            )),
    )
}

fn detail_metric_tile(
    glyph: &'static rune::Icon,
    value: String,
    label: &str,
    tone: Color,
    p: &Palette,
) -> El {
    row()
        .grow(1.0)
        .min_w(0.0)
        .shrink()
        .gap(10.0)
        .center_y()
        .padding(12.0)
        .radius(radius::SM)
        .fill(p.sunken)
        .border(1.0, p.border)
        .child(icon(glyph, 16.0).color(tone))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .shrink()
                .gap(2.0)
                .child(
                    text(value.clone())
                        .font(DETAIL_METRIC_FIT)
                        .color(p.text)
                        .w_full()
                        .truncate()
                        .help(value),
                )
                .child(
                    text(label.to_owned())
                        .font(MICRO_MONO)
                        .color(p.text_subtle)
                        .w_full()
                        .truncate(),
                ),
        )
}

fn meta_pair(label: &str, value: &str, p: &Palette) -> El {
    meta_pair_with_help(label, value, None, p)
}

fn meta_pair_with_help(label: &str, value: &str, help_tip: Option<&str>, p: &Palette) -> El {
    let mut val_el = text(value.to_owned())
        .font(type_::BODY)
        .color(p.text)
        .grow(1.0)
        .min_w(0.0)
        .shrink()
        .truncate();
    if let Some(tip) = help_tip {
        val_el = val_el.help(tip.to_owned());
    }
    row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            text(label.to_owned())
                .font(MICRO_MONO)
                .color(p.text_subtle)
                .w(88.0),
        )
        .child(val_el)
}

fn picker_file_row<S: 'static>(
    picker: &super::DownloadPickerModal,
    idx: usize,
    p: &Palette,
    kit: &Kit,
    write: fn(&mut S) -> &mut BrowseState,
) -> El {
    let entry = &picker.entries[idx];
    let checked = picker.selected.contains(&idx);
    let already_here = picker.is_entry_installed(idx);
    let name = entry.file.name.clone();
    let mut file_row = row()
        .key(format!("dl-file-{idx}"))
        .w_full()
        .padding(10.0)
        .gap(10.0)
        .center_y()
        .cursor(Cursor::Pointer)
        .radius(radius::SM)
        .fill(if checked { p.accent_soft } else { p.sunken })
        .border(1.0, if checked { p.accent } else { p.border })
        .hover_fill(if checked {
            p.accent_soft
        } else {
            p.surface_raised
        })
        .on_press(move |s: &mut S| {
            if let Some(m) = write(s).download_picker_mut() {
                m.toggle(idx);
            }
        })
        .child(
            el().key(format!("dl-check-{idx}")).child(
                Checkbox::new(checked)
                    .on_toggle(move |s: &mut S| {
                        if let Some(m) = write(s).download_picker_mut() {
                            m.toggle(idx);
                        }
                    })
                    .build(kit),
            ),
        )
        .child(
            text(name.clone())
                .font(type_::LABEL)
                .color(p.text)
                .help(name)
                .grow(1.0)
                .min_w(0.0)
                .shrink()
                .truncate(),
        );
    if already_here {
        file_row = file_row.child(ui_kit::pill(
            i18n::installed_label(),
            p.ok_soft,
            p.ok.alpha(0.45),
            p.ok,
        ));
    }
    file_row.child(
        text(fmt_size(entry.file.size))
            .font(MICRO_MONO)
            .color(p.text_muted),
    )
}

fn picker_summary_bar<S: 'static>(
    picker: &super::DownloadPickerModal,
    p: &Palette,
    write: fn(&mut S) -> &mut BrowseState,
) -> El {
    let paint = paint_from_palette(p);
    let selected_count = picker.selected.len();
    let all_selected = !picker.entries.is_empty() && selected_count == picker.entries.len();
    let total_bytes = picker.selected_total_bytes();
    let summary_text = if selected_count == 0 {
        i18n::browse_picker_available(picker.entries.len())
    } else if total_bytes > 0 {
        format!(
            "{}  \u{b7}  {}",
            i18n::browse_picker_selected(selected_count),
            fmt_size(Some(total_bytes))
        )
    } else {
        i18n::browse_picker_selected(selected_count)
    };
    let toggle_all_label = if all_selected {
        i18n::clear()
    } else {
        i18n::browse_picker_select_all()
    };
    row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            text(summary_text)
                .font(MICRO_MONO)
                .color(p.text_muted)
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        )
        .child(
            UiButton::new(toggle_all_label)
                .key("download-picker-toggle-all")
                .tone(ButtonTone::Ghost)
                .size(ButtonSize::Small)
                .on_press(move |s: &mut S| {
                    if let Some(m) = write(s).download_picker_mut() {
                        if all_selected {
                            m.clear_selection();
                        } else {
                            m.select_all();
                        }
                    }
                })
                .build(paint),
        )
}

fn picker_mode_bar<S: 'static>(
    mode: PickerInstallMode,
    p: &Palette,
    write: fn(&mut S) -> &mut BrowseState,
) -> El {
    let paint = paint_from_palette(p);
    let mode_labels = [
        i18n::browse_picker_mode_add(),
        i18n::browse_picker_mode_replace(),
    ];
    let mode_idx = usize::from(mode == PickerInstallMode::Replace);
    Segmented::new("download-picker-mode", &mode_labels, Some(mode_idx))
        .fit()
        .on_pick(move |s: &mut S, i, _| {
            if let Some(m) = write(s).download_picker_mut() {
                m.mode = if i == 1 {
                    PickerInstallMode::Replace
                } else {
                    PickerInstallMode::Add
                };
            }
        })
        .build(paint)
}

/// Renders the multi-file `DownloadPicker` modal over the window if open.
pub(crate) fn download_picker_modal<S: 'static>(
    state: &BrowseState,
    p: &Palette,
    kit: &Kit,
    hooks: Hooks<S>,
) -> Option<El> {
    let picker = state.download_picker()?;
    let write = hooks.write;
    let mod_dto = state.find_mod(&picker.mod_id).cloned()?;

    let mut list = col().w_full().gap(8.0);
    for idx in 0..picker.entries.len() {
        list = list.child(picker_file_row(picker, idx, p, kit, write));
    }

    let scroll_y = Arc::clone(&picker.scroll_y_bits);
    let max_scroll = Arc::clone(&picker.max_scroll_bits);
    let list_viewport = col()
        .key("download-picker-scroll")
        .w_full()
        .shrink()
        .min_h(0.0)
        .max_h(360.0)
        .focusable(true)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .on_scroll_offset(move |pos: ScrollPos| {
            scroll_y.store(pos.offset[1].to_bits(), Ordering::Relaxed);
            max_scroll.store(pos.max[1].to_bits(), Ordering::Relaxed);
        })
        .child(list.pr(14.0))
        .scroll_bar_styled(ui_kit::scrollbar_style(p, kit));

    let selected_count = picker.selected.len();
    let install_label = if selected_count == 0 {
        i18n::install_label().to_owned()
    } else if picker.mode == PickerInstallMode::Add {
        i18n::browse_picker_add_count(selected_count)
    } else {
        i18n::browse_picker_install_count(selected_count)
    };
    let paint = paint_from_palette(p);
    let selected_entries = picker.selected_entries();
    let mode = picker.mode;
    let allowed_origins = picker.allowed_origins.clone();
    let install_btn = UiButton::new(install_label)
        .key("download-picker-install")
        .tone(ButtonTone::Primary)
        .size(ButtonSize::Regular)
        .disabled(selected_count == 0)
        .on_press(move |s: &mut S| {
            download_and_install_files(
                s,
                mod_dto.clone(),
                selected_entries.clone(),
                mode,
                allowed_origins.clone(),
                hooks,
            );
        })
        .build(paint);

    let mut panel = ModalPanel::new(
        "download-picker-panel",
        picker.mod_name.clone(),
        ModalWidth::Wide,
    )
    .description(i18n::browse_detail_choose_file());
    if picker.already_installed {
        panel = panel.body(picker_mode_bar(picker.mode, p, write));
    }
    let built = panel
        .body(picker_summary_bar(picker, p, write))
        .body(list_viewport)
        .button(
            UiButton::new(i18n::cancel())
                .tone(ButtonTone::Ghost)
                .size(ButtonSize::Regular)
                .on_press(move |s: &mut S| write(s).close_modal())
                .build(paint),
        )
        .button(install_btn)
        .build(paint);

    let mut layer = Vec::with_capacity(2);
    ModalSheet::new("download-picker-dlg", built)
        .bounds(ScrimBounds::Window)
        .on_close(move |s: &mut S| write(s).close_modal())
        .mount(paint, &mut layer);
    Some(
        el().key("download-picker-dlg")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .children(layer),
    )
}

fn component_group_section<S: 'static>(
    picker: &super::ComponentPickerModal,
    g_idx: usize,
    group: &shiv_api::ChoiceGroup,
    p: &Palette,
    kit: &Kit,
    write: fn(&mut S) -> &mut BrowseState,
) -> El {
    let mut group_col = col()
        .w_full()
        .gap(6.0)
        .child(text(&group.label).font(type_::LABEL).color(p.text));
    for cid in &group.component_ids {
        let Some(comp) = picker.plan.components.iter().find(|c| c.id == *cid) else {
            continue;
        };
        let checked = picker.selected.contains(cid);
        let cid_toggle = cid.clone();
        let cid_row = cid.clone();
        let item = row()
            .key(format!("comp-row-{g_idx}-{cid}"))
            .w_full()
            .padding(10.0)
            .gap(10.0)
            .center_y()
            .cursor(Cursor::Pointer)
            .radius(radius::SM)
            .fill(if checked { p.accent_soft } else { p.sunken })
            .border(1.0, if checked { p.accent } else { p.border })
            .hover_fill(if checked {
                p.accent_soft
            } else {
                p.surface_raised
            })
            .on_press(move |s: &mut S| {
                if let Some(m) = write(s).component_picker_mut() {
                    m.toggle(g_idx, &cid_row);
                }
            })
            .child(
                el().key(format!("comp-check-{g_idx}-{cid}")).child(
                    Checkbox::new(checked)
                        .on_toggle(move |s: &mut S| {
                            if let Some(m) = write(s).component_picker_mut() {
                                m.toggle(g_idx, &cid_toggle);
                            }
                        })
                        .build(kit),
                ),
            )
            .child(
                text(&comp.label)
                    .font(type_::LABEL)
                    .color(p.text)
                    .grow(1.0)
                    .min_w(0.0)
                    .shrink()
                    .truncate(),
            );
        group_col = group_col.child(item);
    }
    group_col
}

/// Renders the `ComponentPicker` modal for `dmm-source` `mode: "components"` releases.
pub(crate) fn component_picker_modal<S: 'static>(
    state: &BrowseState,
    p: &Palette,
    kit: &Kit,
    hooks: Hooks<S>,
) -> Option<El> {
    let picker = state.component_picker()?;
    let write = hooks.write;
    let paint = paint_from_palette(p);

    let mut list = col().w_full().gap(12.0);
    for (g_idx, group) in picker.plan.choice_groups.iter().enumerate() {
        list = list.child(component_group_section(picker, g_idx, group, p, kit, write));
    }

    let scroll_y = Arc::clone(&picker.scroll_y_bits);
    let max_scroll = Arc::clone(&picker.max_scroll_bits);
    let list_viewport = col()
        .key("component-picker-scroll")
        .w_full()
        .shrink()
        .min_h(0.0)
        .max_h(360.0)
        .focusable(true)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .on_scroll_offset(move |pos: ScrollPos| {
            scroll_y.store(pos.offset[1].to_bits(), Ordering::Relaxed);
            max_scroll.store(pos.max[1].to_bits(), Ordering::Relaxed);
        })
        .child(list.pr(14.0))
        .scroll_bar_styled(ui_kit::scrollbar_style(p, kit));

    let valid = picker.is_valid();
    let install_btn = UiButton::new(i18n::install_label())
        .key("component-picker-install")
        .tone(ButtonTone::Primary)
        .size(ButtonSize::Regular)
        .disabled(!valid)
        .on_press(move |s: &mut S| confirm_component_picker(s, hooks))
        .build(paint);

    let built = ModalPanel::new(
        "component-picker-panel",
        picker.mod_dto.name.clone(),
        ModalWidth::Wide,
    )
    .description(i18n::browse_detail_choose_file())
    .body(list_viewport)
    .button(
        UiButton::new(i18n::cancel())
            .tone(ButtonTone::Ghost)
            .size(ButtonSize::Regular)
            .on_press(move |s: &mut S| write(s).close_modal())
            .build(paint),
    )
    .button(install_btn)
    .build(paint);

    let mut layer = Vec::with_capacity(2);
    ModalSheet::new("component-picker-dlg", built)
        .bounds(ScrimBounds::Window)
        .on_close(move |s: &mut S| write(s).close_modal())
        .mount(paint, &mut layer);
    Some(
        el().key("component-picker-dlg")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .children(layer),
    )
}

/// Renders the Browse "Manage registries" modal dialog over the window when open.
pub(crate) fn registries_modal<S: 'static>(
    state: &BrowseState,
    ui: &SettingsUiState,
    p: &Palette,
    kit: &Kit,
    write: fn(&mut S) -> &mut BrowseState,
    sources_hooks: SourcesHooks<S>,
) -> Option<El> {
    if !state.is_registries_open() {
        return None;
    }
    let paint = paint_from_palette(p);

    let body = settings::registries_manager_body(
        ui,
        state.gamebanana_enabled,
        state.bundle.catalog_len,
        p,
        kit,
        sources_hooks,
    );

    let built = ModalPanel::new(
        "browse-registries-panel",
        i18n::browse_manage_registries(),
        ModalWidth::Wide,
    )
    .description(i18n::browse_detail_sources_kicker())
    .close_button(move |s: &mut S| write(s).close_modal())
    .body(
        col()
            .key("registries-modal-scroll")
            .w_full()
            .shrink()
            .min_h(0.0)
            .max_h(520.0)
            .scroll(ScrollSpec::default())
            .child(body.pr(12.0))
            .scroll_bar_styled(ui_kit::scrollbar_style(p, kit)),
    )
    .build(paint);

    let mut layer = Vec::with_capacity(2);
    ModalSheet::new("browse-registries-dlg", built)
        .bounds(ScrimBounds::Window)
        .on_close(move |s: &mut S| write(s).close_modal())
        .mount(paint, &mut layer);
    Some(
        el().key("browse-registries-dlg")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .children(layer),
    )
}
