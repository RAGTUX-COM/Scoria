//! A list to pick one thing out of: the template chooser, for now.
//!
//! Obsidian's `insert-template` opens a suggester over the template
//! folder's notes, by basename and sorted, with the placeholder
//! `Type name of a template...` (see
//! [[Specification#Observed templates behavior, Obsidian 1.14.4]]). This is
//! that, kept separate from the quick switcher because it picks from a
//! given list rather than from the vault.

use crate::a11y::{Accessible, ListFocus};
use crate::text_input::{InputEvent, TextInput};
use crate::theme::Theme;
use gpui::{
    div, prelude::*, px, uniform_list, App, Context, Entity, EventEmitter, FocusHandle, Focusable,
    FontWeight, HighlightStyle, ScrollStrategy, SharedString, StyledText, Subscription,
    UniformListScrollHandle, Window,
};
use scoria_search::fuzzy_match;
use serde_json::{json, Value};
use std::ops::Range;

/// One thing that can be picked.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Row {
    /// What the row reads, and what the query matches.
    pub label: String,
    /// What the pick means; a vault path for the template chooser.
    pub value: String,
    /// A tag at the row's right end, Obsidian's `span.flair.mod-pop`:
    /// "Active" on the theme the "Change theme..." list is already on.
    pub flair: Option<String>,
}

/// How many rows a list shows at most. Obsidian 1.15.1's suggesters stop at
/// the first hundred matches: the template picker over 105 templates listed
/// `T001` to `T100`, and the palette and "Add a command..." a hundred of the
/// 204 commands, scrolling to the end adding none
/// (`2026-12-25-suggester-wrap-command-icons.json`, `s01`).
pub const MAX_ROWS: usize = 100;

/// The row Down (`forward`) or Up selects from `selected` in a list of
/// `count`: the next or the one before, and round the ends, Up from the
/// first row going to the last and Down from the last to the first, as in
/// every suggester of Obsidian 1.15.1 (the template picker, the quick
/// switcher, the palette and "Add a command...", same results, `s01`).
/// `None` in an empty list.
pub fn wrapped(selected: usize, count: usize, forward: bool) -> Option<usize> {
    if count == 0 {
        return None;
    }
    let selected = selected.min(count - 1);
    Some(if forward {
        (selected + 1) % count
    } else {
        selected.checked_sub(1).unwrap_or(count - 1)
    })
}

pub enum ChooserEvent {
    Chosen(String),
    Close,
}

struct Match {
    row: Row,
    ranges: Vec<Range<usize>>,
}

pub struct Chooser {
    input: Entity<TextInput>,
    rows: Vec<Row>,
    matches: Vec<Match>,
    selected: usize,
    /// What the list says when it is empty, which is how a template folder
    /// that is unset or has nothing in it is reported.
    empty: SharedString,
    scroll: UniformListScrollHandle,
    /// The highlighted row, as the field tells it to assistive technology.
    a11y: ListFocus,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<ChooserEvent> for Chooser {}

impl Focusable for Chooser {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl Chooser {
    pub fn new(cx: &mut Context<Self>) -> Chooser {
        let a11y = ListFocus::default();
        let input = cx.new(|cx| {
            let mut input = TextInput::new("", cx);
            input.set_a11y_list(a11y.clone());
            input
        });
        let subscriptions =
            vec![
                cx.subscribe(&input, |this, _, event: &InputEvent, cx| match event {
                    InputEvent::Changed => this.refresh(cx),
                    InputEvent::Submit => this.choose(cx),
                    InputEvent::Cancel => cx.emit(ChooserEvent::Close),
                    InputEvent::Up => this.step(false, cx),
                    InputEvent::Down => this.step(true, cx),
                }),
            ];
        Chooser {
            input,
            rows: Vec::new(),
            matches: Vec::new(),
            selected: 0,
            empty: "Nothing to choose".into(),
            scroll: UniformListScrollHandle::new(),
            a11y,
            _subscriptions: subscriptions,
        }
    }

    /// Shows the list and focuses the query.
    pub fn open(
        &mut self,
        rows: Vec<Row>,
        placeholder: &str,
        empty: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.rows = rows;
        self.empty = empty.into();
        self.input.update(cx, |i, cx| {
            i.set_placeholder(placeholder);
            i.set_text("", cx);
        });
        window.focus(&self.input.focus_handle(cx), cx);
        self.refresh(cx);
    }

    /// Types `query` and submits it, for `--template`: the same path a
    /// keystroke takes, so a screenshot run exercises the real matching.
    pub fn pick(&mut self, query: &str, cx: &mut Context<Self>) {
        self.input.update(cx, |i, cx| i.set_text(query, cx));
        self.refresh(cx);
        if self.matches.is_empty() {
            // Nothing to wait at the list for: a run from the command line
            // has no one to press Escape.
            cx.emit(ChooserEvent::Close);
        }
        self.choose(cx);
    }

    /// What the chooser is showing, for the control socket's state dump. The
    /// list has no error line of its own, so `error` carries the message that
    /// stands in for the rows when nothing matches, which is the only thing a
    /// caller could otherwise not see.
    pub fn describe(&self, rows: usize, cx: &App) -> Value {
        let total = self.matches.len();
        let shown: Vec<&str> = self
            .matches
            .iter()
            .take(rows)
            .map(|m| m.row.label.as_str())
            .collect();
        json!({
            "query": self.input.read(cx).text(),
            "selected": self.selected,
            "rows": shown,
            "rows_total": if total > shown.len() { Some(total) } else { None },
            "error": if total == 0 { Some(&self.empty) } else { None },
        })
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let query = self.input.read(cx).text().trim().to_string();
        let mut scored: Vec<(f64, Match)> = Vec::new();
        for row in &self.rows {
            if query.is_empty() {
                scored.push((
                    0.,
                    Match {
                        row: row.clone(),
                        ranges: Vec::new(),
                    },
                ));
                continue;
            }
            if let Some(m) = fuzzy_match(&query, &row.label) {
                scored.push((
                    m.score,
                    Match {
                        row: row.clone(),
                        ranges: m.ranges,
                    },
                ));
            }
        }
        if !query.is_empty() {
            scored.sort_by(|a, b| {
                b.0.partial_cmp(&a.0)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| a.1.row.label.cmp(&b.1.row.label))
            });
        }
        self.matches = scored.into_iter().take(MAX_ROWS).map(|(_, m)| m).collect();
        self.selected = 0;
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        cx.notify();
    }

    /// Down (`forward`) or Up: the next row or the one before, round the
    /// ends ([`wrapped`]).
    fn step(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Some(next) = wrapped(self.selected, self.matches.len(), forward) else {
            return;
        };
        self.selected = next;
        self.scroll
            .scroll_to_item(self.selected, ScrollStrategy::Center);
        cx.notify();
    }

    /// Enter or a click: the selected row is the pick. With nothing listed
    /// the list stays as it is, the message standing in for the rows, until
    /// Escape or a press outside closes it.
    fn choose(&mut self, cx: &mut Context<Self>) {
        if let Some(m) = self.matches.get(self.selected) {
            cx.emit(ChooserEvent::Chosen(m.row.value.clone()));
        }
    }

    fn render_rows(
        &mut self,
        range: Range<usize>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<gpui::Stateful<gpui::Div>> {
        let theme = cx.global::<Theme>().clone();
        let count = self.matches.len();
        range
            .filter_map(|ix| {
                let m = self.matches.get(ix)?;
                let selected = ix == self.selected;
                let highlights: Vec<_> = m
                    .ranges
                    .iter()
                    .map(|r| {
                        (
                            r.clone(),
                            HighlightStyle {
                                font_weight: Some(FontWeight::BOLD),
                                ..HighlightStyle::default()
                            },
                        )
                    })
                    .collect();
                let label = StyledText::new(SharedString::from(m.row.label.clone()))
                    .with_highlights(highlights);
                let flair = m.row.flair.clone();
                Some(
                    div()
                        .id(("chooser-row", ix))
                        // An option named by its text, its flair ("Active")
                        // the description.
                        .a11y_option(m.row.label.clone(), (ix + 1, count), selected)
                        .when_some(flair.clone(), |d, flair| d.aria_description(flair))
                        .w_full()
                        .h(px(34.))
                        .px_3()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .rounded_sm()
                        .cursor_pointer()
                        .when(selected, |d| d.bg(theme.tokens.background_modifier_hover))
                        .hover(|s| s.bg(theme.tokens.background_modifier_hover))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.selected = ix;
                            this.choose(cx);
                        }))
                        .child(
                            div()
                                .text_size(px(14.))
                                .text_color(theme.tokens.text_normal)
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .text_ellipsis()
                                .child(label),
                        )
                        .when_some(flair, |d, flair| {
                            d.child(
                                div()
                                    .flex_none()
                                    .px_2()
                                    .rounded_md()
                                    .bg(theme.tokens.background_modifier_hover)
                                    .text_size(px(11.))
                                    .text_color(theme.tokens.text_muted)
                                    .child(SharedString::from(flair)),
                            )
                        }),
                )
            })
            .collect()
    }
}

impl Render for Chooser {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let count = self.matches.len();
        let rows = (count.min(12) as f32) * 34.;
        div()
            .id("chooser")
            .a11y_dialog(None, None)
            .w(px(620.))
            .flex()
            .flex_col()
            .bg(theme.tokens.prompt_background)
            .border_1()
            .border_color(theme.tokens.prompt_border_color)
            .rounded_lg()
            .shadow_lg()
            .p_2()
            .on_mouse_down_out(cx.listener(|_, _, _, cx| cx.emit(ChooserEvent::Close)))
            // Before the field, which is told the list and its row by it.
            .child(self.a11y.probe((count > 0).then(|| {
                (
                    vec!["chooser-options".into()],
                    Some(vec![
                        "chooser-list".into(),
                        ("chooser-row", self.selected).into(),
                    ]),
                )
            })))
            .child(self.input.clone())
            .when(count > 0, |d| {
                d.child(
                    div()
                        .id("chooser-options")
                        .a11y_list_box(count)
                        .mt_2()
                        .child(
                            uniform_list("chooser-list", count, cx.processor(Self::render_rows))
                                .track_scroll(&self.scroll)
                                .h(px(rows)),
                        ),
                )
            })
            .when(count == 0, |d| {
                d.child(
                    div()
                        .p_3()
                        .text_size(px(12.))
                        .text_color(theme.tokens.text_muted)
                        .child(self.empty.clone()),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `2026-12-25-suggester-wrap-command-icons.json`, `s01-template`: Up
    /// from `T001` selected `T100`, Down from there `T001`, Up twice `T099`.
    #[test]
    fn up_from_the_first_row_goes_to_the_last_and_down_from_the_last_to_the_first() {
        assert_eq!(wrapped(0, 100, false), Some(99));
        assert_eq!(wrapped(99, 100, true), Some(0));
        assert_eq!(wrapped(99, 100, false), Some(98));
        assert_eq!(wrapped(0, 100, true), Some(1));
        // One row ("Change theme..." with the default theme alone) stays put.
        assert_eq!(wrapped(0, 1, false), Some(0));
        assert_eq!(wrapped(0, 1, true), Some(0));
        assert_eq!(wrapped(0, 0, true), None);
    }
}
