//! The colour picker: a saturation and value square over a hue bar. GPUI
//! raises no colour dialog, so where Obsidian has an `<input type="color">`
//! Scoria opens this: the accent colour's swatch in Settings, and the canvas's
//! custom colour, the eighth swatch of *Set color*.
//!
//! The view that opens one holds the [`ColourPicker`] and decides what a pick
//! writes and when; the square and the bar are drawn, and followed, here.

use gpui::{
    canvas, div, hsla, linear_color_stop, linear_gradient, prelude::*, px, AnyElement, Bounds,
    Context, Hsla, MouseButton, MouseDownEvent, Pixels, Point, Rgba, SharedString,
};

/// What a hex field stores for what was typed: a `#rrggbb` in lower
/// case, `#rgb` expanded to it, and anything else — the empty field
/// included — the empty string, which is what Obsidian's "Restore default"
/// writes and what it reads as "no accent set".
pub fn normalize_hex(typed: &str) -> String {
    let text = typed.trim().trim_start_matches('#');
    let hex = match text.len() {
        3 => text.chars().flat_map(|c| [c, c]).collect::<String>(),
        6 => text.to_string(),
        _ => return String::new(),
    };
    if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return String::new();
    }
    format!("#{}", hex.to_ascii_lowercase())
}

/// A colour the way the picker holds it: hue in degrees, then
/// saturation and value in `0..=1`, which is the square's geometry — left
/// to right is saturation, top to bottom is value falling to black.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hsv {
    h: f32,
    s: f32,
    v: f32,
}

impl Hsv {
    fn of_rgb(r: f32, g: f32, b: f32) -> Hsv {
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let d = max - min;
        let h = if d < 1e-6 {
            0.
        } else if max == r {
            60. * (((g - b) / d).rem_euclid(6.))
        } else if max == g {
            60. * ((b - r) / d + 2.)
        } else {
            60. * ((r - g) / d + 4.)
        };
        let s = if max < 1e-6 { 0. } else { d / max };
        Hsv { h, s, v: max }
    }

    /// From a `#rrggbb`, as [`normalize_hex`] writes it; `None` for
    /// anything else, the empty "no accent set" included.
    pub fn of_hex(hex: &str) -> Option<Hsv> {
        let hex = normalize_hex(hex);
        if hex.is_empty() {
            return None;
        }
        let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
        let (r, g, b) = (byte(1)?, byte(3)?, byte(5)?);
        Some(Hsv::of_rgb(
            r as f32 / 255.,
            g as f32 / 255.,
            b as f32 / 255.,
        ))
    }

    pub fn of_hsla(c: Hsla) -> Hsv {
        let rgb = c.to_rgb();
        Hsv::of_rgb(rgb.r, rgb.g, rgb.b)
    }

    fn rgb(self) -> (f32, f32, f32) {
        let c = self.v * self.s;
        let hp = (self.h.rem_euclid(360.)) / 60.;
        let x = c * (1. - ((hp % 2.) - 1.).abs());
        let (r, g, b) = match hp as u32 {
            0 => (c, x, 0.),
            1 => (x, c, 0.),
            2 => (0., c, x),
            3 => (0., x, c),
            4 => (x, 0., c),
            _ => (c, 0., x),
        };
        let m = self.v - c;
        (r + m, g + m, b + m)
    }

    /// The `#rrggbb` the file gets.
    pub fn hex(self) -> String {
        let (r, g, b) = self.rgb();
        let byte = |v: f32| (v * 255.).round().clamp(0., 255.) as u8;
        format!("#{:02x}{:02x}{:02x}", byte(r), byte(g), byte(b))
    }

    pub fn hsla(self) -> Hsla {
        let (r, g, b) = self.rgb();
        Rgba { r, g, b, a: 1. }.into()
    }

    /// The hue at full saturation and value: the square's right edge.
    pub fn pure(self) -> Hsla {
        hsla(self.h / 360., 1., 0.5, 1.)
    }
}

/// Which part of the picker a press began on, and so what the drag moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickerPart {
    Square,
    Bar,
}

/// A picker open under a swatch: the colour it shows, which the drag
/// moves before the file is written, and where its two controls
/// were painted, so a drag that leaves them still maps to them.
#[derive(Debug)]
pub struct ColourPicker {
    pub hsv: Hsv,
    /// The stored hex the colour was read from, so a write that lands
    /// from elsewhere (the hex field, "Restore default") is picked up on
    /// the next render and a drag's own write is not.
    pub from: String,
    pub drag: Option<PickerPart>,
    square: Bounds<Pixels>,
    bar: Bounds<Pixels>,
}

impl ColourPicker {
    /// For the stored value, or `fallback` when nothing is stored.
    pub fn new(stored: &str, fallback: Hsla) -> ColourPicker {
        ColourPicker {
            hsv: Hsv::of_hex(stored).unwrap_or_else(|| Hsv::of_hsla(fallback)),
            from: normalize_hex(stored),
            drag: None,
            square: Bounds::default(),
            bar: Bounds::default(),
        }
    }

    /// A press on the square or the bar: the colour moves to the point at
    /// once and follows the mouse until it is let go.
    pub fn press(&mut self, part: PickerPart, at: Point<Pixels>) {
        self.drag = Some(part);
        self.drag_to(at);
    }

    /// The pointer moved: whether a drag is under way, and so the colour
    /// followed it.
    pub fn drag_to(&mut self, at: Point<Pixels>) -> bool {
        match self.drag {
            Some(PickerPart::Square) => {
                let (s, v) = square_pick(self.square, at);
                self.hsv.s = s;
                self.hsv.v = v;
            }
            Some(PickerPart::Bar) => self.hsv.h = bar_pick(self.bar, at),
            None => return false,
        }
        true
    }

    /// The hex the picker stands at when that is not the one last taken,
    /// which it then is: a press that moves nothing (the hue bar while the
    /// colour is black) is no pick, as Chromium's control raises no event
    /// for one.
    pub fn take_pick(&mut self) -> Option<String> {
        let hex = self.hsv.hex();
        (hex != self.from).then(|| {
            self.from = hex.clone();
            hex
        })
    }

    /// The square and the bar, for a view that keeps this picker where
    /// `picker` finds it. A press on either stops there and calls `pressed`;
    /// the view hears the moves ([`Self::drag_to`]) and the release itself.
    pub fn controls<V: 'static>(
        &self,
        id: &'static str,
        picker: fn(&mut V) -> Option<&mut ColourPicker>,
        pressed: fn(&mut V, &mut Context<V>),
        cx: &mut Context<V>,
    ) -> [AnyElement; 2] {
        let hsv = self.hsv;
        let (w, h) = PICKER_SQUARE;
        let view = cx.entity().clone();
        let square_bounds = view.clone();
        let bar_bounds = view;
        let black = hsla(0., 0., 0., 1.);
        let clear = hsla(0., 0., 0., 0.);
        let white = hsla(0., 0., 1., 1.);
        let ring = div()
            .absolute()
            .size(px(12.))
            .rounded_full()
            .border_2()
            .border_color(white)
            .shadow_sm()
            .left(px(hsv.s * w - 6.))
            .top(px((1. - hsv.v) * h - 6.));
        let square = div()
            .id(SharedString::from(format!("{id}-square")))
            .relative()
            .w(px(w))
            .h(px(h))
            .rounded_sm()
            .overflow_hidden()
            .bg(linear_gradient(
                90.,
                linear_color_stop(white, 0.),
                linear_color_stop(hsv.pure(), 1.),
            ))
            .cursor(gpui::CursorStyle::Crosshair)
            .child(div().absolute().inset_0().bg(linear_gradient(
                180.,
                linear_color_stop(clear, 0.),
                linear_color_stop(black, 1.),
            )))
            .child(
                canvas(
                    move |bounds, _, cx| {
                        square_bounds.update(cx, |this, _| {
                            if let Some(p) = picker(this) {
                                p.square = bounds;
                            }
                        })
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .child(ring)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    if let Some(p) = picker(this) {
                        p.press(PickerPart::Square, e.position);
                        pressed(this, cx);
                    }
                }),
            );
        let bar = div()
            .id(SharedString::from(format!("{id}-bar")))
            .relative()
            .w(px(w))
            .h(px(PICKER_BAR))
            .rounded_sm()
            .overflow_hidden()
            .flex()
            .flex_row()
            .cursor(gpui::CursorStyle::Crosshair)
            // Six two-stop runs make the wheel: gpui's gradient takes two
            // colours, and red to red through five more is six of them.
            .children((0..6).map(|i| {
                div().flex_1().h_full().bg(linear_gradient(
                    90.,
                    linear_color_stop(hsla(i as f32 / 6., 1., 0.5, 1.), 0.),
                    linear_color_stop(hsla((i + 1) as f32 / 6., 1., 0.5, 1.), 1.),
                ))
            }))
            .child(
                canvas(
                    move |bounds, _, cx| {
                        bar_bounds.update(cx, |this, _| {
                            if let Some(p) = picker(this) {
                                p.bar = bounds;
                            }
                        })
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .child(
                div()
                    .absolute()
                    .top(px(-1.))
                    .w(px(4.))
                    .h(px(PICKER_BAR + 2.))
                    .rounded_sm()
                    .border_2()
                    .border_color(white)
                    .left(px((hsv.h / 360. * w - 2.).clamp(0., w - 4.))),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    if let Some(p) = picker(this) {
                        p.press(PickerPart::Bar, e.position);
                        pressed(this, cx);
                    }
                }),
            );
        [square.into_any_element(), bar.into_any_element()]
    }
}

/// The square's width and height, and the hue bar's height, in pixels.
pub const PICKER_SQUARE: (f32, f32) = (200., 140.);
const PICKER_BAR: f32 = 12.;

/// Saturation and value for a point over (or past) the square.
fn square_pick(square: Bounds<Pixels>, at: Point<Pixels>) -> (f32, f32) {
    let s = ((at.x - square.origin.x) / square.size.width).clamp(0., 1.);
    let down = ((at.y - square.origin.y) / square.size.height).clamp(0., 1.);
    (s, 1. - down)
}

/// Hue in degrees for a point over (or past) the bar.
fn bar_pick(bar: Bounds<Pixels>, at: Point<Pixels>) -> f32 {
    let along = ((at.x - bar.origin.x) / bar.size.width).clamp(0., 1.);
    // The bar runs 0 to 360, and its right edge is red again: hold the
    // pick a hair short so the far edge is not the same hue as the near.
    (along * 360.).min(359.)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::size;

    /// The picker's colour model: a hex round-trips through it, the
    /// square and the bar map a point to the channel each one moves, and a
    /// picker opened on "no accent set" starts from the theme's own.
    #[test]
    fn the_picker_maps_points_to_colours() {
        for hex in [
            "#be4f2d", "#ff5721", "#000000", "#ffffff", "#8a5cf6", "#00ff80",
        ] {
            let hsv = Hsv::of_hex(hex).unwrap();
            assert_eq!(hsv.hex(), hex);
        }
        assert_eq!(Hsv::of_hex(""), None);
        assert_eq!(Hsv::of_hex("nope"), None);
        let brick = Hsv::of_hex("#be4f2d").unwrap();
        assert!((brick.h - 14.).abs() < 1., "{}", brick.h);

        let square = Bounds::new(gpui::point(px(10.), px(20.)), size(px(200.), px(100.)));
        assert_eq!(square_pick(square, gpui::point(px(10.), px(20.))), (0., 1.));
        assert_eq!(
            square_pick(square, gpui::point(px(210.), px(120.))),
            (1., 0.)
        );
        assert_eq!(
            square_pick(square, gpui::point(px(110.), px(70.))),
            (0.5, 0.5)
        );
        // Past the edges the pick stays on them.
        assert_eq!(
            square_pick(square, gpui::point(px(-50.), px(500.))),
            (0., 0.)
        );
        let bar = Bounds::new(gpui::point(px(0.), px(0.)), size(px(360.), px(12.)));
        assert_eq!(bar_pick(bar, gpui::point(px(90.), px(6.))), 90.);
        assert_eq!(bar_pick(bar, gpui::point(px(9999.), px(6.))), 359.);

        let fallback = hsla(14. / 360., 0.62, 0.46, 1.);
        // A press that leaves the colour where it was is no pick: the hue
        // bar under black. The square then is one, once.
        let mut black = ColourPicker::new("#000000", fallback);
        black.bar = bar;
        black.square = square;
        black.press(PickerPart::Bar, gpui::point(px(90.), px(6.)));
        assert_eq!(black.take_pick(), None);
        black.press(PickerPart::Square, gpui::point(px(210.), px(20.)));
        assert_eq!(black.take_pick().as_deref(), Some("#80ff00"));
        assert_eq!(black.take_pick(), None);

        let fresh = ColourPicker::new("", fallback);
        assert_eq!(fresh.hex_for_test(), "#be4f2d");
        assert_eq!(fresh.from, "");
        let set = ColourPicker::new("#E11D48", fallback);
        assert_eq!(set.hex_for_test(), "#e11d48");
        assert_eq!(set.from, "#e11d48");
    }

    impl ColourPicker {
        fn hex_for_test(&self) -> String {
            self.hsv.hex()
        }
    }
}
