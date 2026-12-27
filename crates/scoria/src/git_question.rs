//! The question before Git runs in a vault for the first time on this
//! machine ([`scoria_vault::git_consent`]).
//!
//! It is what stands between a vault somebody sent and that vault's
//! programs, so the vault has no part in how it looks: it is drawn in
//! Scoria's own light or dark colours and font, which no CSS theme, snippet,
//! accent or font setting of the vault changes. The one thing it shows that
//! the vault chose is its folder's name and path, made plain and short, and
//! that is the folder the answer is for. The buttons are in the window
//! whatever its size and however long the text. The keyboard starts on Cancel, and for a moment no key
//! is taken but Escape: a vault can bind the command that raises this to any
//! key, and an Enter held down or typed for a note is no answer.

use crate::a11y::Accessible;
use crate::open_link::{restarts_hold, shown, Hold, HOLD};
use crate::theme::{Theme, FONT_UI_SMALL};
use crate::workspace::content_size;
use gpui::{
    actions, div, prelude::*, px, App, ClickEvent, Context, EventEmitter, FocusHandle, Focusable,
    FontWeight, KeyBinding, Pixels, ScrollHandle, SharedString, Size, Window,
};
use scoria_git::Operation;
use scoria_vault::git_consent::Asked;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

actions!(
    git_question,
    [
        Dismiss,
        Activate,
        NextControl,
        PreviousControl,
        ScrollUp,
        ScrollDown
    ]
);

pub fn bind_keys(cx: &mut App) {
    let ctx = Some("GitQuestion");
    cx.bind_keys([
        KeyBinding::new("escape", Dismiss, ctx),
        KeyBinding::new("enter", Activate, ctx),
        KeyBinding::new("space", Activate, ctx),
        KeyBinding::new("tab", NextControl, ctx),
        KeyBinding::new("right", NextControl, ctx),
        KeyBinding::new("shift-tab", PreviousControl, ctx),
        KeyBinding::new("left", PreviousControl, ctx),
        KeyBinding::new("up", ScrollUp, ctx),
        KeyBinding::new("pageup", ScrollUp, ctx),
        KeyBinding::new("down", ScrollDown, ctx),
        KeyBinding::new("pagedown", ScrollDown, ctx),
    ]);
}

pub enum GitQuestionEvent {
    /// Git may run in `asked`, the folder the question showed, and `then`,
    /// the command that raised the question, runs.
    Allow {
        asked: Asked,
        then: Option<Operation>,
    },
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Control {
    Allow,
    Cancel,
}

impl Control {
    fn label(self) -> &'static str {
        match self {
            Control::Allow => "Allow Git",
            Control::Cancel => "Cancel",
        }
    }

    fn other(self) -> Control {
        match self {
            Control::Allow => Control::Cancel,
            Control::Cancel => Control::Allow,
        }
    }
}

const TITLE: &str = "Allow Git to run in this vault?";
const WARNING: &str = "Git runs programs that a vault's own files can name, such as hooks and filters. If someone else gave you this vault, allowing Git lets them run any program on this computer.";
const ADVICE: &str = "Allow it only if you set up Git here yourself, or trust whoever did.";
const FOLDER_LABEL: &str = "Vault folder";
const SCOPE: &str = "Scoria remembers this for this folder on this computer, whatever its Git configuration says later. It covers the Git commands and, if the vault is set to sync by itself, auto-sync, which then starts. It does not cover other Git repositories in folders inside the vault: Git does not run in those, and leaves them out of a commit. To take it back, run \u{201c}Git: Stop allowing Git in this vault\u{201d}.";

const MORE: &str = "Scroll down for the rest";

/// The most characters of the folder's name and of its path that are drawn.
const NAME: usize = 120;
const PATH: usize = 160;

/// Where the workspace puts a modal below the window's top edge, and what
/// is left free on the other sides.
pub(crate) const TOP: f32 = 90.;
const MARGIN: f32 = 16.;
/// Both in a window that has no room for them.
const CLOSE: f32 = 8.;

/// What the question has around its text: border, padding, the title, two
/// gaps and the buttons.
const AROUND: f32 = 2. + 32. + LINE + 24. + BUTTON;
const LINE: f32 = 19.;
const BUTTON: f32 = 30.;

/// The question's place in a window.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Room {
    top: f32,
    width: f32,
    /// The most height of the text, which then scrolls over the buttons, or
    /// of the question where `whole`.
    height: f32,
    /// The window is so small, or so far zoomed in, that a few lines and the
    /// buttons do not fit it: everything scrolls, the buttons too.
    whole: bool,
}

/// The place in a window whose content has this size.
fn room(window: Size<Pixels>) -> Room {
    /// The least of the text that is worth a place of its own.
    const TEXT: f32 = 4. * LINE;
    /// Narrower, the title or the buttons take a second line.
    const NARROW: f32 = 340.;
    let (width, height) = (f32::from(window.width), f32::from(window.height));
    let spare = height - MARGIN - AROUND - TEXT;
    if width - 2. * MARGIN < NARROW || spare < CLOSE {
        return Room {
            top: CLOSE,
            width: (width - 2. * CLOSE).clamp(0., 480.),
            height: (height - 2. * CLOSE).max(0.),
            whole: true,
        };
    }
    let top = spare.min(TOP);
    Room {
        top,
        width: (width - 2. * MARGIN).min(480.),
        height: height - top - MARGIN - AROUND,
        whole: false,
    }
}

/// `text`, which [`shown`] wrote, with its middle left out if it is longer
/// than `most` characters. A character written as its number is whole or
/// left out.
fn elided(text: &str, most: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= most {
        return text.to_string();
    }
    let mut start = most / 2;
    let mut end = chars.len() - most / 2;
    if let Some(open) = chars[..start].iter().rposition(|c| *c == '‹') {
        if !chars[open..start].contains(&'›') {
            start = open;
        }
    }
    if let Some(close) = chars[end..].iter().position(|c| *c == '›') {
        if !chars[end..end + close].contains(&'‹') {
            end += close + 1;
        }
    }
    let part = |chars: &[char]| chars.iter().collect::<String>();
    format!("{} … {}", part(&chars[..start]), part(&chars[end..]))
}

pub struct GitQuestion {
    focus_handle: FocusHandle,
    asked: Option<Asked>,
    then: Option<Operation>,
    /// What Enter and Space press.
    at: Control,
    hold: Hold,
    scroll: ScrollHandle,
    /// Whether some of the text is below what is in view.
    more: bool,
    /// [`Room::whole`], as it was last drawn.
    whole: bool,
}

impl EventEmitter<GitQuestionEvent> for GitQuestion {}

impl Focusable for GitQuestion {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl GitQuestion {
    pub fn new(cx: &mut Context<Self>) -> GitQuestion {
        GitQuestion {
            focus_handle: cx.focus_handle(),
            asked: None,
            then: None,
            at: Control::Cancel,
            hold: Hold::default(),
            scroll: ScrollHandle::new(),
            more: false,
            whole: false,
        }
    }

    pub fn open(
        &mut self,
        asked: Asked,
        then: Option<Operation>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.asked = Some(asked);
        self.then = then;
        self.at = Control::Cancel;
        self.scroll = ScrollHandle::new();
        self.more = false;
        self.hold = Hold::from(Instant::now());
        self.redraw_after_hold(cx);
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn redraw_after_hold(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(HOLD + Duration::from_millis(20))
                .await;
            this.update(cx, |_, cx| cx.notify()).ok();
        })
        .detach();
    }

    /// Whether a key or a click is taken now; one that comes too soon
    /// starts the wait again.
    fn takes(&mut self, cx: &mut Context<Self>) -> bool {
        let taken = self.hold.takes(Instant::now());
        if !taken {
            self.redraw_after_hold(cx);
        }
        taken
    }

    fn folder(&self) -> String {
        (self.asked.as_ref())
            .map(|asked| shown(&asked.folder().display().to_string()))
            .unwrap_or_default()
    }

    /// The folder's own name, which a long path must not push out of sight.
    fn name(&self) -> String {
        let name = (self.asked.as_ref())
            .and_then(|asked| Some(asked.folder().file_name()?.to_string_lossy().into_owned()))
            .unwrap_or_default();
        elided(&shown(&name), NAME)
    }

    /// The paragraphs under the folder.
    fn after(&self) -> Vec<String> {
        let mut after = vec![ADVICE.to_string(), SCOPE.to_string()];
        if let Some(operation) = self.then {
            after.push(format!(
                "\u{201c}{}\u{201d} runs as soon as you allow it.",
                operation.name()
            ));
        }
        after
    }

    pub fn describe(&self) -> Value {
        json!({
            "title": TITLE,
            "text": WARNING,
            "name": self.name(),
            "folder": self.folder(),
            "more": self.more,
            "detail": self.after(),
            "held": self.hold.holding(Instant::now()),
            "buttons": [Control::Allow.label(), Control::Cancel.label()],
            "keyboard": self.at.label(),
        })
    }

    fn step(&mut self, cx: &mut Context<Self>) {
        if self.takes(cx) {
            self.at = self.at.other();
            if self.whole {
                // Where the buttons are.
                self.scroll_by(f32::MAX, cx);
            }
            // An Enter right behind the Tab is typing, not an answer.
            if self.at == Control::Allow {
                self.hold = Hold::from(Instant::now());
                self.redraw_after_hold(cx);
            }
            cx.notify();
        }
    }

    fn scroll_by(&mut self, down: f32, cx: &mut Context<Self>) {
        let mut offset = self.scroll.offset();
        offset.y = (offset.y - px(down)).clamp(-self.scroll.max_offset().y, px(0.));
        self.scroll.set_offset(offset);
        cx.notify();
    }

    /// Looks, once this frame is laid out, whether there is more text below.
    fn look_for_more(&self, window: &mut Window, cx: &mut Context<Self>) {
        let this = cx.entity();
        window.on_next_frame(move |_, cx| {
            this.update(cx, |this, cx| {
                let more = -this.scroll.offset().y + px(1.) < this.scroll.max_offset().y;
                if this.more != more {
                    this.more = more;
                    cx.notify();
                }
            });
        });
    }

    fn press(&mut self, control: Control, cx: &mut Context<Self>) {
        match (control, &self.asked) {
            (Control::Allow, Some(asked)) => cx.emit(GitQuestionEvent::Allow {
                asked: asked.clone(),
                then: self.then,
            }),
            _ => cx.emit(GitQuestionEvent::Cancel),
        }
    }

    fn clicked(&mut self, control: Control, event: &ClickEvent, cx: &mut Context<Self>) {
        // A click on Cancel is aimed, and all it can do is leave things as
        // they are.
        if control == Control::Cancel || event.click_count() < 2 && self.takes(cx) {
            self.press(control, cx);
        }
    }
}

/// Scoria's own theme, in the light or the dark the window is in.
fn own_theme(dark: bool) -> Theme {
    match dark {
        true => Theme::dark(),
        false => Theme::light(),
    }
}

impl Render for GitQuestion {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = own_theme(cx.global::<Theme>().dark);
        let t = &theme.tokens;
        let held = self.hold.holding(Instant::now());
        self.look_for_more(window, cx);
        let room = room(content_size(window));
        let whole = room.whole;
        self.whole = whole;
        let button = |id: &'static str, control: Control| {
            let here = self.at == control;
            div()
                .id(id)
                .when(held && control == Control::Allow, |d| d.opacity(0.4))
                .a11y_button(control.label())
                .a11y_keyboard(here)
                .h(px(BUTTON))
                .px(px(14.))
                .flex()
                .items_center()
                .rounded(px(5.))
                .border_2()
                .border_color(if here {
                    t.interactive_accent
                } else {
                    t.background_modifier_border
                })
                .cursor_pointer()
                .bg(t.interactive_normal)
                .hover(|s| s.bg(t.interactive_hover))
                .child(control.label())
                .on_click(cx.listener(move |this, event, _, cx| this.clicked(control, event, cx)))
        };
        let name = self.name();
        let folder = elided(&self.folder(), PATH);
        let after = self.after();
        let said = format!(
            "{WARNING}\n{FOLDER_LABEL}: {name}\n{folder}\n{}",
            after.join("\n")
        );
        let more =
            |shown: bool| (div().text_color(t.text_muted)).opacity(if shown { 1. } else { 0. });
        div()
            .id("git-question")
            .a11y_dialog(Some(TITLE.into()), Some(said.into()))
            .key_context("GitQuestion")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _, cx| {
                if restarts_hold(&event.keystroke.key) {
                    this.takes(cx);
                }
            }))
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(GitQuestionEvent::Cancel)))
            .on_action(cx.listener(|this, _: &Activate, _, cx| {
                if this.takes(cx) {
                    this.press(this.at, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &NextControl, _, cx| this.step(cx)))
            .on_action(cx.listener(|this, _: &PreviousControl, _, cx| this.step(cx)))
            .on_mouse_down_out(cx.listener(|this, event: &gpui::MouseDownEvent, _, cx| {
                if event.click_count < 2 && this.takes(cx) {
                    cx.emit(GitQuestionEvent::Cancel);
                }
            }))
            .on_action(cx.listener(|this, _: &ScrollUp, _, cx| this.scroll_by(-60., cx)))
            .on_action(cx.listener(|this, _: &ScrollDown, _, cx| this.scroll_by(60., cx)))
            .mt(px(room.top - TOP))
            .w(px(room.width))
            .when(whole, |d| {
                d.max_h(px(room.height))
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
            })
            .flex()
            .flex_col()
            .gap(px(12.))
            .p(px(16.))
            .bg(t.prompt_background)
            .border_1()
            .border_color(t.prompt_border_color)
            .rounded(px(8.))
            .shadow_lg()
            .font_family(theme.ui_font.clone())
            .font_weight(FontWeight::NORMAL)
            .text_size(px(FONT_UI_SMALL))
            .line_height(px(LINE))
            .text_color(t.text_normal)
            .child(
                div()
                    .flex_none()
                    .text_size(px(15.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(TITLE),
            )
            .when(whole, |d| d.child(more(self.more).flex_none().child(MORE)))
            .child(
                div()
                    .id("git-question-text")
                    .flex_none()
                    .when(!whole, |d| {
                        d.max_h(px(room.height))
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                    })
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(div().flex_none().child(WARNING))
                    .child(
                        div()
                            .flex_none()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(div().text_color(t.text_muted).child(FOLDER_LABEL))
                            .child(
                                div()
                                    .px(px(10.))
                                    .py(px(6.))
                                    .rounded(px(5.))
                                    .border_1()
                                    .border_color(t.background_modifier_border)
                                    .whitespace_normal()
                                    .child(
                                        div()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(SharedString::from(name)),
                                    )
                                    .child(
                                        div()
                                            .text_color(t.text_muted)
                                            .child(SharedString::from(folder)),
                                    ),
                            ),
                    )
                    .children(
                        (after.into_iter())
                            .map(|line| div().flex_none().child(SharedString::from(line))),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_row()
                    .items_center()
                    .when(whole, |d| d.flex_wrap())
                    .gap(px(8.))
                    .when(!whole, |d| d.child(more(self.more).flex_1().child(MORE)))
                    .child(button("git-question-allow", Control::Allow))
                    .child(button("git-question-cancel", Control::Cancel)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A vault whose snippet paints everything one colour still has a
    /// question that can be read.
    #[test]
    fn a_vaults_css_does_not_reach_the_question() {
        let config: scoria_formats::config::AppearanceConfig =
            serde_json::from_str(r##"{"theme": "obsidian", "accentColor": "#262626"}"##).unwrap();
        let sheet = "body { --text-normal: #262626; --prompt-background: #262626; \
                     --interactive-normal: #262626; --font-interface: Webdings; }";
        let theirs = Theme::from_sources(&config, true, &[sheet.to_string()]);
        assert_eq!(theirs.tokens.text_normal, theirs.tokens.prompt_background);
        for dark in [true, false] {
            let own = own_theme(dark);
            let t = &own.tokens;
            let apart = |a: gpui::Hsla, b: gpui::Hsla| (a.l - b.l).abs() > 0.5;
            assert!(apart(t.text_normal, t.prompt_background));
            assert!(apart(t.text_normal, t.interactive_normal));
            assert_eq!(own.ui_font.as_ref(), crate::assets::FONT_FAMILY);
        }
    }

    #[test]
    fn the_keyboard_goes_between_the_two_buttons() {
        assert_eq!(Control::Cancel.other(), Control::Allow);
        assert_eq!(Control::Allow.other(), Control::Cancel);
    }

    #[test]
    fn the_question_stays_in_the_window() {
        let at = |w: f32, h: f32| room(gpui::size(px(w), px(h)));
        let fits = |top, height| Room {
            top,
            width: 480.,
            height,
            whole: false,
        };
        assert_eq!(at(1400., 900.), fits(90., 687.));
        assert_eq!(at(700., 420.), fits(90., 207.));
        // The smallest a vault's window gets.
        let smallest = at(480., 320.);
        assert_eq!(smallest.width, 448.);
        assert!(!smallest.whole);
        // That one zoomed in, and any other size.
        assert!(at(160., 107.).whole);
        for w in 0..60 {
            for h in 0..60 {
                let (w, h) = (w as f32 * 20., h as f32 * 20.);
                let room = at(w, h);
                assert!(room.width <= w);
                let around = if room.whole { 0. } else { AROUND };
                assert!(room.top + around + room.height <= h.max(CLOSE), "{w} {h}");
                assert!(room.whole || room.height >= 4. * LINE, "{w} {h}");
            }
        }
    }

    #[test]
    fn a_long_path_keeps_both_ends() {
        assert_eq!(elided("/a/b", 4), "/a/b");
        let long = format!("/home/{}/vault", "x".repeat(500));
        let short = elided(&long, 40);
        assert!(short.starts_with("/home/x") && short.ends_with("x/vault"));
        assert!(short.chars().count() <= 43);
        // No number is cut in two, wherever the cut falls.
        let hidden = shown(&"a\u{202e}".repeat(40));
        for most in 2..80 {
            let short = elided(&hidden, most);
            let rest = short.replace("‹U+202E›", "").replace(['a', '…', ' '], "");
            assert_eq!(rest, "", "{most}: {short}");
        }
    }
}
