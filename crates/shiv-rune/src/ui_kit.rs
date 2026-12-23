//! Shared UI building blocks for consistent spacing, inputs, banners, pills, and modals.

use std::time::{Duration, Instant};

use anomaly_rune_ui::surface::{self, SurfaceLevel};
use anomaly_rune_ui::{
    Button as UiButton, ButtonSize, ButtonTone, Callout, ModalWidth, Tone as UiTone,
};
use rune::tok::TextStyle;
use rune::{
    Color, Cursor, El, Icon, ScrollSpec, Spring, SpringPair, TextEdit, Transition, Tx, col, el,
    icon, row, spacer, text,
};
use rune_kit::{Kit, ScrollBar as _, ScrollBarStyle, TextInput};

use crate::i18n;
use crate::icons;
use crate::theme::{Palette, paint_from_palette};

pub(crate) const KICKER: TextStyle = TextStyle::new(10.5, 700.0).mono().tracking(0.8);
pub(crate) const PAGE_TITLE: TextStyle = TextStyle::new(22.0, 700.0);
pub(crate) const CARD_TITLE: TextStyle = TextStyle::new(14.5, 650.0);
pub(crate) const MICRO_MONO: TextStyle = TextStyle::new(10.5, 600.0).mono();

type EditCallback<S> = Box<dyn for<'r> Fn(&'r mut S) -> &'r mut TextEdit + 'static>;
type OptionalEditCallback<S> = Box<dyn for<'r> Fn(&'r mut S) -> Option<&'r mut TextEdit> + 'static>;

enum EditTarget<S> {
    Required(EditCallback<S>),
    Optional(OptionalEditCallback<S>),
}

pub(crate) type TxCallback<S> = Box<dyn Fn(&mut S, &mut Tx) + 'static>;
pub(crate) type VoidCallback<S> = Box<dyn Fn(&mut S) + 'static>;

/// Single-line text field configuration built on `rune_kit::TextInput` so text is vertically centered and cleanly padded.
pub(crate) struct InputSpec<'a, S: 'static> {
    pub(crate) key: &'static str,
    pub(crate) edit: &'a TextEdit,
    pub(crate) placeholder: &'a str,
    pub(crate) a11y_label: &'a str,
    pub(crate) leading: Option<&'static Icon>,
    pub(crate) clear_button: bool,
    pub(crate) invalid: bool,
    pub(crate) height: f32,
    on_edit: EditTarget<S>,
    pub(crate) on_change: Option<TxCallback<S>>,
    pub(crate) on_submit: Option<TxCallback<S>>,
    pub(crate) on_clear: Option<TxCallback<S>>,
}

impl<'a, S: 'static> InputSpec<'a, S> {
    pub(crate) fn new(
        key: &'static str,
        edit: &'a TextEdit,
        placeholder: &'a str,
        on_edit: impl for<'r> Fn(&'r mut S) -> &'r mut TextEdit + 'static,
    ) -> Self {
        Self::with_target(
            key,
            edit,
            placeholder,
            EditTarget::Required(Box::new(on_edit)),
        )
    }

    pub(crate) fn new_opt(
        key: &'static str,
        edit: &'a TextEdit,
        placeholder: &'a str,
        on_edit: impl for<'r> Fn(&'r mut S) -> Option<&'r mut TextEdit> + 'static,
    ) -> Self {
        Self::with_target(
            key,
            edit,
            placeholder,
            EditTarget::Optional(Box::new(on_edit)),
        )
    }

    fn with_target(
        key: &'static str,
        edit: &'a TextEdit,
        placeholder: &'a str,
        on_edit: EditTarget<S>,
    ) -> Self {
        Self {
            key,
            edit,
            placeholder,
            a11y_label: placeholder,
            leading: None,
            clear_button: false,
            invalid: false,
            height: 36.0,
            on_edit,
            on_change: None,
            on_submit: None,
            on_clear: None,
        }
    }

    pub(crate) fn label(mut self, label: &'a str) -> Self {
        self.a11y_label = label;
        self
    }

    pub(crate) fn clear_button(mut self, on: bool) -> Self {
        self.clear_button = on;
        self
    }

    pub(crate) fn leading(mut self, icon: &'static Icon) -> Self {
        self.leading = Some(icon);
        self
    }

    pub(crate) fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }

    pub(crate) fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }

    pub(crate) fn on_change(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.on_change = Some(Box::new(f));
        self
    }

    pub(crate) fn on_submit(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.on_submit = Some(Box::new(f));
        self
    }

    pub(crate) fn on_clear(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.on_clear = Some(Box::new(f));
        self
    }

    pub(crate) fn build(self, p: &Palette, kit: &Kit) -> El {
        let mut field = TextInput::new(self.edit)
            .plain()
            .large()
            .height(self.height)
            .width(None)
            .text_style(paint_from_palette(p).row_title())
            .placeholder(self.placeholder)
            .label(self.a11y_label)
            .invalid(self.invalid);
        field = match self.on_edit {
            EditTarget::Required(cb) => field.on_edit(move |s: &mut S| cb(s)),
            EditTarget::Optional(cb) => field.on_edit_opt(move |s: &mut S| cb(s)),
        };
        if let Some(icon_ref) = self.leading {
            field = field.leading_icon(icon_ref);
        }
        if self.clear_button && !self.edit.text.is_empty() {
            field = field.clear_button();
        }
        if let Some(cb) = self.on_change {
            field = field.on_change(move |s: &mut S, tx| cb(s, tx));
        }
        if let Some(cb) = self.on_submit {
            field = field.on_submit(move |s: &mut S, tx| cb(s, tx));
        }
        if let Some(cb) = self.on_clear {
            field = field.on_action(move |s: &mut S, tx| cb(s, tx));
        }

        let paint = paint_from_palette(p);
        let box_el = el()
            .key(self.key)
            .w_full()
            .h(self.height + 2.0)
            .px(4.0)
            .center_y()
            .child(field.build(kit));
        if self.invalid {
            box_el
                .radius(paint.m.radii.md)
                .continuous_corners()
                .fill(surface::control_fill(paint, self.edit.focused))
                .border(1.0, p.danger)
        } else {
            surface::control_field(box_el, paint, paint.m.radii.md, self.edit.focused)
        }
    }
}

/// Renders a compact bordered badge pill lit with `anomaly_rune_ui::surface::callout_rim`.
pub(crate) fn pill(label: &str, fill: Color, border: Color, fg: Color) -> El {
    el().px(8.0)
        .py(3.0)
        .radius(10.0)
        .continuous_corners()
        .fill(fill)
        .border(surface::RIM.max(0.5), border)
        .child(text(label.to_owned()).font(MICRO_MONO).color(fg))
}

/// Converts Shiv's [`Tone`] to [`anomaly_rune_ui::Tone`].
pub(crate) const fn to_ui_tone(tone: Tone) -> UiTone {
    match tone {
        Tone::Info => UiTone::Accent,
        Tone::Warn => UiTone::Warning,
        Tone::Danger => UiTone::Danger,
        Tone::Ok => UiTone::Success,
    }
}

/// Renders a high-contrast badge pill overlaid on mod cover art (opaque scrim matching palette polarity).
pub(crate) fn overlay_pill(label: &str, border: Color, fg: Color, p: &Palette) -> El {
    let scrim = if p.is_dark {
        Color::BLACK.alpha(0.90)
    } else {
        p.surface_raised.alpha(0.98)
    };
    pill(label, scrim, border, fg)
}

/// Semantic tone for inline notification banners.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Tone {
    Info,
    Warn,
    Danger,
    Ok,
}

fn banner_glyph(tone: UiTone) -> &'static rune::Icon {
    match tone {
        UiTone::Success => &rune_kit::glyphs::CIRCLE_CHECK,
        UiTone::Warning => &rune_kit::glyphs::WARNING,
        UiTone::Danger => &rune_kit::glyphs::CIRCLE_X,
        UiTone::Accent | UiTone::Muted | UiTone::Neutral => &rune_kit::glyphs::INFO,
    }
}

/// Renders a dismissible or persistent inline status banner backed by `anomaly_rune_ui::Callout`.
#[allow(
    clippy::too_many_arguments,
    reason = "shared inline banner takes key, tone, copy, optional action/dismiss callbacks, theme, and kit"
)]
pub(crate) fn banner<S: 'static>(
    key: &'static str,
    tone: Tone,
    title: impl Into<String>,
    detail: Option<String>,
    action: Option<(&'static str, VoidCallback<S>)>,
    on_dismiss: Option<VoidCallback<S>>,
    p: &Palette,
    _kit: &Kit,
) -> El {
    let paint = paint_from_palette(p);
    let ui_tone = to_ui_tone(tone);
    let title = title.into();
    let detail = detail.filter(|s| !s.is_empty());

    if action.is_none() && on_dismiss.is_none() {
        let mut callout = Callout::new(key, ui_tone, title);
        if let Some(sub) = detail {
            callout = callout.description(sub);
        }
        return callout.build(paint);
    }

    let (fill, (top, bottom), ink) = match paint.state(ui_tone) {
        Some(state) => (
            state.bg,
            surface::callout_rim(paint, state.border),
            state.fg,
        ),
        None => (
            paint.k.c.layer_01,
            SurfaceLevel::Card.rim(paint),
            paint.k.c.icon_muted,
        ),
    };
    let glyph = banner_glyph(ui_tone);

    let mut body = col()
        .key("copy")
        .grow(1.0)
        .min_w(0.0)
        .shrink()
        .gap(3.0)
        .child(
            text(title)
                .key("title")
                .font(paint.row_title())
                .color(paint.text())
                .w_full()
                .wrap(),
        );
    if let Some(sub) = detail {
        body = body.child(
            text(sub)
                .key("description")
                .font(paint.description())
                .color(paint.muted())
                .w_full()
                .wrap(),
        );
    }

    let mut content = row()
        .w_full()
        .gap(paint.m.icon_lead - paint.m.icon)
        .center_y()
        .child(
            el().key("icon")
                .size(paint.m.icon, paint.row_title().line_height)
                .center()
                .child(icon(glyph, paint.m.icon).color(ink))
                .a11y_hidden(),
        )
        .child(body);

    if let Some((btn_label, cb)) = action {
        content = content.child(
            UiButton::new(btn_label)
                .key(format!("{key}-act"))
                .tone(ButtonTone::Neutral)
                .size(ButtonSize::Small)
                .on_press(move |s: &mut S| cb(s))
                .build(paint),
        );
    }

    if let Some(dismiss) = on_dismiss {
        let dismiss_label = i18n::dismiss_label();
        content = content.child(
            el().key(format!("{key}-dismiss"))
                .size(26.0, 26.0)
                .center()
                .cursor(Cursor::Pointer)
                .radius(paint.m.radii.sm)
                .continuous_corners()
                .hover_fill(paint.k.c.hover)
                .label(dismiss_label)
                .help(dismiss_label)
                .child(icon(&icons::CLOSE, 14.0).color(paint.muted()))
                .on_press(move |s: &mut S| dismiss(s)),
        );
    }

    el().key(key)
        .role("note")
        .w_full()
        .px(paint.m.row_px)
        .py(12.0)
        .radius(paint.m.radii.lg)
        .continuous_corners()
        .fill(fill)
        .border_gradient(surface::RIM, top, bottom)
        .child(content)
}

/// Standard modal dialog width presets so dialogs share consistent geometry across screens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum DialogSize {
    /// Confirmations, short forms, and single-item actions (`500 pt`).
    #[default]
    Normal,
    /// Multi-item pickers, conflict lists, and registry managers (`680 pt`).
    Large,
    /// Two-pane editors such as load-order reordering (`860 pt`).
    XLarge,
}

impl DialogSize {
    pub(crate) const fn width(self) -> f32 {
        match self {
            Self::Normal => ModalWidth::Medium.px(),
            Self::Large => ModalWidth::Wide.px(),
            Self::XLarge => 860.0,
        }
    }
}

const MODAL_SPRINGS: SpringPair = SpringPair::new(Spring::new(0.18, 0.0), Spring::new(0.14, 0.0));
const POPOVER_SPRINGS: SpringPair = SpringPair::new(Spring::new(0.12, 0.0), Spring::NONE);

/// Full-window translucent backdrop holding a centered modal card lit with `anomaly_rune_ui`'s
/// `SurfaceLevel::Overlay` and sized by [`DialogSize`].
pub(crate) fn modal_backdrop<S: 'static>(
    key: &'static str,
    size: DialogSize,
    p: &Palette,
    card_content: El,
    on_close: Option<VoidCallback<S>>,
) -> El {
    let paint = paint_from_palette(p);
    let mut overlay = el()
        .key(key)
        .transition(Transition::opacity().springs(MODAL_SPRINGS))
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .px(anomaly_rune_ui::MODAL.margin)
        .py(anomaly_rune_ui::MODAL.margin)
        .center()
        .fill(anomaly_rune_ui::modal::scrim(paint));

    if let Some(close) = on_close {
        overlay = overlay.on_press(move |s: &mut S| close(s));
    }

    let card = surface::apply(
        el().key(format!("{key}-card"))
            .transition(Transition::scale(0.96).springs(MODAL_SPRINGS))
            .w_full()
            .max_w(size.width())
            .padding(20.0)
            .on_press(|_: &mut S| {})
            .child(card_content),
        paint,
        SurfaceLevel::Overlay,
        anomaly_rune_ui::modal::MODAL_RADIUS,
    );

    overlay.child(card)
}

/// Consistent section header strip (`title`, optional `subtitle`, right-aligned action cluster).
pub(crate) fn page_header(title: &str, subtitle: Option<&str>, p: &Palette, trailing: El) -> El {
    let mut left = col()
        .grow(1.0)
        .min_w(0.0)
        .shrink()
        .gap(4.0)
        .child(text(title.to_owned()).font(PAGE_TITLE).color(p.text));
    if let Some(sub) = subtitle {
        left = left.child(
            text(sub.to_owned())
                .font(paint_from_palette(p).description())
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
        .child(trailing)
}

/// Wraps modal footer action buttons aligned to the right.
pub(crate) fn modal_footer(actions: Vec<El>) -> El {
    let mut r = row().w_full().gap(8.0).center_y().child(spacer());
    for act in actions {
        r = r.child(act);
    }
    r
}

/// Shared vertical scroll bar style for Shiv viewports: always shown while
/// content overflows so mouse-only users without a scroll wheel can drag or
/// page every scrollable area, and hidden automatically when content fits.
pub(crate) fn scrollbar_style(p: &Palette, kit: &Kit) -> ScrollBarStyle {
    ScrollBarStyle::from_kit(kit)
        .always_visible()
        .thumb(p.border_strong)
        .thumb_hover(p.text_muted)
        .track_hover(p.sunken.alpha(0.6))
}

const POPOVER_ROW_LABEL: TextStyle = TextStyle::new(13.0, 450.0);
const POPOVER_ROW_LABEL_MED: TextStyle = TextStyle::new(13.0, 560.0);
const POPOVER_RADIUS: f32 = 12.0;
const POPOVER_CONTROL_H: f32 = 28.0;
const POPOVER_GAP: f32 = 4.0;

/// Polarity-aware translucent overlay: white on dark themes, primary ink on light themes.
pub(crate) fn tint(p: &Palette, alpha: f32) -> Color {
    if p.is_dark {
        Color::WHITE.alpha(alpha)
    } else {
        p.text.alpha(alpha)
    }
}

/// Accent selection `(fill, outline)` pair so active selection is never mistaken for hover.
pub(crate) fn selection_colors(p: &Palette) -> (Color, Color) {
    (
        p.accent.alpha(if p.is_dark { 0.16 } else { 0.13 }),
        p.accent.alpha(0.85),
    )
}

/// Frosted elevated sheet for transient anchored popovers (delegates to `anomaly_rune_ui::surface`).
pub(crate) fn glass(e: El, radius: f32, p: &Palette) -> El {
    surface::apply(e, paint_from_palette(p), SurfaceLevel::Floating, radius)
}

/// Rounded pill combobox button (`value` + optional leading element + circular `UPDOWN` chevron).
pub(crate) fn popup_button<S: 'static>(
    key: &'static str,
    value: &str,
    leading: Option<El>,
    p: &Palette,
    on_press: impl Fn(&mut S) + 'static,
) -> El {
    popup_button_tx(key, value, leading, p, move |s: &mut S, _| on_press(s))
}

/// [`popup_button`] variant receiving `&mut Tx` (used by controls that focus/scroll a popover).
pub(crate) fn popup_button_tx<S: 'static>(
    key: &'static str,
    value: &str,
    leading: Option<El>,
    p: &Palette,
    on_press: impl Fn(&mut S, &mut Tx) + 'static,
) -> El {
    let max_label_w = if leading.is_some() { 164.0 } else { 216.0 };
    let mut btn = row()
        .key(key)
        .role("combobox")
        .label(value.to_owned())
        .h(POPOVER_CONTROL_H)
        .pl(10.0)
        .pr(4.0)
        .gap(7.0)
        .center_y()
        .radius(POPOVER_CONTROL_H * 0.5)
        .continuous_corners()
        .fill(tint(p, 0.04))
        .border(1.0, tint(p, 0.10))
        .cursor(Cursor::Pointer)
        .hover(tint(p, 0.08))
        .press(tint(p, 0.12))
        .on_press(on_press);
    if let Some(lead) = leading {
        btn = btn.child(lead);
    }
    btn.child(
        text(value.to_owned())
            .font(POPOVER_ROW_LABEL_MED)
            .color(p.text)
            .truncate()
            .max_w(max_label_w),
    )
    .child(
        el().size(20.0, 20.0)
            .radius(10.0)
            .fill(tint(p, 0.09))
            .center()
            .child(icon(&icons::UPDOWN, 14.0).color(p.text_muted)),
    )
}

/// Returns the larger vertical space (below or above `anchor_key`) available for an anchored popover.
pub(crate) fn popover_available_height(anchor_key: &str, vh: f32) -> f32 {
    if let Some([_, cy, _, ch]) = rune::memo::window_layout(anchor_key) {
        let below = vh - (cy + ch + POPOVER_GAP) - 8.0;
        let above = cy - POPOVER_GAP - 8.0;
        below.max(above)
    } else {
        (vh - 96.0).max(160.0)
    }
}

/// Places a frosted popover anchored to `anchor_key` on the overlay layer with click-outside dismissal.
#[allow(
    clippy::too_many_arguments,
    reason = "anchored popover placement bundle"
)]
pub(crate) fn anchored_popover<S: 'static>(
    key: &'static str,
    anchor_key: &str,
    width: f32,
    estimated_h: f32,
    win_size: (f32, f32),
    p: &Palette,
    body: El,
    on_close: impl Fn(&mut S) + 'static,
) -> El {
    let (vw, vh) = win_size;
    let clamped_w = width.min((vw - 16.0).max(180.0));
    let surface = glass(
        col()
            .key(format!("{key}-surface"))
            .transition(Transition::scale(0.96).springs(POPOVER_SPRINGS))
            .role("menu")
            .w(clamped_w)
            .max_h((vh - 24.0).max(120.0))
            .padding(5.0)
            .gap(2.0)
            .on_press(|_: &mut S| {}),
        POPOVER_RADIUS,
        p,
    )
    .clip_rounded(POPOVER_RADIUS)
    .child(body);

    let positioned = if let Some([cx, cy, cw, ch]) = rune::memo::window_layout(anchor_key) {
        let x = (cx + cw - clamped_w).clamp(8.0, (vw - clamped_w - 8.0).max(8.0));
        let below = vh - (cy + ch + POPOVER_GAP) - 8.0;
        let above = cy - POPOVER_GAP - 8.0;
        if estimated_h > below && above > below {
            surface.pin(Some(x), None, None, Some(vh - (cy - POPOVER_GAP)))
        } else {
            surface.absolute(x, cy + ch + POPOVER_GAP)
        }
    } else {
        let x = ((vw - clamped_w) * 0.5).max(8.0);
        let y = ((vh - estimated_h) * 0.25).clamp(48.0, (vh - 120.0).max(48.0));
        surface.absolute(x, y)
    };

    el().key(key)
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .child(
            el().key(format!("{key}-dismiss"))
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .on_press(on_close),
        )
        .child(positioned)
}

/// Anchored single-choice popover list with aligned checkmark column and `SELECTION` highlight.
#[allow(
    clippy::cast_precision_loss,
    clippy::too_many_arguments,
    reason = "small menu row count cast and generic popover builder parameters"
)]
pub(crate) fn choice_popover<S: 'static, T: Clone + PartialEq + 'static>(
    key: &'static str,
    anchor_key: &str,
    width: f32,
    win_size: (f32, f32),
    p: &Palette,
    kit: &Kit,
    entries: &[(String, T)],
    current: &T,
    on_choose: impl Fn(&mut S, T, &mut Tx) + Clone + 'static,
    on_close: impl Fn(&mut S) + Clone + 'static,
) -> El {
    let (sel_fill, sel_border) = selection_colors(p);
    let mut list = col().w_full().gap(1.0);
    for (idx, (label, val)) in entries.iter().enumerate() {
        let active = val == current;
        let chosen = val.clone();
        let close_cb = on_close.clone();
        let choose_cb = on_choose.clone();
        let mut r = row()
            .key(format!("{key}-opt-{idx}"))
            .role("menuitem")
            .label(label.clone())
            .w_full()
            .h(30.0)
            .px(8.0)
            .gap(8.0)
            .center_y()
            .radius(7.0)
            .continuous_corners()
            .cursor(Cursor::Pointer)
            .on_press(move |s: &mut S, tx: &mut Tx| {
                close_cb(s);
                choose_cb(s, chosen.clone(), tx);
            });
        if active {
            r = r.fill(sel_fill).border(1.0, sel_border);
        } else {
            r = r.hover(tint(p, 0.06)).press(tint(p, 0.10));
        }
        r = r
            .child(el().w(14.0).center().child(if active {
                icon(&icons::CHECK, 13.0).color(p.accent)
            } else {
                el()
            }))
            .child(
                text(label.clone())
                    .font(if active {
                        POPOVER_ROW_LABEL_MED
                    } else {
                        POPOVER_ROW_LABEL
                    })
                    .color(p.text)
                    .grow(1.0)
                    .min_w(0.0)
                    .truncate(),
            );
        list = list.child(r);
    }

    let content_h = (entries.len() as f32) * 31.0;
    let room = popover_available_height(anchor_key, win_size.1);
    let max_list_h = (room - 18.0).clamp(96.0, 320.0);
    let body = if content_h > max_list_h {
        col()
            .key(format!("{key}-scroll"))
            .w_full()
            .max_h(max_list_h)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .scroll_edge_fade(10.0)
            .child(list.pr(6.0))
            .scroll_bar_styled(scrollbar_style(p, kit))
    } else {
        list
    };

    anchored_popover(
        key,
        anchor_key,
        width,
        content_h.min(max_list_h) + 14.0,
        win_size,
        p,
        body,
        on_close,
    )
}

/// Framed media box: draws `border_w` on a rounded outer shell and clips `inner`
/// strictly inside the border padding so images never bleed over corners or borders.
pub(crate) fn framed_media(
    radius_pt: f32,
    border_w: f32,
    border_col: Color,
    fill: Color,
    inner: El,
) -> El {
    let inner_r = (radius_pt - border_w).max(0.0);
    el().radius(radius_pt)
        .clip_rounded(radius_pt)
        .fill(fill)
        .border(border_w, border_col)
        .padding(border_w)
        .child(
            el().w_full()
                .h_full()
                .radius(inner_r)
                .clip_rounded(inner_r)
                .child(inner),
        )
}

const TOAST_DURATION: Duration = Duration::from_secs(4);

/// Finite, rest-safe state machine for transient floating action toasts.
#[derive(Clone, Debug, Default)]
pub(crate) enum ToastState {
    #[default]
    Hidden,
    Visible {
        tone: Tone,
        message: String,
        expires_at: Instant,
    },
}

impl ToastState {
    pub(crate) fn show(&mut self, tone: Tone, message: impl Into<String>) {
        *self = Self::Visible {
            tone,
            message: message.into(),
            expires_at: Instant::now() + TOAST_DURATION,
        };
    }

    pub(crate) fn dismiss(&mut self) {
        *self = Self::Hidden;
    }

    pub(crate) fn poll(&mut self, now: Instant, tx: &mut Tx) -> bool {
        let Self::Visible { expires_at, .. } = self else {
            return false;
        };
        if now >= *expires_at {
            *self = Self::Hidden;
            true
        } else {
            tx.wake_after(expires_at.saturating_duration_since(now));
            false
        }
    }
}

/// Non-blocking floating confirmation toast dressed as `anomaly_rune_ui::SurfaceLevel::Overlay`.
pub(crate) fn toast_card<S: 'static>(
    toast: &ToastState,
    top_offset: f32,
    p: &Palette,
    on_dismiss: fn(&mut S),
) -> Option<El> {
    let ToastState::Visible { tone, message, .. } = toast else {
        return None;
    };
    let paint = paint_from_palette(p);
    let ui_tone = to_ui_tone(*tone);
    let accent = match tone {
        Tone::Ok => p.ok,
        Tone::Info => p.accent,
        Tone::Warn => p.warn,
        Tone::Danger => p.danger,
    };
    let header = row()
        .w_full()
        .gap(10.0)
        .center_y()
        .child(icon(banner_glyph(ui_tone), 15.0).color(accent))
        .child(
            text(message.clone())
                .font(TextStyle::new(12.5, 500.0))
                .color(p.text)
                .wrap()
                .grow(1.0)
                .min_w(0.0)
                .shrink(),
        )
        .child(
            el().key("app-toast-dismiss")
                .role("button")
                .label(i18n::dismiss_label())
                .help(i18n::dismiss_label())
                .size(24.0, 24.0)
                .center()
                .radius(8.0)
                .cursor(Cursor::Pointer)
                .hover_fill(p.pill_hover)
                .preserve_focus_on_press(true)
                .child(icon(&icons::CLOSE, 13.0).color(p.text_muted))
                .on_press(move |s: &mut S| on_dismiss(s)),
        );

    Some(surface::apply(
        col()
            .key("app-toast")
            .role("status")
            .w(356.0)
            .pin(None, Some(top_offset), Some(14.0), None)
            .pl(14.0)
            .pr(10.0)
            .py(12.0)
            .transition(Transition::scale(0.96).springs(SpringPair::new(
                Spring::new(0.18, 0.12),
                Spring::new(0.12, 0.0),
            )))
            .preserve_focus_on_press(true)
            .child(header),
        paint,
        SurfaceLevel::Overlay,
        paint.m.radii.xl,
    ))
}
