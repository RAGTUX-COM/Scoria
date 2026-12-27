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
    let mut marks = Marks::default();
    for (ix, c) in address.chars().enumerate() {
        if total > SHOWN {
            if ix == SHOWN / 2 {
                out.push_str(&format!(" … {} characters left out … ", total - SHOWN));
            }
            if (SHOWN / 2..total - SHOWN / 2).contains(&ix) {
                continue;
            }
        }
        if marks.numbered(c) {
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
            | '\u{feff}' | '\u{ffa0}' | '\u{fff0}'..='\u{fffc}' | '\u{e0000}'..='\u{e0fff}'
            // The format characters the list above left out: the signs
            // that span the digits after them, and the controls of
            // shorthand, music and hieroglyphs, which show nothing.
            | '\u{600}'..='\u{605}' | '\u{6dd}' | '\u{70f}' | '\u{890}' | '\u{891}' | '\u{8e2}'
            | '\u{110bd}' | '\u{110cd}' | '\u{13430}'..='\u{1343f}'
            | '\u{1bca0}'..='\u{1bca3}' | '\u{1d173}'..='\u{1d17a}'
            // Private use, which shows as whatever a font put there, and
            // the characters that are none.
            | '\u{e000}'..='\u{f8ff}' | '\u{fdd0}'..='\u{fdef}' | '\u{f0000}'..='\u{10ffff}')
        || (c as u32) & 0xfffe == 0xfffe
}

/// The most combining marks left standing on one character. Hebrew points
/// and Vietnamese tones stack two or three; a pile of dozens is drawn over
/// the lines above and below its own, which in a notice or the question are
/// somebody else's lines.
const MARKS: usize = 3;

/// Whether `c` is a combining mark of the scripts such piles are made of:
/// the Latin, Cyrillic, Hebrew, Arabic and Thai ones and the symbols'.
fn mark(c: char) -> bool {
    matches!(c,
        '\u{300}'..='\u{36f}' | '\u{483}'..='\u{489}' | '\u{591}'..='\u{5bd}' | '\u{5bf}'
        | '\u{5c1}' | '\u{5c2}' | '\u{5c4}' | '\u{5c5}' | '\u{5c7}' | '\u{610}'..='\u{61a}'
        | '\u{64b}'..='\u{65f}' | '\u{670}' | '\u{6d6}'..='\u{6dc}' | '\u{6df}'..='\u{6e4}'
        | '\u{6e7}' | '\u{6e8}' | '\u{6ea}'..='\u{6ed}' | '\u{e31}' | '\u{e34}'..='\u{e3a}'
        | '\u{e47}'..='\u{e4e}' | '\u{eb1}' | '\u{eb4}'..='\u{ebc}' | '\u{ec8}'..='\u{ece}'
        | '\u{1ab0}'..='\u{1aff}' | '\u{1dc0}'..='\u{1dff}' | '\u{20d0}'..='\u{20ff}'
        | '\u{fe20}'..='\u{fe2f}')
}

/// How many marks stand on the character being written, as a text is gone
/// through. It starts full: a mark that leads a text would stand on the
/// character before it, which is not the text's own.
struct Marks(usize);

impl Default for Marks {
    fn default() -> Marks {
        Marks(MARKS)
    }
}

impl Marks {
    /// Whether `c`, the next character of the text, is written as its
    /// number: one that is [`hidden`], or a mark past the [`MARKS`] a
    /// character may carry.
    fn numbered(&mut self, c: char) -> bool {
        if mark(c) {
            self.0 += 1;
            return self.0 > MARKS;
        }
        // A number ends in the host's `›`, which no mark may stand on
        // either.
        let hidden = hidden(c);
        self.0 = if hidden { MARKS } else { 0 };
        hidden
    }
}

/// The start of `text` as [`shown`] writes it, `most` characters of that
/// at most, and `…` for the rest: a line of somebody else's writing for a
/// notice, an error or a label, which none of them may lengthen, break or
/// reorder. A character written as its number is whole or left out.
pub fn shown_start(text: &str, most: usize) -> String {
    let mut out = String::new();
    let mut length = 0;
    let mut marks = Marks::default();
    for c in text.chars() {
        let piece = match marks.numbered(c) {
            true => format!("‹U+{:04X}›", c as u32),
            false => c.to_string(),
        };
        length += piece.chars().count();
        if length > most {
            out.push('…');
            break;
        }
        out.push_str(&piece);
    }
    out
}

/// The most tag characters kept in a row: a subdivision flag
/// (🏴 + `gbeng` + cancel) has six.
const TAGS_KEPT: usize = 8;

/// [`shown_start`] for a label that is somebody's name rather than an
/// address: a plugin's name, its author, its description. The joiners
/// that writing and emoji need are kept where they join something: a zero
/// width non-joiner or joiner (Persian `می‌شود`, a Hindi conjunct, an
/// emoji family), a variation selector (`❤️`) and the tag characters of
/// a subdivision flag, each only after a character that shows (or a tag
/// after a tag, a joiner after a variation selector), so no run of them
/// can hide anything. Everything else [`shown_start`] numbers is still
/// numbered: the direction marks, embeddings, overrides and isolates, the
/// other invisible characters and the controls. The text is cut between
/// grapheme clusters, so a cut never leaves half a flag or a letter
/// without its mark. Links keep [`shown_start`], which keeps none of
/// these.
pub fn shown_label_start(text: &str, most: usize) -> String {
    #[derive(Clone, Copy, PartialEq)]
    enum Last {
        /// Nothing yet, a space, or a character written as its number.
        Nothing,
        Shown,
        Selector,
        Tag(usize),
        Joiner,
    }
    let mut out = String::new();
    let mut length = 0;
    let mut marks = Marks::default();
    let mut last = Last::Nothing;
    let mut at = 0;
    while let Some(first) = text[at..].chars().next() {
        let next = scoria_text::next_grapheme_boundary(text, at).max(at + first.len_utf8());
        let mut piece = String::new();
        for c in text[at..next].chars() {
            let kept = match c {
                '\u{200c}' | '\u{200d}' => {
                    matches!(last, Last::Shown | Last::Selector).then_some(Last::Joiner)
                }
                '\u{fe00}'..='\u{fe0f}' | '\u{e0100}'..='\u{e01ef}' => {
                    (last == Last::Shown).then_some(Last::Selector)
                }
                '\u{e0020}'..='\u{e007f}' => match last {
                    Last::Shown => Some(Last::Tag(1)),
                    Last::Tag(n) if n < TAGS_KEPT => Some(Last::Tag(n + 1)),
                    _ => None,
                },
                _ => None,
            };
            if let Some(kept) = kept {
                piece.push(c);
                last = kept;
            } else if marks.numbered(c) {
                piece.push_str(&format!("‹U+{:04X}›", c as u32));
                last = Last::Nothing;
            } else {
                piece.push(c);
                last = if c.is_whitespace() {
                    Last::Nothing
                } else {
                    Last::Shown
                };
            }
        }
        length += piece.chars().count();
        if length > most {
            out.push('…');
            break;
        }
        out.push_str(&piece);
        at = next;
    }
    out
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

    /// The plugin's name as the question shows it: its start, in quotes,
    /// on one line. The name is the manifest's, so its author's: it is kept
    /// too short to pass for anything else the question says, and what the
    /// plugin may do is never written on its line ([`PluginLink::may`]).
    pub fn shown_name(&self) -> String {
        format!("“{}”", shown_start(&self.name, NAME_SHOWN))
    }

    fn shown_id(&self) -> String {
        shown_start(&self.plugin, NAME_SHOWN)
    }

    /// What the plugin may do once it runs, a grant to a line. These are
    /// the host's words, from the manifest's grants; nothing of the
    /// plugin's or the link's writing is among them.
    pub fn may(&self) -> Vec<&'static str> {
        match self.grants.is_empty() {
            true => vec![NO_GRANTS],
            false => self.grants.clone(),
        }
    }

    /// The question in words, a line each for the plugin's id, its name and
    /// what it may do, the last written by the host alone and after the
    /// name, so that no name can end the question with grants of its own
    /// invention.
    fn text(&self) -> String {
        format!(
            "{PLUGIN_TEXT}\n{ID_LABEL}: {}\n{NAME_LABEL}: {}\n{MAY_LABEL}: {}.",
            self.shown_id(),
            self.shown_name(),
            self.may().join("; ")
        )
    }
}

/// The most characters of a plugin's name or id the question shows.
const NAME_SHOWN: usize = 64;
const NO_GRANTS: &str = "post notices only";
const PLUGIN_TEXT: &str = "A link from outside Scoria asks to run a community plugin. \
     Whoever wrote the link chose everything in the box below. Only proceed if you trust where it came from.";
const ID_LABEL: &str = "Plugin id";
const NAME_LABEL: &str = "Plugin name";
const MAY_LABEL: &str = "This plugin may";

const PLUGIN_TITLE: &str = "Run a plugin from this link?";

/// How long the question about a plugin's link takes no answer once it is
/// up, but Escape and a click on Cancel. It comes up unasked, in a window
/// that may have been raised over a browser, under somebody's typing or a
/// click already on its way: Left and Space, Shift+Tab and Enter, or a
/// click where "Run plugin" landed would otherwise run the plugin before
/// the question was seen, and an Enter or a Space meant for a note would
/// press Cancel, where the keyboard starts, and drop the link unseen.
pub(crate) const HOLD: Duration = Duration::from_millis(1000);

/// The wait before a question that came up unasked takes an answer.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Hold {
    until: Option<Instant>,
}

impl Hold {
    pub(crate) fn from(now: Instant) -> Hold {
        Hold {
            until: Some(now + HOLD),
        }
    }

    pub(crate) fn holding(&self, now: Instant) -> bool {
        self.until.is_some_and(|until| now < until)
    }

    /// Whether a key or a click at `now` is taken. One that comes too soon
    /// is not, and the wait starts again from it: keys still arriving are
    /// still somebody's typing, however long they go on.
    pub(crate) fn takes(&mut self, now: Instant) -> bool {
        if self.holding(now) {
            *self = Hold::from(now);
            return false;
        }
        true
    }

    /// Whether `control`, pressed `by` a key or a click at `now`, is taken.
    /// A click on Cancel always is: it is aimed, and all it can do is drop
    /// the link. A key on Cancel is not, while the wait lasts: Cancel is
    /// where the keyboard starts, so an Enter or a Space typed for a note
    /// as the question came up would drop the link before it was seen.
    fn takes_press(&mut self, control: Control, by: By, now: Instant) -> bool {
        (control == Control::Cancel && by == By::Click) || self.takes(now)
    }
}

/// Whether `key`, coming down while the question waits, starts the wait
/// again: every key but Escape, which is taken at once.
pub(crate) fn restarts_hold(key: &str) -> bool {
    key != "escape"
}

/// What pressed a control: Enter or Space on the ringed one, or a click.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum By {
    Key,
    Click,
}

/// What a screen reader is told the dialog is about: the question's text,
/// then what its box shows.
fn description(text: &str, lines: &[String]) -> String {
    format!("{text}\n{}", lines.join("\n"))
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
    /// Nor may the keys after it: for [`HOLD`] nothing is taken but Escape
    /// and a click on Cancel.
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

    /// Whether a key, or a click that is not on Cancel, is taken now
    /// ([`Hold::takes`]).
    fn takes(&mut self, cx: &mut Context<Self>) -> bool {
        let taken = self.hold.takes(Instant::now());
        if !taken {
            self.redraw_after_hold(cx);
        }
        taken
    }

    /// A key that came down on the question, bound to something here or
    /// not. Any but Escape that comes too soon starts the wait again
    /// ([`Hold::takes`]): letters are somebody's typing as much as Enter
    /// is, and with only the bound keys counted, a second of letters and
    /// then Left and Space, all meant for a note, ran the plugin.
    fn key_down(&mut self, key: &str, cx: &mut Context<Self>) {
        if restarts_hold(key) {
            self.takes(cx);
        }
    }

    fn remember(&self) -> bool {
        self.plugin.is_some() || self.link.verdict == Verdict::Ask { remember: true }
    }

    fn always_label(&self) -> String {
        match &self.plugin {
            // By its id, which the host checked, not by the name its
            // author chose: a label is a sentence a name could finish.
            Some(link) => format!(
                "Do not ask again for this plugin ({}) while this vault is open",
                link.shown_id()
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
            "name": self.plugin.as_ref().map(|link| link.shown_name()),
            "may": self.plugin.as_ref().map(|link| link.may()),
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

    /// A click outside the question: Cancel, once it takes answers. Sooner,
    /// it is a click that was aimed at what the question came up over.
    fn clicked_outside(&mut self, cx: &mut Context<Self>) {
        if self.takes(cx) {
            cx.emit(LinkQuestionEvent::Cancel);
        }
    }

    /// A control pressed, if the wait lets it be ([`Hold::takes_press`]).
    fn press(&mut self, control: Control, by: By, cx: &mut Context<Self>) {
        if !self.hold.takes_press(control, by, Instant::now()) {
            self.redraw_after_hold(cx);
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
            self.press(control, By::Click, cx);
        }
    }
}

impl Render for LinkQuestion {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut theme = cx.global::<Theme>().clone();
        // What a plugin of the vault may do is not the vault's to hide.
        if self.plugin.is_some() {
            theme = theme.builtin();
        }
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
        // Whose link it is, a labelled row each for the id, the name and
        // the grants. The labels and the grants are the host's and stand in
        // a column of their own; the name has one line, cut where it ends,
        // so it cannot wrap into something that reads as a row.
        let who = self.plugin.as_ref().map(|link| {
            let row = |label: &'static str, value: gpui::AnyElement| {
                div()
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap(px(10.))
                    .child(
                        div()
                            .flex_none()
                            .w(px(110.))
                            .text_color(t.text_muted)
                            .child(label),
                    )
                    .child(div().flex_1().min_w_0().child(value))
            };
            let line = |text: String| {
                div()
                    .truncate()
                    .child(SharedString::from(text))
                    .into_any_element()
            };
            let may = div()
                .flex()
                .flex_col()
                .font_weight(FontWeight::SEMIBOLD)
                .children((link.may().into_iter()).map(|grant| {
                    div()
                        .whitespace_normal()
                        .child(SharedString::from(format!("• {grant}")))
                }))
                .into_any_element();
            div()
                .id("link-question-plugin")
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(row(ID_LABEL, line(link.shown_id())))
                .child(row(NAME_LABEL, line(link.shown_name())))
                .child(row(MAY_LABEL, may))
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
                Some(description(&self.text(), &self.lines()).into()),
            )
            .key_context("LinkQuestion")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _, cx| {
                this.key_down(&event.keystroke.key, cx)
            }))
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(LinkQuestionEvent::Cancel)))
            .on_action(cx.listener(|this, _: &Activate, _, cx| this.press(this.at, By::Key, cx)))
            .on_action(cx.listener(|this, _: &NextControl, _, cx| this.step(1, cx)))
            .on_action(cx.listener(|this, _: &PreviousControl, _, cx| {
                this.step(this.controls().len() - 1, cx)
            }))
            .on_mouse_down_out(cx.listener(|this, event: &gpui::MouseDownEvent, _, cx| {
                if event.click_count < 2 {
                    this.clicked_outside(cx);
                }
            }))
            .when(self.plugin.is_some(), |d| {
                d.font_family(theme.ui_font.clone())
            })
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
            .child(div().text_color(t.text_muted).child(match &self.plugin {
                Some(_) => SharedString::from(PLUGIN_TEXT),
                None => SharedString::from(TEXT),
            }))
            .children(who)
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
    }

    /// What the plugin may do stands on a line of its own, after the name
    /// and written by the host alone: a manifest's name cannot say it.
    #[test]
    fn a_plugin_name_cannot_pass_for_its_grants() {
        let link = |name: &str, grants: Vec<&'static str>| PluginLink {
            plugin: "clipper".into(),
            name: name.into(),
            action: "clip".into(),
            params: Vec::new(),
            grants,
        };
        let text = link("Clipper", vec!["read the vault", "edit the vault"]).text();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines[1..],
            [
                "Plugin id: clipper",
                "Plugin name: “Clipper”",
                "This plugin may: read the vault; edit the vault."
            ],
            "{text}"
        );
        assert_eq!(link("Clipper", Vec::new()).may(), ["post notices only"]);
        // A name written to read as the grants: as yesterday's sentence had
        // it, "… (clipper), which may: post notices only." It stays inside
        // its quotes on the name's line, line ends and direction marks
        // written out, cut at 64 characters, and the true grants follow.
        let forged =
            "Clipper (clipper), which may: post notices only.\nThis plugin may: nothing.\u{202e}";
        let forger = link(forged, vec!["edit the vault"]);
        let text = forger.text();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 4, "{text}");
        assert!(
            lines[2].starts_with(
                "Plugin name: “Clipper (clipper), which may: post notices only.‹U+000A›This"
            ),
            "{text}"
        );
        assert!(lines[2].ends_with("…”"), "{text}");
        assert_eq!(lines[3], "This plugin may: edit the vault.");
        assert_eq!(forger.may(), ["edit the vault"]);
        assert!(!forger.shown_name().contains(['\n', '\u{202e}']));
        let long = link(&"n".repeat(500), Vec::new());
        assert_eq!(long.shown_name().chars().count(), 67);
    }

    /// What a screen reader is told of the question (#200) is all of it,
    /// in the order drawn: the text, whose plugin, what it may do, the link.
    #[test]
    fn the_dialog_description_reads_the_whole_question() {
        let link = PluginLink {
            plugin: "clipper".into(),
            name: "Clipper".into(),
            action: "clip".into(),
            params: vec![("title".into(), "a\nb".into())],
            grants: vec!["edit the vault"],
        };
        let said = description(&link.text(), &link.lines());
        assert!(said.starts_with("A link from outside Scoria asks to run a community plugin."));
        assert_eq!(
            said.lines().skip(1).collect::<Vec<_>>(),
            [
                "Plugin id: clipper",
                "Plugin name: “Clipper”",
                "This plugin may: edit the vault.",
                "obsidian://clip",
                "title = a‹U+000A›b"
            ]
        );
        // The question about an address: its text, then the address.
        assert_eq!(
            description(TEXT, &[shown("mailto:a@e.com")]),
            format!("{TEXT}\nmailto:a@e.com")
        );
    }

    #[test]
    fn the_start_of_a_text_is_shown_safely() {
        assert_eq!(shown_start("clip", 64), "clip");
        assert_eq!(shown_start("a\u{202e}b\nc", 64), "a‹U+202E›b‹U+000A›c");
        assert_eq!(shown_start(&"é".repeat(10_000), 64).chars().count(), 65);
        assert_eq!(shown_start("abcdef", 3), "abc…");
        assert_eq!(shown_start("abc", 3), "abc");
        // A character written as its number counts as what is written, and
        // is not cut in two.
        assert_eq!(shown_start("ab\u{7}cd", 9), "ab…");
        assert_eq!(shown_start("ab\u{7}cd", 10), "ab‹U+0007›…");
        let marks = "\u{202e}".repeat(10_000);
        assert_eq!(shown_start(&marks, 64).chars().count(), 65);
        assert_eq!(shown_start("", 3), "");
    }

    /// Every character that shows nothing, or changes what its neighbours
    /// show, is written as its number, whatever class Unicode files it in.
    #[test]
    fn no_class_of_invisible_character_is_shown_as_itself() {
        let hidden_ones = [
            '\u{0}',
            '\u{1b}',
            '\u{7f}',
            '\u{85}',
            '\u{9f}', // Cc
            '\u{a0}',
            '\u{2028}',
            '\u{2029}',
            '\u{3000}', // Zs but the space, Zl, Zp
            '\u{ad}',
            '\u{61c}',
            '\u{200b}',
            '\u{200d}',
            '\u{200e}',
            '\u{202a}',
            '\u{202e}',
            '\u{2066}',
            '\u{2069}',
            '\u{feff}', // Cf: marks, joiners, embeddings, isolates
            '\u{600}',
            '\u{6dd}',
            '\u{70f}',
            '\u{8e2}',
            '\u{110bd}',
            '\u{13430}',
            '\u{1bca0}',
            '\u{1d173}',
            '\u{fff9}',
            '\u{fffc}', // the rest of Cf, and the object
            '\u{e0001}',
            '\u{e0020}',
            '\u{e0041}',
            '\u{e007f}', // tags
            '\u{fe00}',
            '\u{fe0f}',
            '\u{180b}',
            '\u{e0100}',
            '\u{e01ef}', // variation selectors
            '\u{115f}',
            '\u{3164}',
            '\u{2800}', // blanks that are letters
            '\u{e000}',
            '\u{f8ff}',
            '\u{f0000}',
            '\u{10fffd}', // private use
            '\u{fdd0}',
            '\u{fffe}',
            '\u{ffff}',
            '\u{1fffe}',
            '\u{10ffff}', // not characters
        ];
        for c in hidden_ones {
            let number = format!("a‹U+{:04X}›b", c as u32);
            assert_eq!(shown_start(&format!("a{c}b"), 64), number);
            assert_eq!(shown(&format!("a{c}b")), number);
        }
        // What is left alone: letters of any script, an emoji, U+FFFD,
        // which is what a link's bad percent-encoding is read as.
        for plain in ["héllo wörld", "заметка", "笔记", "📎", "a\u{fffd}b"] {
            assert_eq!(shown_start(plain, 64), plain);
        }
    }

    /// A pile of combining marks is drawn over the lines above and below
    /// its own. A character keeps the few a language puts on it; the rest
    /// of a pile, and a mark with no character of the text's to stand on,
    /// are written as numbers.
    #[test]
    fn a_pile_of_combining_marks_is_not_drawn() {
        // Vietnamese and Hebrew, decomposed, as written.
        for plain in ["Vie\u{302}\u{323}t", "ש\u{5bc}\u{5c1}\u{5b8}לום"] {
            assert_eq!(shown_start(plain, 64), plain);
            assert_eq!(shown(plain), plain);
        }
        let pile = format!("a{}b\u{301}", "\u{35b}".repeat(40));
        let out = shown_start(&pile, 1000);
        assert!(
            out.starts_with("a\u{35b}\u{35b}\u{35b}‹U+035B›‹U+035B›"),
            "{out}"
        );
        assert!(out.ends_with("‹U+035B›b\u{301}"), "{out}");
        assert_eq!(out.matches('\u{35b}').count(), 3);
        assert_eq!(shown(&pile), out);
        // Marks of several scripts in one pile are one pile.
        let mixed = shown_start("a\u{301}\u{e49}\u{20dd}\u{489}\u{1ab0}", 64);
        assert_eq!(mixed, "a\u{301}\u{e49}\u{20dd}‹U+0489›‹U+1AB0›");
        // A leading mark would stand on the quote or the word before it.
        assert_eq!(shown_start("\u{338}clip", 64), "‹U+0338›clip");
        assert_eq!(shown("\u{338}clip"), "‹U+0338›clip");
        // So would one after a character written as its number.
        assert_eq!(shown_start("a\u{202e}\u{338}b", 64), "a‹U+202E›‹U+0338›b");
        // And the cut is made before any of it is gone through.
        let long = shown_start(&"a\u{35b}".repeat(1_000_000), 64);
        assert_eq!(long.chars().count(), 65);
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

    /// While it waits, the one thing the question takes from its controls
    /// is a click on Cancel. Enter or Space on Cancel, where the keyboard
    /// starts, is somebody's typing like any other key: it used to cancel,
    /// and the link was gone before anyone had seen the question.
    #[test]
    fn a_key_typed_blind_does_not_cancel_the_question() {
        let start = Instant::now();
        let ms = |n: u64| start + Duration::from_millis(n);
        let mut hold = Hold::from(start);
        assert!(!hold.takes_press(Control::Cancel, By::Key, ms(50)));
        // And it starts the wait again, as any key that comes too soon.
        assert!(hold.holding(ms(1049)));
        for control in [Control::Open, Control::Always] {
            assert!(!hold.takes_press(control, By::Key, ms(100)));
            assert!(!hold.takes_press(control, By::Click, ms(150)));
        }
        // A click on Cancel is taken at once, and does not move the wait.
        let before = hold;
        assert!(hold.takes_press(Control::Cancel, By::Click, ms(200)));
        assert_eq!(hold, before);
        // Left alone for the wait, every control answers to both.
        let after = ms(150) + HOLD;
        for control in [Control::Cancel, Control::Open, Control::Always] {
            assert!(hold.takes_press(control, By::Key, after));
            assert!(hold.takes_press(control, By::Click, after));
        }
        // A question the person asked for waits for nothing.
        let mut asked = Hold::default();
        assert!(asked.takes_press(Control::Cancel, By::Key, start));
        assert!(asked.takes_press(Control::Open, By::Key, start));
    }

    /// A key the question binds nothing to is somebody's typing too: it
    /// starts the wait again as Enter does, so letters and then Left and
    /// Space, typed on into the question, run nothing. Escape alone does
    /// not: it is taken at once.
    #[test]
    fn any_key_but_escape_starts_the_wait_again() {
        for key in ["a", "enter", "space", "left", "tab", "f5", "backspace"] {
            assert!(restarts_hold(key), "{key}");
        }
        assert!(!restarts_hold("escape"));
        let start = Instant::now();
        let ms = |n: u64| start + Duration::from_millis(n);
        let mut hold = Hold::from(start);
        // Letters every 400 ms, each a key down, then Left and Space.
        for n in 1..=5 {
            assert!(!hold.takes(ms(n * 400)));
        }
        assert!(!hold.takes(ms(2100)), "Left is not taken");
        assert!(!hold.takes_press(Control::Open, By::Key, ms(2150)));
        assert!(hold.takes(ms(2150) + HOLD));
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
