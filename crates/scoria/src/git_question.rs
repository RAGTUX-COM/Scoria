//! The question before Git runs in a vault for the first time on this
//! machine ([`scoria_vault::git_consent`]).
//!
//! It is what stands between a vault somebody sent and that vault's
//! programs, so the vault has no part in how it looks: it is drawn in
//! Scoria's own light or dark colours and font, which no CSS theme, snippet,
//! accent or font setting of the vault changes. The one thing it shows that
//! the vault chose is its folder's path, made plain, and that is the folder
//! the answer is for. The keyboard starts on Cancel, and for a moment no key
//! is taken but Escape: a vault can bind the command that raises this to any
//! key, and an Enter held down or typed for a note is no answer.

use crate::a11y::Accessible;
use crate::open_link::{restarts_hold, shown, Hold, HOLD};
use crate::theme::{Theme, FONT_UI_SMALL};
use gpui::{
    actions, div, prelude::*, px, App, ClickEvent, Context, EventEmitter, FocusHandle, Focusable,
    FontWeight, KeyBinding, SharedString, Window,
};
use scoria_git::Operation;
use scoria_vault::git_consent::Asked;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

actions!(
    git_question,
    [Dismiss, Activate, NextControl, PreviousControl]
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
const SCOPE: &str = "Scoria remembers this for this folder on this computer, whatever its Git configuration says later. It covers the Git commands and, if the vault is set to sync by itself, auto-sync, which then starts. To take it back, run \u{201c}Git: Stop allowing Git in this vault\u{201d}.";

pub struct GitQuestion {
    focus_handle: FocusHandle,
    asked: Option<Asked>,
    then: Option<Operation>,
    /// What Enter and Space press.
    at: Control,
    hold: Hold,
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
            "folder": self.folder(),
            "detail": self.after(),
            "held": self.hold.holding(Instant::now()),
            "buttons": [Control::Allow.label(), Control::Cancel.label()],
            "keyboard": self.at.label(),
        })
    }

    fn step(&mut self, cx: &mut Context<Self>) {
        if self.takes(cx) {
            self.at = self.at.other();
            cx.notify();
        }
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
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = own_theme(cx.global::<Theme>().dark);
        let t = &theme.tokens;
        let held = self.hold.holding(Instant::now());
        let button = |id: &'static str, control: Control| {
            let here = self.at == control;
            div()
                .id(id)
                .when(held && control == Control::Allow, |d| d.opacity(0.4))
                .a11y_button(control.label())
                .a11y_keyboard(here)
                .h(px(30.))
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
        let folder = self.folder();
        let after = self.after();
        let said = format!("{WARNING}\n{FOLDER_LABEL}: {folder}\n{}", after.join("\n"));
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
            .w(px(480.))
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
            .line_height(px(19.))
            .text_color(t.text_normal)
            .child(
                div()
                    .text_size(px(15.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(TITLE),
            )
            .child(WARNING)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(div().text_color(t.text_muted).child(FOLDER_LABEL))
                    .child(
                        div()
                            .id("git-question-folder")
                            .max_h(px(120.))
                            .overflow_y_scroll()
                            .px(px(10.))
                            .py(px(6.))
                            .rounded(px(5.))
                            .border_1()
                            .border_color(t.background_modifier_border)
                            .whitespace_normal()
                            .child(SharedString::from(folder)),
                    ),
            )
            .children((after.into_iter()).map(|line| div().child(SharedString::from(line))))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_end()
                    .gap(px(8.))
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
}
