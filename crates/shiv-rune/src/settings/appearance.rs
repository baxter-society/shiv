//! Settings Appearance and Navigation pages built on `anomaly-rune-ui`.

use anomaly_rune_ui::{Button, ButtonSize, ButtonTone, Picker, PickerOption, PickerStyle};
use rune::{El, row};
use shiv_core::settings::{NavLayout, StartupScreen};

use super::kit::{
    ChipTone, footnote, page, section, segmented, setting_row, state_chip, switch_row,
    theme_swatch_el,
};
use super::theme_picker::{self, PickerCallbacks, TRIGGER_KEY as THEME_ANCHOR};
use super::{HiddenSection, Hooks, ViewCtx};
use crate::i18n::{self, LangPref};
use crate::icons;
use crate::theme::{ColorMode, FontChoice, ThemeId, theme_swatch};

fn font_options(ctx: &ViewCtx<'_>) -> Vec<PickerOption> {
    let omarchy_font = ctx.sys_theme.omarchy.and_then(|o| o.font.as_deref());
    FontChoice::ALL
        .into_iter()
        .map(|choice| {
            let label = if choice == FontChoice::System
                && let Some(name) = omarchy_font
            {
                format!("{} ({name})", i18n::font_name(choice))
            } else {
                i18n::font_name(choice).to_owned()
            };
            PickerOption::new(choice.id(), label)
        })
        .collect()
}

fn lang_options() -> Vec<PickerOption> {
    let mut opts = vec![PickerOption::new("auto", i18n::lang_auto_label())];
    for loc in i18n::locales() {
        let suffix = loc.tag().to_ascii_uppercase();
        opts.push(PickerOption::new(
            loc.id(),
            format!("{} ({suffix})", loc.label()),
        ));
    }
    opts
}

fn lang_pref_id(pref: LangPref) -> &'static str {
    match pref {
        LangPref::Auto => "auto",
        LangPref::Fixed(id) => id,
    }
}

fn lang_pref_from_id(id: &str) -> LangPref {
    if id == "auto" {
        return LangPref::Auto;
    }
    i18n::locales()
        .iter()
        .find(|l| l.id() == id)
        .map_or(LangPref::Auto, |l| LangPref::Fixed(l.id()))
}

fn startup_screen_id(screen: StartupScreen) -> &'static str {
    match screen {
        StartupScreen::Browse => "browse",
        StartupScreen::Installed => "installed",
        StartupScreen::Crosshair => "crosshair",
        StartupScreen::Complock => "complock",
        StartupScreen::Performance => "performance",
        StartupScreen::Repair => "repair",
        StartupScreen::Profiles => "profiles",
        StartupScreen::Activity => "activity",
    }
}

fn startup_screen_from_id(id: &str) -> StartupScreen {
    match id {
        "installed" => StartupScreen::Installed,
        "crosshair" => StartupScreen::Crosshair,
        "complock" => StartupScreen::Complock,
        "performance" => StartupScreen::Performance,
        "repair" => StartupScreen::Repair,
        "profiles" => StartupScreen::Profiles,
        "activity" => StartupScreen::Activity,
        _ => StartupScreen::Browse,
    }
}

fn theme_control<S: 'static>(ctx: &ViewCtx<'_>, hooks: &Hooks<S>) -> El {
    let (p, paint) = (ctx.p, ctx.paint);
    let shown_theme = ctx
        .ui
        .theme_picker
        .preview_theme()
        .unwrap_or(ctx.prefs.theme);
    let active_swatch = theme_swatch(shown_theme, ctx.prefs.mode, &ctx.sys_theme);
    let mut ctrl = row().gap(8.0).center_y();
    if shown_theme == ThemeId::System
        && let Some(name) = ctx
            .sys_theme
            .omarchy
            .and_then(|o| o.name.as_deref())
            .filter(|n| !n.is_empty())
    {
        ctrl = ctrl.child(state_chip(
            "settings-omarchy-active",
            &i18n::settings_omarchy_active(name),
            ChipTone::Good,
            paint,
        ));
    }
    let toggle_cb = hooks.toggle_theme_picker;
    let trigger = Button::new(i18n::theme_name(shown_theme))
        .key(THEME_ANCHOR)
        .tone(ButtonTone::Neutral)
        .size(ButtonSize::Small)
        .on_press_tx(move |s: &mut S, tx| toggle_cb(s, tx))
        .build(paint);
    ctrl.child(theme_swatch_el(p, active_swatch)).child(trigger)
}

fn appearance_section<S: 'static>(
    ctx: &ViewCtx<'_>,
    hooks: &Hooks<S>,
    select_layer: &mut Vec<El>,
) -> El {
    let paint = ctx.paint;
    let mode_labels: Vec<&'static str> = ColorMode::ALL.into_iter().map(i18n::mode_name).collect();
    let mode_idx = ColorMode::ALL
        .iter()
        .position(|&m| m == ctx.prefs.mode)
        .unwrap_or(0);
    let on_mode = hooks.mode;
    let mode_control = segmented(
        "settings-modes",
        &mode_labels,
        Some(mode_idx),
        paint,
        move |s: &mut S, idx, tx| {
            if let Some(&m) = ColorMode::ALL.get(idx) {
                on_mode(s, m, tx);
            }
        },
    );

    let fonts = font_options(ctx);
    let on_font = hooks.font;
    let font_control = Picker::new(
        "settings-font-picker",
        &fonts,
        Some(ctx.prefs.font.id()),
        &ctx.ui.picker_font,
        hooks.picker_font,
    )
    .style(PickerStyle::Inline)
    .label(i18n::settings_label_font())
    .min_width(220.0)
    .on_choose(move |s: &mut S, id, tx| on_font(s, FontChoice::from_id(id), tx))
    .build(paint, select_layer);

    if let Some(pop) = theme_picker::popover(
        &ctx.ui.theme_picker,
        ctx.prefs.theme,
        ctx.prefs.mode,
        ctx.sys_theme,
        ctx.window_size,
        ctx.p,
        ctx.kit,
        PickerCallbacks {
            edit_query: hooks.theme_query_edit,
            query_changed: hooks.theme_query_changed,
            clear_query: hooks.theme_clear_query,
            hover_theme: hooks.theme_hover,
            commit_theme: hooks.theme_commit,
            close: hooks.close_theme_picker,
        },
    ) {
        select_layer.push(pop);
    }

    section(
        "settings-sec-appearance",
        i18n::settings_nav_appearance(),
        [
            setting_row(
                "settings-row-color-mode",
                None,
                i18n::settings_label_color_mode(),
                i18n::settings_label_color_mode_desc(),
                mode_control,
                paint,
            ),
            setting_row(
                "settings-row-theme",
                None,
                i18n::settings_label_theme(),
                i18n::theme_desc(ctx.prefs.theme),
                theme_control(ctx, hooks),
                paint,
            ),
            setting_row(
                "settings-row-font",
                None,
                i18n::settings_label_font(),
                i18n::settings_label_font_desc(),
                font_control,
                paint,
            ),
        ],
        [],
        paint,
    )
}

fn startup_language_section<S: 'static>(
    ctx: &ViewCtx<'_>,
    hooks: &Hooks<S>,
    select_layer: &mut Vec<El>,
) -> El {
    let (paint, app) = (ctx.paint, ctx.app);
    let langs = lang_options();
    let on_lang = hooks.lang;
    let lang_control = Picker::new(
        "settings-lang-picker",
        &langs,
        Some(lang_pref_id(ctx.prefs.lang)),
        &ctx.ui.picker_lang,
        hooks.picker_lang,
    )
    .style(PickerStyle::Inline)
    .label(i18n::settings_label_language())
    .min_width(228.0)
    .on_choose(move |s: &mut S, id, _| on_lang(s, lang_pref_from_id(id)))
    .build(paint, select_layer);

    let visible = app.visible_startup_screens();
    let effective = app.effective_startup_screen();
    let startup_opts: Vec<PickerOption> = visible
        .iter()
        .copied()
        .map(|scr| PickerOption::new(startup_screen_id(scr), startup_screen_label(scr)))
        .collect();
    let on_startup = hooks.startup_screen;
    let startup_control = Picker::new(
        "settings-startup-picker",
        &startup_opts,
        Some(startup_screen_id(effective)),
        &ctx.ui.picker_startup,
        hooks.picker_startup,
    )
    .style(PickerStyle::Inline)
    .label(i18n::settings_startup_screen())
    .min_width(208.0)
    .on_choose(move |s: &mut S, id, _| on_startup(s, startup_screen_from_id(id)))
    .build(paint, select_layer);

    let on_nsfw = hooks.show_nsfw_default;
    section(
        "settings-sec-startup",
        i18n::settings_label_startup_language(),
        [
            setting_row(
                "settings-row-language",
                None,
                i18n::settings_label_language(),
                i18n::settings_label_language_desc(),
                lang_control,
                paint,
            ),
            setting_row(
                "settings-row-startup",
                None,
                i18n::settings_startup_screen(),
                i18n::settings_startup_screen_desc(),
                startup_control,
                paint,
            ),
            switch_row(
                "settings-startup-nsfw",
                None,
                i18n::settings_startup_nsfw_default(),
                i18n::settings_startup_nsfw_desc(),
                app.show_nsfw_by_default,
                false,
                paint,
                move |s: &mut S, next| on_nsfw(s, next),
            ),
        ],
        [],
        paint,
    )
}

pub(super) fn general_page<S: 'static>(
    ctx: &ViewCtx<'_>,
    hooks: &Hooks<S>,
    select_layer: &mut Vec<El>,
) -> El {
    page(
        ctx.paint,
        "settings-page-general",
        [
            appearance_section(ctx, hooks, select_layer),
            startup_language_section(ctx, hooks, select_layer),
        ],
    )
}

pub(super) fn navigation_page<S: 'static>(ctx: &ViewCtx<'_>, hooks: &Hooks<S>) -> El {
    let (paint, app, prefs) = (ctx.paint, ctx.app, ctx.prefs);
    let nav_labels = [
        i18n::nav_layout_name(NavLayout::Sidebar),
        i18n::nav_layout_name(NavLayout::TopBar),
    ];
    let nav_idx = NavLayout::ALL
        .iter()
        .position(|&l| l == app.nav_layout)
        .unwrap_or(0);
    let on_nav = hooks.nav_layout;
    let nav_control = segmented(
        "settings-nav-layout",
        &nav_labels,
        Some(nav_idx),
        paint,
        move |s: &mut S, idx, _| {
            if let Some(&layout) = NavLayout::ALL.get(idx) {
                on_nav(s, layout);
            }
        },
    );

    let on_compact = hooks.toggle_compact;
    page(
        paint,
        "settings-page-navigation",
        [
            section(
                "settings-sec-layout",
                i18n::settings_label_layout(),
                [
                    setting_row(
                        "settings-row-nav-layout",
                        Some(&icons::LAYOUT_NAV),
                        i18n::settings_label_nav_layout(),
                        i18n::settings_label_nav_layout_desc(),
                        nav_control,
                        paint,
                    ),
                    switch_row(
                        "settings-compact-rail",
                        Some(&icons::SIDEBAR_LAYOUT),
                        i18n::compact_rail_label(),
                        i18n::settings_label_compact_rail_desc(),
                        prefs.sidebar_collapsed,
                        false,
                        paint,
                        move |s: &mut S, _| on_compact(s),
                    ),
                ],
                [],
                paint,
            ),
            section(
                "settings-sec-visible",
                i18n::settings_label_visible_sections(),
                visible_section_rows(ctx, hooks),
                [footnote(
                    "settings-vis-footnote",
                    i18n::visibility_hint(),
                    paint,
                )],
                paint,
            ),
        ],
    )
}

fn startup_screen_label(screen: StartupScreen) -> &'static str {
    match screen {
        StartupScreen::Browse => i18n::nav_browse(),
        StartupScreen::Installed => i18n::nav_installed(),
        StartupScreen::Crosshair => i18n::nav_crosshair(),
        StartupScreen::Complock => i18n::nav_complock(),
        StartupScreen::Performance => i18n::nav_performance(),
        StartupScreen::Repair => i18n::nav_repair(),
        StartupScreen::Profiles => i18n::nav_profiles(),
        StartupScreen::Activity => i18n::nav_activity(),
    }
}

fn visible_section_rows<S: 'static>(ctx: &ViewCtx<'_>, hooks: &Hooks<S>) -> Vec<El> {
    let (paint, app) = (ctx.paint, ctx.app);
    let on_toggle = hooks.toggle_section;
    let mut items: Vec<(
        &'static str,
        HiddenSection,
        &'static rune::Icon,
        &'static str,
        bool,
    )> = vec![
        (
            "settings-show-crosshair",
            HiddenSection::Crosshair,
            &icons::CROSSHAIR,
            i18n::visibility_crosshair(),
            !app.hidden.crosshair,
        ),
        (
            "settings-show-complock",
            HiddenSection::CompLock,
            &icons::COMPLOCK,
            i18n::visibility_complock(),
            !app.hidden.complock,
        ),
        (
            "settings-show-perf",
            HiddenSection::Performance,
            &icons::GAMEINFO,
            i18n::visibility_performance(),
            !app.hidden.performance,
        ),
        (
            "settings-show-repair",
            HiddenSection::Repair,
            &icons::REPAIR,
            i18n::visibility_repair(),
            !app.hidden.repair,
        ),
    ];
    if shiv_core::profiles::supported() {
        items.push((
            "settings-show-profiles",
            HiddenSection::Profiles,
            &icons::PROFILES,
            i18n::visibility_profiles(),
            !app.hidden.profiles,
        ));
    }
    items.push((
        "settings-show-activity",
        HiddenSection::Activity,
        &icons::ACTIVITY,
        i18n::visibility_activity(),
        !app.hidden.activity,
    ));
    items.push((
        "settings-nav-show-trackers",
        HiddenSection::TrackerLinks,
        &icons::EXTERNAL,
        i18n::settings_label_tracker_links(),
        !app.hidden.tracker_links,
    ));

    items
        .into_iter()
        .map(|(key, sec, glyph, label, shown)| {
            switch_row(
                key,
                Some(glyph),
                label,
                "",
                shown,
                false,
                paint,
                move |s: &mut S, next| on_toggle(s, sec, next),
            )
        })
        .collect()
}
