//! What becomes of an address a note, a canvas or a bookmark holds when it
//! is opened: [`judge`] says whether it goes to the system at once, after a
//! question, or not at all, and [`LinkQuestion`] is that question.
//!
//! A vault's content may come from someone else, so every such address goes
//! through `Workspace::open_address`, which is the only caller of [`judge`];
//! `clippy.toml` refuses a plain `cx.open_url` anywhere else.
//!
//! The rules and the words are Obsidian 1.15.1's
//! ([[Specification#The question before a link opens another application, 2026-12-25]]).
//!
//! The same question, in other words, is asked of a link coming the other
//! way: an `obsidian://` URI from a web page or another program whose action
//! is a community plugin's ([`PluginLink`]). Those words are Scoria's own;
//! Obsidian runs the plugin's handler without asking.

use crate::a11y::Accessible;
use crate::theme::{Theme, FONT_UI_SMALL};
use gpui::{
    actions, div, prelude::*, px, App, ClickEvent, Context, EventEmitter, FocusHandle, Focusable,
    FontWeight, KeyBinding, SharedString, Window,
};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

/// The schemes that open without a question.
const OPENED: &[&str] = &["http", "https", "obsidian"];

/// The schemes that name no other application: content that would run or
/// show inside the program that opens it. Obsidian does nothing for each of
/// these.
const REFUSED: &[&str] = &[
    "javascript",
    "vbscript",
    "data",
    "blob",
    "about",
    "view-source",
    "chrome",
    "app",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Open,
    /// `remember` is whether the question offers to always open the scheme.
    Ask {
        remember: bool,
    },
    Refuse,
}

/// An address as it would be opened, and what to do about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Judged {
    /// The address as a browser writes it, which is the text that was
    /// judged, is shown and is handed over, so that none of the three can
    /// differ from the others. For a refused one, what was written.
    pub url: String,
    /// In lower case; empty for an address no scheme can be read from.
    pub scheme: String,
    pub verdict: Verdict,
}

/// Decides what opening `written` does. `always` answers for the schemes a
/// person chose never to be asked about again.
///
/// The address is read once, by the parser browsers share, which folds the
/// scheme's case and drops the tabs, line ends and leading spaces that
/// could hide it. What it cannot read as an absolute address (`//host/x`,
/// `\\server\share`, `example.com`, `javascript%3A…`) is refused, as
/// Obsidian refuses it: no system opens that as a link. Anything readable
/// that is on neither list is asked about.
pub fn judge(written: &str, always: impl Fn(&str) -> bool) -> Judged {
    let Ok(url) = gpui::http_client::Url::parse(written) else {
        return Judged {
            url: written.to_string(),
            scheme: String::new(),
            verdict: Verdict::Refuse,
        };
    };
    let scheme = url.scheme().to_string();
    if REFUSED.contains(&scheme.as_str()) {
        return Judged {
            url: written.to_string(),
            scheme,
            verdict: Verdict::Refuse,
        };
    }
    // Written plainly, the scheme is the text's own start. One that had to
    // be cleaned up first is a disguise or an accident; either way a person
    // looks at it, whatever was chosen for the scheme.
    let plain = written
        .get(..scheme.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(&scheme))
        && written.as_bytes().get(scheme.len()) == Some(&b':');
    // A single letter is a Windows drive. That and `file:` can start a
    // program, which Obsidian asks about even when `file` is always opened,
    // so here neither can be.
    let remember = plain && scheme != "file" && scheme.len() > 1;
    let verdict = if plain && OPENED.contains(&scheme.as_str()) || remember && always(&scheme) {
        Verdict::Open
    } else {
        Verdict::Ask { remember }
    };
    Judged {
        url: url.to_string(),
        scheme,
        verdict,
    }
}

/// The most characters of an address the question lays out. A longer one
/// keeps its start and its end, with the number left out between them.
const SHOWN: usize = 8000;

/// `address` with every character that shows nothing, or that changes how
/// its neighbours are shown, written as its number: controls, the
/// bidirectional marks, joiners, blanks other than the space.
pub fn shown(address: &str) -> String {
    let total = address.chars().count();
    let mut out = String::new();
    for (ix, c) in address.chars().enumerate() {
        if total > SHOWN {
            if ix == SHOWN / 2 {
                out.push_str(&format!(" … {} characters left out … ", total - SHOWN));
            }
            if (SHOWN / 2..total - SHOWN / 2).contains(&ix) {
                continue;
            }
        }
        if hidden(c) {
            out.push_str(&format!("‹U+{:04X}›", c as u32));
        } else {
            out.push(c);
        }
    }
    out
}

fn hidden(c: char) -> bool {
    c.is_control()
        || (c.is_whitespace() && c != ' ')
        || matches!(c,
            '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}'
            | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}' | '\u{2800}' | '\u{3164}' | '\u{fe00}'..='\u{fe0f}'
            | '\u{feff}' | '\u{ffa0}' | '\u{fff0}'..='\u{fffb}' | '\u{e0000}'..='\u{e0fff}')
}

/// What a refused address says: Obsidian's words for one it cannot read
/// (it says nothing for `javascript:` and its like).
pub fn refusal(address: &str) -> String {
    let mut text = shown(address);
    if text.chars().count() > 120 {
        text = text.chars().take(119).chain(['…']).collect();
    }
    format!("Cannot open location “{text}”")
}

actions!(
    link_question,
    [Dismiss, Activate, NextControl, PreviousControl]
);

pub fn bind_keys(cx: &mut App) {
    let ctx = Some("LinkQuestion");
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

pub enum LinkQuestionEvent {
    /// "Open Link", with the scheme when the box was ticked.
    Open {
        url: String,
        always: Option<String>,
    },
    /// "Run plugin", of a [`PluginLink`], and whether the box was ticked.
    Run {
        always: bool,
    },
    Cancel,
}

/// A link from outside the app that would run a community plugin's handler:
/// what the question shows of it. Every part but `grants` is somebody
/// else's writing, the plugin's name included.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginLink {
    /// The plugin's id and its manifest's name.
    pub plugin: String,
    pub name: String,
    pub action: String,
    pub params: Vec<(String, String)>,
    /// What the plugin's manifest lets it do once it runs.
    pub grants: Vec<&'static str>,
}

impl PluginLink {
    /// The link as the question lays it out: the action, then a line for
    /// each parameter, every character that shows nothing written as its
    /// number so that no value can pass for a second line or hide its end.
    /// Past [`SHOWN`] characters the rest is counted, not shown.
    pub fn lines(&self) -> Vec<String> {
        let mut lines = vec![format!("obsidian://{}", shown(&self.action))];
        let mut left = SHOWN;
        for (ix, (key, value)) in self.params.iter().enumerate() {
            let line = format!("{} = {}", shown(key), shown(value));
            let length = line.chars().count();
            if length > left {
                let bytes: usize = (self.params[ix..].iter())
                    .map(|(k, v)| k.len() + v.len())
                    .sum();
                lines.push(format!(
                    "… and {} more, {bytes} bytes, not shown",
                    self.params.len() - ix
                ));
                break;
            }
            left -= length;
            lines.push(line);
        }
        lines
    }

    fn text(&self) -> String {
        let may = match self.grants.is_empty() {
            true => "post notices only".to_string(),
            false => self.grants.join(", "),
        };
        format!(
            "A link from outside Scoria asks to run the community plugin {} ({}), which may: {may}. \
             Whoever wrote the link chose everything below. Only proceed if you trust where it came from.",
            shown(&self.name),
            self.plugin
        )
    }
}

const PLUGIN_TITLE: &str = "Run a plugin from this link?";

/// How long the question about a plugin's link takes no answer but Cancel
/// once it is up. It comes up unasked, in a window that may have been
/// raised over a browser, under somebody's typing or a click already on its
/// way: Left and Space, Shift+Tab and Enter, or a click where "Run plugin"
/// landed would otherwise run the plugin before the question was seen.
const HOLD: Duration = Duration::from_millis(1000);

/// The wait before a question that came up unasked takes an answer.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Hold {
    until: Option<Instant>,
}

impl Hold {
    fn from(now: Instant) -> Hold {
        Hold {
            until: Some(now + HOLD),
        }
    }

    fn holding(&self, now: Instant) -> bool {
        self.until.is_some_and(|until| now < until)
    }

    /// Whether a key or a click at `now` is taken. One that comes too soon
    /// is not, and the wait starts again from it: keys still arriving are
    /// still somebody's typing, however long they go on.
    fn takes(&mut self, now: Instant) -> bool {
        if self.holding(now) {
            *self = Hold::from(now);
            return false;
        }
        true
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Control {
    Always,
    Open,
    Cancel,
}

const TITLE: &str = "Open external link?";
const TEXT: &str = "This link will open an external application outside of Scoria. Only proceed if you trust the source of this link.";

pub struct LinkQuestion {
    focus_handle: FocusHandle,
    link: Judged,
    /// Set while the question is about a link that runs a plugin, not one
    /// that opens another application.
    plugin: Option<PluginLink>,
    ticked: bool,
    /// What Enter and Space press.
    at: Control,
    /// Set by a question that came up unasked ([`HOLD`]).
    hold: Hold,
}

impl EventEmitter<LinkQuestionEvent> for LinkQuestion {}

impl Focusable for LinkQuestion {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl LinkQuestion {
    pub fn new(cx: &mut Context<Self>) -> LinkQuestion {
        LinkQuestion {
            focus_handle: cx.focus_handle(),
            link: Judged {
                url: String::new(),
                scheme: String::new(),
                verdict: Verdict::Refuse,
            },
            plugin: None,
            ticked: false,
            at: Control::Cancel,
            hold: Hold::default(),
        }
    }

    /// Asks whether a link may run a plugin, with the box clear and the
    /// keyboard on Cancel: the question comes up unasked, perhaps under
    /// somebody's typing, and an Enter meant for a note must not answer it.
    /// Nor may the keys after it: for [`HOLD`] nothing but Cancel is taken.
    #[cfg_attr(not(feature = "plugins"), allow(dead_code))]
    pub fn open_plugin(&mut self, link: PluginLink, cx: &mut Context<Self>) {
        self.plugin = Some(link);
        self.ticked = false;
        self.at = Control::Cancel;
        self.hold = Hold::from(Instant::now());
        self.redraw_after_hold(cx);
        cx.notify();
    }

    /// Asks about `link`, with the box clear and the keyboard on Cancel.
    pub fn open(&mut self, link: Judged, cx: &mut Context<Self>) {
        self.link = link;
        self.plugin = None;
        self.ticked = false;
        self.at = Control::Cancel;
        // This one answers the person's own click on a link.
        self.hold = Hold::default();
        cx.notify();
    }

    /// Draws the question again once the wait is over, so that what could
    /// not be pressed stops looking so.
    fn redraw_after_hold(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(HOLD + Duration::from_millis(20))
                .await;
            this.update(cx, |_, cx| cx.notify()).ok();
        })
        .detach();
    }

    /// Whether a key or a click that is not Cancel's is taken now
    /// ([`Hold::takes`]).
    fn takes(&mut self, cx: &mut Context<Self>) -> bool {
        let taken = self.hold.takes(Instant::now());
        if !taken {
            self.redraw_after_hold(cx);
        }
        taken
    }

    fn remember(&self) -> bool {
        self.plugin.is_some() || self.link.verdict == Verdict::Ask { remember: true }
    }

    fn always_label(&self) -> String {
        match &self.plugin {
            Some(link) => format!(
                "Do not ask again for {} while this vault is open",
                shown(&link.name)
            ),
            None => format!("Always open {}:// links", self.link.scheme),
        }
    }

    fn title(&self) -> &'static str {
        match self.plugin {
            Some(_) => PLUGIN_TITLE,
            None => TITLE,
        }
    }

    fn text(&self) -> String {
        match &self.plugin {
            Some(link) => link.text(),
            None => TEXT.to_string(),
        }
    }

    /// The lines of the box that shows what is asked about.
    fn lines(&self) -> Vec<String> {
        match &self.plugin {
            Some(link) => link.lines(),
            None => vec![shown(&self.link.url)],
        }
    }

    fn open_label(&self) -> &'static str {
        match self.plugin {
            Some(_) => "Run plugin",
            None => "Open Link",
        }
    }

    fn controls(&self) -> &'static [Control] {
        if self.remember() {
            &[Control::Always, Control::Open, Control::Cancel]
        } else {
            &[Control::Open, Control::Cancel]
        }
    }

    pub fn describe(&self) -> Value {
        json!({
            "title": self.title(),
            "text": self.text(),
            "link": self.lines().join("\n"),
            "plugin": self.plugin.as_ref().map(|link| link.plugin.clone()),
            "checkbox": self.remember().then(|| self.always_label()),
            "checked": self.ticked,
            "held": self.hold.holding(Instant::now()),
            "buttons": [self.open_label(), "Cancel"],
            "keyboard": match self.at {
                Control::Always => "checkbox",
                Control::Open => self.open_label(),
                Control::Cancel => "Cancel",
            },
        })
    }

    fn step(&mut self, by: usize, cx: &mut Context<Self>) {
        if !self.takes(cx) {
            return;
        }
        let controls = self.controls();
        let at = controls.iter().position(|c| *c == self.at).unwrap_or(0);
        self.at = controls[(at + by) % controls.len()];
        cx.notify();
    }

    fn press(&mut self, control: Control, cx: &mut Context<Self>) {
        if control != Control::Cancel && !self.takes(cx) {
            return;
        }
        match control {
            Control::Always => {
                self.ticked = !self.ticked;
                self.at = Control::Always;
                cx.notify();
            }
            Control::Open if self.plugin.is_some() => cx.emit(LinkQuestionEvent::Run {
                always: self.ticked,
            }),
            Control::Open => cx.emit(LinkQuestionEvent::Open {
                url: self.link.url.clone(),
                always: (self.ticked && self.remember()).then(|| self.link.scheme.clone()),
            }),
            Control::Cancel => cx.emit(LinkQuestionEvent::Cancel),
        }
    }

    /// A click on a control. The second click of a double click on the
    /// link itself lands on whatever the question put under the pointer,
    /// and answers nothing.
    fn clicked(&mut self, control: Control, event: &ClickEvent, cx: &mut Context<Self>) {
        if event.click_count() < 2 || control == Control::Always {
            self.press(control, cx);
        }
    }
}

impl Render for LinkQuestion {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let t = &theme.tokens;
        let ring = |on: bool, off: gpui::Hsla| {
            if on {
                t.interactive_accent
            } else {
                off
            }
        };
        let held = self.hold.holding(Instant::now());
        let button = |id: &'static str, label: &'static str, control: Control| {
            div()
                .id(id)
                .when(held && control != Control::Cancel, |d| d.opacity(0.4))
                .a11y_button(label)
                .a11y_keyboard(self.at == control)
                .h(px(30.))
                .px(px(14.))
                .flex()
                .items_center()
                .rounded(px(5.))
                .border_2()
                .border_color(ring(self.at == control, t.background_modifier_border))
                .cursor_pointer()
                .text_size(px(FONT_UI_SMALL))
                .bg(t.interactive_normal)
                .hover(|s| s.bg(t.interactive_hover))
                .text_color(t.text_normal)
                .child(label)
                .on_click(cx.listener(move |this, event, _, cx| this.clicked(control, event, cx)))
        };
        let always = self.remember().then(|| {
            let label = self.always_label();
            div()
                .id("link-question-always")
                .when(held, |d| d.opacity(0.4))
                .a11y_toggle_button(label.clone(), self.ticked)
                .a11y_keyboard(self.at == Control::Always)
                .flex()
                .items_center()
                .gap(px(8.))
                .p(px(2.))
                .rounded(px(5.))
                .border_2()
                .border_color(ring(self.at == Control::Always, gpui::transparent_black()))
                .cursor_pointer()
                .text_size(px(FONT_UI_SMALL))
                .text_color(t.text_normal)
                .child(
                    div()
                        .flex_none()
                        .size(px(16.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(4.))
                        .border_1()
                        .border_color(t.text_muted)
                        .when(self.ticked, |d| {
                            d.bg(t.interactive_accent).child(crate::assets::icon(
                                "check",
                                12.,
                                t.text_on_accent,
                            ))
                        }),
                )
                // A plugin's name is as long as its author made it: the
                // label wraps inside the question.
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .whitespace_normal()
                        .child(SharedString::from(label)),
                )
                .on_click(
                    cx.listener(|this, event, _, cx| this.clicked(Control::Always, event, cx)),
                )
        });
        div()
            .id("link-question")
            // The question holds the keyboard itself and rings one of its
            // controls: the dialog is the focused node and the ringed
            // control is told as the focus. The address is part of what is
            // asked, so it is said with the text. A link that runs a
            // plugin is asked about in other words and shown a parameter to
            // a line: the dialog says those, not the external link's.
            .a11y_dialog(
                Some(self.title().into()),
                Some(format!("{}\n{}", self.text(), self.lines().join("\n")).into()),
            )
            .key_context("LinkQuestion")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(LinkQuestionEvent::Cancel)))
            .on_action(cx.listener(|this, _: &Activate, _, cx| this.press(this.at, cx)))
            .on_action(cx.listener(|this, _: &NextControl, _, cx| this.step(1, cx)))
            .on_action(cx.listener(|this, _: &PreviousControl, _, cx| {
                this.step(this.controls().len() - 1, cx)
            }))
            .on_mouse_down_out(cx.listener(|_, event: &gpui::MouseDownEvent, _, cx| {
                if event.click_count < 2 {
                    cx.emit(LinkQuestionEvent::Cancel);
                }
            }))
            .w(px(480.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .p_4()
            .bg(t.prompt_background)
            .border_1()
            .border_color(t.prompt_border_color)
            .rounded_lg()
            .shadow_lg()
            .text_size(px(FONT_UI_SMALL))
            .text_color(t.text_normal)
            .child(
                div()
                    .text_size(px(15.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.title()),
            )
            .child(
                div()
                    .text_color(t.text_muted)
                    .child(SharedString::from(self.text())),
            )
            .child(
                div()
                    .id("link-question-address")
                    .max_h(px(200.))
                    .overflow_y_scroll()
                    .px(px(10.))
                    .py(px(6.))
                    .rounded(px(5.))
                    .border_1()
                    .border_color(t.background_modifier_border)
                    .whitespace_normal()
                    .children(
                        (self.lines().into_iter())
                            .map(|line| div().child(SharedString::from(line))),
                    ),
            )
            .children(always)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_end()
                    .gap(px(8.))
                    .child(button(
                        "link-question-open",
                        self.open_label(),
                        Control::Open,
                    ))
                    .child(button("link-question-cancel", "Cancel", Control::Cancel)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A link that runs a plugin is laid out a parameter to a line, and
    /// nothing in a value can pass for another line or hide what follows.
    #[test]
    fn a_plugin_link_is_shown_a_parameter_to_a_line() {
        let link = |params: &[(&str, &str)]| PluginLink {
            plugin: "clipper".into(),
            name: "Clipper".into(),
            action: "clip".into(),
            params: (params.iter())
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            grants: vec!["edit the vault"],
        };
        assert_eq!(link(&[]).lines(), ["obsidian://clip"]);
        assert_eq!(
            link(&[("title", "a b"), ("x", "1\ny = 2"), ("z", "\u{202e}txt")]).lines(),
            [
                "obsidian://clip",
                "title = a b",
                "x = 1‹U+000A›y = 2",
                "z = ‹U+202E›txt"
            ]
        );
        // Past what the question lays out, the rest is counted.
        let big = "v".repeat(5000);
        let lines = link(&[("a", &big), ("b", &big), ("c", "1")]).lines();
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[2], "… and 2 more, 5003 bytes, not shown");
        let text = link(&[]).text();
        assert!(
            text.contains("Clipper (clipper), which may: edit the vault."),
            "{text}"
        );
        let none = PluginLink {
            grants: Vec::new(),
            ..link(&[])
        };
        assert!(none.text().contains("which may: post notices only."));
    }

    /// A question that came up unasked takes no key and no click but
    /// Cancel's for a moment, and for as long after as they keep coming.
    #[test]
    fn a_question_nobody_asked_for_waits_before_it_takes_an_answer() {
        let start = Instant::now();
        let ms = |n: u64| start + Duration::from_millis(n);
        // One the person asked for by clicking a link waits for nothing.
        let mut none = Hold::default();
        assert!(!none.holding(start) && none.takes(start));
        // Left and Space typed blind as the question comes up: neither.
        let mut hold = Hold::from(start);
        assert!(hold.holding(ms(0)) && hold.holding(ms(999)));
        assert!(!hold.takes(ms(100)));
        assert!(!hold.takes(ms(250)));
        // Each key too soon starts the wait again, so typing that goes on
        // past the first second is still not an answer.
        assert!(!hold.takes(ms(1200)));
        assert!(!hold.takes(ms(2100)));
        assert!(hold.holding(ms(3099)));
        // Left alone for the whole wait, it answers.
        assert!(!hold.holding(ms(3100)));
        assert!(hold.takes(ms(3100)));
        assert!(hold.takes(ms(3101)));
        let mut hold = Hold::from(start);
        assert!(hold.takes(start + HOLD));
        assert!(HOLD >= Duration::from_millis(500));
    }

    const ASK: Verdict = Verdict::Ask { remember: true };
    const ASK_EACH_TIME: Verdict = Verdict::Ask { remember: false };

    fn verdict(address: &str) -> Verdict {
        judge(address, |_| false).verdict
    }

    /// The addresses of `external-link-question.mjs` and `link-menu-rows.mjs`
    /// with what Obsidian did for each.
    #[test]
    fn the_schemes_are_answered_as_obsidian_answers_them() {
        for open in [
            "http://e.com/",
            "https://e.com",
            "HTTPS://e.com/up",
            "https:e.com/ns",
            "https://a.com@e.com/",
            "obsidian://open?file=Other",
            "OBSIDIAN://open?file=Other",
        ] {
            assert_eq!(verdict(open), Verdict::Open, "{open}");
        }
        for ask in [
            "mailto:a@e.com",
            "MAILTO:a@e.com",
            "tel:+123",
            "ftp://e.com/x",
            "foo:bar",
            "ws://e.com/",
            "smb://server/share",
            "ms-settings:x",
            "web+foo:bar",
            "obsidian-x:bar",
            "httpsx://e.com",
        ] {
            assert_eq!(verdict(ask), ASK, "{ask}");
        }
        for refused in [
            "javascript:alert(1)",
            "data:text/plain,hi",
            "DATA:text/html,hi",
            "vbscript:msgbox(1)",
            "blob:https://e.com/x",
            "about:blank",
            "view-source:https://e.com/",
            "chrome://version",
            "app://obsidian.md/index.html",
            "http:",
            "1foo:bar",
            "",
        ] {
            assert_eq!(verdict(refused), Verdict::Refuse, "{refused}");
        }
    }

    /// No spelling of a refused scheme gets as far as a question.
    #[test]
    fn a_disguised_script_is_still_refused() {
        for js in [
            "JavaScript:alert(1)",
            " javascript:alert(1)",
            "\n\t javascript:alert(1)",
            "\u{1}javascript:alert(1)",
            "\0javascript:alert(1)",
            "java\tscript:alert(1)",
            "java\nscript:alert(1)",
            "java\r\nscript:alert(1)",
            "javascript\t:alert(1)",
            "j\ta\nv\ra\tscript:alert(1)",
            "javascript%3Aalert(1)",
            "javascript%3aalert(1)",
            "java%09script:alert(1)",
            "%6aavascript:alert(1)",
            "&#106;avascript:alert(1)",
            "\u{a0}javascript:alert(1)",
            "\u{feff}javascript:alert(1)",
            "\u{202e}javascript:alert(1)",
            "java\u{200b}script:alert(1)",
            "java\u{ad}script:alert(1)",
            "javascript\u{ff1a}alert(1)",
            "\u{ff4a}avascript:alert(1)",
        ] {
            assert_eq!(verdict(js), Verdict::Refuse, "{js:?}");
        }
    }

    /// A scheme that opens at once, or was chosen to, has to be written as
    /// one: hidden characters in or before it bring the question back, with
    /// no box to tick.
    #[test]
    fn a_disguised_scheme_is_asked_about_whatever_was_chosen() {
        for odd in [
            " https://e.com/",
            "\u{1}https://e.com/",
            "htt\tps://e.com/",
            "https\n://e.com/",
            "mail\tto:a@e.com",
            "\tmailto:a@e.com",
        ] {
            assert_eq!(judge(odd, |_| true).verdict, ASK_EACH_TIME, "{odd:?}");
        }
        // After the scheme they hide nothing: the address opened is clean.
        let judged = judge("https://e.com/a\n b ", |_| false);
        assert_eq!(judged.verdict, Verdict::Open);
        assert_eq!(judged.url, "https://e.com/a%20b");
    }

    /// Text with no address in it goes nowhere: a path or a host the
    /// system might make something of is not a link.
    #[test]
    fn what_is_no_absolute_address_is_refused() {
        for path in [
            "//e.com/x",
            "/etc/passwd",
            "../x.sh",
            "x.sh",
            "e.com",
            "www.e.com/x",
            "\\\\server\\share\\x.exe",
            "foo%3Abar",
            "https%3A//e.com",
            ":foo",
            "-x",
        ] {
            assert_eq!(judge(path, |_| true).verdict, Verdict::Refuse, "{path}");
        }
    }

    /// Files are asked about every time, `Always open` or not.
    #[test]
    fn files_and_windows_drives_are_never_remembered() {
        for file in [
            "file:///tmp/x.sh",
            "FILE:///tmp/x",
            "file://server/share",
            "file:x",
            "file:\\\\server\\share",
            "C:\\x.exe",
            "C:/x.exe",
            "c:x.exe",
        ] {
            assert_eq!(judge(file, |_| true).verdict, ASK_EACH_TIME, "{file}");
        }
    }

    #[test]
    fn a_chosen_scheme_opens_and_another_still_asks() {
        let mail = |s: &str| s == "mailto";
        assert_eq!(judge("mailto:a@e.com", mail).verdict, Verdict::Open);
        assert_eq!(judge("MAILTO:a@e.com", mail).verdict, Verdict::Open);
        assert_eq!(judge("tel:+1", mail).verdict, ASK);
        assert_eq!(
            judge("javascript:alert(1)", |_| true).verdict,
            Verdict::Refuse
        );
    }

    /// The text opened is the text judged and shown.
    #[test]
    fn the_address_handed_over_is_the_one_that_was_read() {
        let judged = judge("FOO:a\u{202e}gpj\u{7}.exe", |_| false);
        assert_eq!(judged.url, "foo:a%E2%80%AEgpj%07.exe");
        assert_eq!(judged.scheme, "foo");
        assert_eq!(shown(&judged.url), judged.url);
        assert_eq!(
            judge("https://\u{430}pple.com/", |_| false).url,
            "https://xn--pple-43d.com/"
        );
        assert_eq!(
            judge("https:\\\\e.com\\x", |_| false).url,
            "https://e.com/x"
        );
    }

    #[test]
    fn hidden_characters_are_shown_as_their_numbers() {
        assert_eq!(
            shown("a\u{202e}b\u{7}c\u{200b}d\ne\u{a0}f g"),
            "a‹U+202E›b‹U+0007›c‹U+200B›d‹U+000A›e‹U+00A0›f g"
        );
        assert_eq!(shown("mailto:é@e.com"), "mailto:é@e.com");
    }

    #[test]
    fn a_long_address_is_whole_and_an_endless_one_says_what_is_left_out() {
        let long = format!("foo:{}", "x".repeat(3000));
        assert_eq!(shown(&long), long);
        let endless = format!("foo:{}end", "x".repeat(100_000));
        let text = shown(&endless);
        assert!(text.starts_with("foo:xxx") && text.ends_with("xxxend"));
        assert!(text.contains(" … 92007 characters left out … "), "{text}");
        assert!(text.chars().count() < SHOWN + 60);
    }

    #[test]
    fn a_refusal_is_one_short_line() {
        assert_eq!(
            refusal("java\tscript:x"),
            "Cannot open location “java‹U+0009›script:x”"
        );
        assert!(refusal(&"x".repeat(9000)).chars().count() < 160);
    }
}
