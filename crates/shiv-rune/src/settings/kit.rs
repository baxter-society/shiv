//! Shared Settings helpers built directly on `anomaly-rune-ui` primitives.

use anomaly_rune_ui::surface::{self, SurfaceLevel};
use anomaly_rune_ui::{
    Button, ButtonSize, ButtonTone, Paint, Segmented, SettingsCard, SettingsRow, SettingsSection,
    StatusPill, Tone, settings as ui_settings,
};
use rune::tok::TextStyle;
use rune::{El, Icon, Tx, col, el, row, text};

use crate::theme::{Palette, ThemeSwatch};

pub(super) use crate::ui_kit::{
    anchored_popover, popover_available_height, selection_colors, tint,
};

pub(super) const ROW_LABEL: TextStyle = TextStyle::new(13.0, 450.0);
pub(super) const ROW_LABEL_MED: TextStyle = TextStyle::new(13.0, 560.0);
pub(super) const HELPER: TextStyle = TextStyle::new(11.5, 450.0);
pub(super) const GROUP_CAPS: TextStyle = TextStyle::new(10.5, 650.0).tracking(0.6);
pub(super) const MONO_SMALL: TextStyle = TextStyle::new(11.5, 450.0).mono();

pub(super) const NAV_WIDTH: f32 = 216.0;
pub(super) const HEADER_H: f32 = 52.0;
pub(super) const PAGE_INSET: f32 = 24.0;
pub(super) const INSET: f32 = 14.0;

/// Stacks Settings sections vertically using `anomaly_rune_ui::settings::page`.
pub(super) fn page(paint: Paint, key: &str, sections: impl IntoIterator<Item = El>) -> El {
    ui_settings::page(paint, key, sections)
}

/// A titled `anomaly_rune_ui::SettingsSection` holding rows in a `SurfaceLevel::Card`.
pub(super) fn section(
    key: &str,
    title: &str,
    rows: impl IntoIterator<Item = El>,
    below: impl IntoIterator<Item = El>,
    paint: Paint,
) -> El {
    if title.is_empty() {
        let mut body = col()
            .key(key.to_owned())
            .w_full()
            .gap(paint.m.label_gap)
            .child(SettingsCard::new("card").rows(rows).build(paint));
        for item in below {
            body = body.child(item);
        }
        return body;
    }
    let mut sec = SettingsSection::new(key, title).rows(rows);
    for item in below {
        sec = sec.below(item);
    }
    sec.build(paint)
}

/// Builds a `SettingsRow` with optional icon, description, and trailing control.
pub(super) fn setting_row(
    key: impl Into<String>,
    icon: Option<&'static Icon>,
    label: &str,
    detail: &str,
    control: El,
    paint: Paint,
) -> El {
    let mut r = SettingsRow::new(key, label).control(control);
    if let Some(glyph) = icon {
        r = r.icon(glyph);
    }
    if !detail.is_empty() {
        r = r.description(detail);
    }
    r.build(paint)
}

/// Builds a `SettingsRow` holding a native accessible switch.
#[allow(clippy::too_many_arguments)]
pub(super) fn switch_row<S: 'static>(
    key: impl Into<String>,
    icon: Option<&'static Icon>,
    label: &str,
    detail: &str,
    on: bool,
    disabled: bool,
    paint: Paint,
    on_toggle: impl Fn(&mut S, bool) + 'static,
) -> El {
    let mut r = SettingsRow::new(key, label)
        .switch(on, on_toggle)
        .disabled(disabled);
    if let Some(glyph) = icon {
        r = r.icon(glyph);
    }
    if !detail.is_empty() {
        r = r.description(detail);
    }
    r.build(paint)
}

/// Builds a clickable navigation/disclosure `SettingsRow` with trailing chevron.
pub(super) fn disclosure_row<S: 'static>(
    key: &'static str,
    glyph: Option<&'static Icon>,
    label: &str,
    detail: &str,
    current: &str,
    paint: Paint,
    on_press: fn(&mut S),
) -> El {
    let mut r = SettingsRow::new(key, label).link(move |s: &mut S, _| on_press(s));
    if let Some(g) = glyph {
        r = r.icon(g);
    }
    if !detail.is_empty() {
        r = r.description(detail);
    }
    if !current.is_empty() {
        r = r.control(
            text(current.to_owned())
                .font(paint.row_title())
                .color(paint.muted())
                .truncate()
                .max_w(220.0),
        );
    }
    r.build(paint)
}

/// Quiet caption placed beneath a Settings card.
pub(super) fn footnote(key: &str, words: impl Into<String>, paint: Paint) -> El {
    text(words.into())
        .key(key.to_owned())
        .font(paint.description())
        .color(paint.muted())
        .w_full()
        .wrap()
        .px(paint.m.row_px)
}

/// Semantic tone for a read-only [`state_chip`].
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ChipTone {
    Good,
    Off,
    Attention,
}

/// Status badge rendered with `anomaly_rune_ui::StatusPill`.
pub(super) fn state_chip(key: &str, label: &str, tone: ChipTone, paint: Paint) -> El {
    let (ui_tone, dot) = match tone {
        ChipTone::Good => (Tone::Success, true),
        ChipTone::Off => (Tone::Muted, false),
        ChipTone::Attention => (Tone::Warning, true),
    };
    StatusPill::new(label)
        .key(key)
        .tone(ui_tone)
        .dot(dot)
        .build(paint)
}

/// Segmented control rendered with `anomaly_rune_ui::Segmented`.
pub(super) fn segmented<S: 'static>(
    key: &'static str,
    labels: &[&str],
    selected: Option<usize>,
    paint: Paint,
    on_pick: impl Fn(&mut S, usize, &mut Tx) + 'static,
) -> El {
    Segmented::new(key, labels, selected)
        .fit()
        .on_pick(on_pick)
        .build(paint)
}

/// Crisp `32×16` rounded palette swatch shared by the Theme row and the Theme picker list.
pub(super) fn theme_swatch_el(p: &Palette, s: ThemeSwatch) -> El {
    row()
        .size(32.0, 16.0)
        .clip_rounded(4.5)
        .child(el().size(11.0, 16.0).fill(s.stage))
        .child(el().size(6.0, 16.0).fill(s.surface))
        .child(el().size(10.0, 16.0).fill(s.primary))
        .child(el().size(5.0, 16.0).fill(s.accent))
        .child(
            el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .radius(4.5)
                .border(1.0, tint(p, 0.24)),
        )
}

/// Recessed search/filter field styled with `anomaly_rune_ui::surface::control_field`.
pub(super) fn search_box(key: &'static str, height: f32, paint: Paint, input: El) -> El {
    surface::control_field(
        row()
            .key(key)
            .w_full()
            .h(height)
            .px(6.0)
            .center_y()
            .child(input.w_full()),
        paint,
        paint.m.radii.md,
        false,
    )
}

/// Convenience helper for an `anomaly_rune_ui::Button` sized for Settings rows.
pub(super) fn row_button<S: 'static>(
    key: impl Into<String>,
    label: impl Into<String>,
    tone: ButtonTone,
    glyph: Option<&'static Icon>,
    disabled: bool,
    paint: Paint,
    on_press: impl Fn(&mut S) + 'static,
) -> El {
    let mut btn = Button::new(label)
        .key(key)
        .tone(tone)
        .size(ButtonSize::Small)
        .disabled(disabled)
        .on_press(on_press);
    if let Some(g) = glyph {
        btn = btn.icon(g);
    }
    btn.build(paint)
}

/// Helper to build a `SurfaceLevel::Card` container with custom border tint (e.g. Danger Zone).
pub(super) fn tinted_card(
    key: &str,
    rows: impl IntoIterator<Item = El>,
    paint: Paint,
    border_tint: rune::Color,
) -> El {
    let radius = paint.m.radii.lg;
    let list: Vec<El> = rows.into_iter().collect();
    let last_idx = list.len().saturating_sub(1);
    let mut card = surface::apply(
        col().key(key.to_owned()).w_full(),
        paint,
        SurfaceLevel::Card,
        radius,
    )
    .border(surface::RIM.max(1.0), border_tint);
    for (idx, r) in list.into_iter().enumerate() {
        if idx > 0 {
            card = card.child(
                el().key(format!("sep-{idx}"))
                    .h(paint.hair.max(0.5))
                    .w_full()
                    .fill(paint.k.c.border_muted)
                    .a11y_hidden(),
            );
        }
        let top = if idx == 0 { radius } else { 0.0 };
        let bottom = if idx == last_idx { radius } else { 0.0 };
        card = card.child(r.corners([top, top, bottom, bottom]).continuous_corners());
    }
    card
}
