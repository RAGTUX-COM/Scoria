//! The command palette (`command-palette:open`, Ctrl+P): fuzzy search over
//! the names of the commands the workspace can run, with their hotkeys.
//! While the query is empty, pinned commands (`command-palette.json`, in its
//! order) come first, then the commands used this session, then the rest by
//! name, which is how Obsidian 1.15.0's palette and its slash popup both
//! listed them (slash-commands probe, 2026-11-11). The ordering is
//! `scoria_suggest::rank_commands`, shared with the slash popup.

use crate::a11y::{Accessible, ListFocus};
use crate::text_input::{InputEvent, TextInput};
use crate::theme::Theme;
use gpui::{
    div, prelude::*, px, uniform_list, App, Context, Entity, EventEmitter, FocusHandle, Focusable,
    FontWeight, HighlightStyle, ScrollStrategy, SharedString, StyledText, Subscription,
    UniformListScrollHandle, Window,
};
use scoria_commands::{hotkey_label, Command};
use scoria_suggest::{rank_commands, CommandEntry};
use serde_json::{json, Value};
use std::ops::Range;

const MAX_RESULTS: usize = 60;
const ROW_HEIGHT: f32 = 32.;

/// One command the palette can offer.
#[derive(Debug, Clone)]
pub struct PaletteCommand {
    pub id: String,
    pub name: String,
    pub hotkeys: Vec<String>,
    pub pinned: bool,
}

impl PaletteCommand {
    pub fn from_command(command: &Command, pinned: bool) -> PaletteCommand {
        PaletteCommand {
            id: command.id.clone(),
            name: command.name.clone(),
            hotkeys: command.hotkeys.iter().map(hotkey_label).collect(),
            pinned,
        }
    }
}

#[derive(Debug, Clone)]
struct Item {
    command: PaletteCommand,
    ranges: Vec<Range<usize>>,
}

pub enum PaletteEvent {
    Run(String),
    Close,
}

pub struct CommandPalette {
    input: Entity<TextInput>,
    commands: Vec<PaletteCommand>,
    /// Command ids run this session, most recent first.
    recent: Vec<String>,
    /// `command-palette.json`'s pinned ids, in its order.
    pinned: Vec<String>,
    items: Vec<Item>,
    selected: usize,
    scroll: UniformListScrollHandle,
    /// The highlighted row, as the field tells it to assistive technology.
    a11y: ListFocus,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<PaletteEvent> for CommandPalette {}

impl Focusable for CommandPalette {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl CommandPalette {
    pub fn new(cx: &mut Context<Self>) -> CommandPalette {
        let a11y = ListFocus::default();
        let input = cx.new(|cx| TextInput::new("Select a command...", cx));
        input.update(cx, |input, _| input.set_a11y_list(a11y.clone()));
        let subscriptions =
            vec![
                cx.subscribe(&input, |this, _, event: &InputEvent, cx| match event {
                    InputEvent::Changed => this.refresh(cx),
                    InputEvent::Submit => this.run_selected(cx),
                    InputEvent::Cancel => cx.emit(PaletteEvent::Close),
                    InputEvent::Up => this.select(this.selected.saturating_sub(1), cx),
                    InputEvent::Down => this.select(this.selected + 1, cx),
                }),
            ];
        CommandPalette {
            input,
            commands: Vec::new(),
            recent: Vec::new(),
            pinned: Vec::new(),
            items: Vec::new(),
            selected: 0,
            scroll: UniformListScrollHandle::new(),
            a11y,
            _subscriptions: subscriptions,
        }
    }

    /// Shows the palette over `commands` with the `pinned` ids (in the
    /// file's order) and `recent` ids (most recent first), and focuses the
    /// input.
    pub fn open(
        &mut self,
        commands: Vec<PaletteCommand>,
        pinned: Vec<String>,
        recent: Vec<String>,
        query: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.commands = commands;
        self.pinned = pinned;
        self.recent = recent;
        self.input.update(cx, |i, cx| i.set_text(query, cx));
        window.focus(&self.input.focus_handle(cx), cx);
        self.refresh(cx);
    }

    /// What the palette is showing, for the control socket's state dump. The
    /// rows are command names, the same text the query matches; `error` is
    /// always null, and is here only so every modal reports the same keys.
    pub fn describe(&self, rows: usize, cx: &App) -> Value {
        let total = self.items.len();
        let shown: Vec<&str> = self
            .items
            .iter()
            .take(rows)
            .map(|item| item.command.name.as_str())
            .collect();
        json!({
            "query": self.input.read(cx).text(),
            "selected": self.selected,
            "rows": shown,
            "rows_total": if total > shown.len() { Some(total) } else { None },
            "error": Value::Null,
        })
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let query = self.input.read(cx).text().trim().to_string();
        let entries: Vec<CommandEntry> = self
            .commands
            .iter()
            .map(|c| CommandEntry {
                id: c.id.clone(),
                name: c.name.clone(),
                hotkeys: Vec::new(),
            })
            .collect();
        let mut items: Vec<Item> = rank_commands(&entries, &self.pinned, &self.recent, &query)
            .into_iter()
            .map(|r| Item {
                command: self.commands[r.index].clone(),
                ranges: r.ranges,
            })
            .collect();
        items.truncate(MAX_RESULTS);
        self.items = items;
        self.selected = 0;
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        cx.notify();
    }

    fn select(&mut self, ix: usize, cx: &mut Context<Self>) {
        if self.items.is_empty() {
            return;
        }
        self.selected = ix.min(self.items.len() - 1);
        self.scroll
            .scroll_to_item(self.selected, ScrollStrategy::Center);
        cx.notify();
    }

    fn run_selected(&mut self, cx: &mut Context<Self>) {
        if let Some(item) = self.items.get(self.selected) {
            cx.emit(PaletteEvent::Run(item.command.id.clone()));
        }
    }

    fn render_rows(
        &mut self,
        range: Range<usize>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<gpui::Stateful<gpui::Div>> {
        let theme = cx.global::<Theme>().clone();
        let count = self.items.len();
        range
            .filter_map(|ix| {
                let item = self.items.get(ix)?;
                let selected = ix == self.selected;
                let c = &item.command;
                let highlights: Vec<_> = item
                    .ranges
                    .iter()
                    .map(|r| {
                        (
                            r.clone(),
                            // `.suggestion-highlight`: bold, in the row's own
                            // colour (probe of 2026-11-02).
                            HighlightStyle {
                                font_weight: Some(FontWeight::BOLD),
                                ..HighlightStyle::default()
                            },
                        )
                    })
                    .collect();
                let name =
                    StyledText::new(SharedString::from(c.name.clone())).with_highlights(highlights);
                let hotkeys = c.hotkeys.clone();
                Some(
                    div()
                        .id(("palette-row", ix))
                        // An option named by the command's name, its
                        // hotkeys told as its keyboard shortcut.
                        .a11y_option(c.name.clone(), (ix + 1, count), selected)
                        .when(!hotkeys.is_empty(), |d| {
                            d.aria_keyshortcuts(hotkeys.join(" "))
                        })
                        .w_full()
                        .h(px(ROW_HEIGHT))
                        .px_3()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .rounded_sm()
                        .cursor_pointer()
                        // The selected row and a hovered one both take
                        // `--background-modifier-hover`.
                        .when(selected, |d| d.bg(theme.tokens.background_modifier_hover))
                        .hover(|s| s.bg(theme.tokens.background_modifier_hover))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.selected = ix;
                            this.run_selected(cx);
                        }))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .min_w_0()
                                .when(c.pinned, |d| {
                                    d.child(
                                        div()
                                            .flex_shrink_0()
                                            .text_size(px(10.))
                                            .text_color(theme.tokens.text_muted)
                                            .child("PINNED"),
                                    )
                                })
                                .child(
                                    div()
                                        .text_size(px(14.))
                                        .text_color(theme.tokens.text_normal)
                                        .whitespace_nowrap()
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .child(name),
                                ),
                        )
                        .child(
                            div().flex().flex_row().flex_shrink_0().gap_1().children(
                                hotkeys.into_iter().map(|label| hotkey_chip(label, &theme)),
                            ),
                        ),
                )
            })
            .collect()
    }
}

/// A key combination drawn the way the palette and the Hotkeys tab show
/// it: Obsidian's `.suggestion-hotkey` and `.setting-hotkey`, `--code-normal`
/// on `--hotkey-background` with no border of their own (probe of
/// 2026-11-02).
pub fn hotkey_chip(label: String, theme: &Theme) -> gpui::Div {
    div()
        .px(px(6.))
        .py(px(1.))
        .rounded_sm()
        .bg(theme.tokens.hotkey_background)
        .text_size(px(11.))
        .text_color(theme.tokens.code_normal)
        .whitespace_nowrap()
        .child(SharedString::from(label))
}

impl Render for CommandPalette {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let count = self.items.len();
        let rows = (count.min(14) as f32) * ROW_HEIGHT;
        let instruction = |keys: &'static str, text: &'static str, theme: &Theme| {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                // `.prompt-instruction-command`: bold, in the instructions'
                // own `--text-muted`.
                .child(
                    div()
                        .text_color(theme.tokens.text_muted)
                        .font_weight(FontWeight::BOLD)
                        .child(keys),
                )
                .child(div().text_color(theme.tokens.text_muted).child(text))
        };
        // Obsidian's `.prompt`: `--prompt-background` (the primary
        // background) inside a `--prompt-border-color` line.
        div()
            .id("command-palette")
            // No title, so no name; the keyboard is in the field inside.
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
            .on_mouse_down_out(cx.listener(|_, _, _, cx| cx.emit(PaletteEvent::Close)))
            // Before the field, which is told the list and its row by it.
            .child(self.a11y.probe((count > 0).then(|| {
                (
                    vec!["palette-options".into()],
                    Some(vec![
                        "palette-list".into(),
                        ("palette-row", self.selected).into(),
                    ]),
                )
            })))
            .child(self.input.clone())
            .when(count > 0, |d| {
                d.child(
                    div()
                        .id("palette-options")
                        .a11y_list_box(count)
                        .mt_2()
                        .child(
                            uniform_list("palette-list", count, cx.processor(Self::render_rows))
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
                        .child("No commands found."),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_4()
                    .px_3()
                    .pt_2()
                    .pb_1()
                    .mt_1()
                    .border_t_1()
                    .border_color(theme.tokens.background_modifier_border)
                    .text_size(px(11.))
                    .child(instruction("↑↓", "to navigate", &theme))
                    .child(instruction("↵", "to use", &theme))
                    .child(instruction("esc", "to dismiss", &theme)),
            )
    }
}
