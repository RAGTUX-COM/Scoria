//! The vault manager, what "Manage vaults..." and `app:open-vault` raise:
//! the vaults this machine has opened on the left, and what to do about a
//! vault that is not on the list on the right.
//!
//! Obsidian's is a window of its own rather than a modal
//! (`app://obsidian.md/starter.html`, 800 by 650, read over CDP on
//! 2026-10-29 by `tools/obsidian-probe/vault-manager.mjs`): a
//! `.recent-vaults` column 280 px wide beside a 520 px `.splash` holding
//! the mark, the name, the version and a card of rows. A row of the list
//! is the folder's **name** over the **parent folder's** path, with the
//! full path as its tooltip and an ellipsis at the right ("More options")
//! opening a menu. The list is `ts` descending — most recently opened
//! first — which is *not* the switcher menu's order (that one is the
//! registry document's key order), and a vault whose folder is gone is
//! left out of both.
//!
//! Scoria draws the same window with its own three rows on the right:
//! Obsidian's third is "Open vault from Obsidian Sync", which Scoria has
//! no answer to, so the sandbox vault takes that place. Obsidian's fourth
//! row is a language dropdown; Scoria is English only and has none.

use crate::assets::{icon, logo, DISPLAY_FONT_FAMILY};
use crate::prompt::{Prompt, PromptEvent, PromptSpec};
use crate::theme::{Theme, FONT_UI_MEDIUM, FONT_UI_SMALL, FONT_UI_SMALLER};
use crate::workspace::{
    client_frame, frame_window_options, traffic_light_strip, window_title_row, WindowCorners,
    Workspace,
};
use gpui::{
    actions, anchored, deferred, div, point, prelude::*, px, size, AnyWindowHandle, App, Bounds,
    Context, Entity, FocusHandle, Focusable, FontWeight, KeyBinding, SharedString, Subscription,
    Task, WeakEntity, Window, WindowBounds, WindowHandle, WindowOptions,
};
use scoria_vault::registry::same_folder;
use scoria_vault::VaultRegistry;
use std::path::{Path, PathBuf};

actions!(vaults, [Close]);

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("escape", Close, Some("Vaults"))]);
}

/// The window's size. Obsidian's own is 800 by 650; Scoria's is taller,
/// since its splash sets the mark at 264 px and the name at 104 under a
/// 40 px title row, and the card under those wants the room before the
/// column has to scroll.
pub const WINDOW_SIZE: (f32, f32) = (880., 860.);

/// The list's column, Obsidian's `.recent-vaults` width.
const LIST_WIDTH: f32 = 280.;

/// The card under the mark, and the parts of a row in it: the card's
/// width, its side padding, the gap before the button and the button's
/// width. They are definite on purpose - the blurb's column is the card
/// less the rest, not what the flex solve leaves it - because gpui lays a
/// text out at the width it was last measured at, and a width that only
/// the solve knows has been measured at one line and painted at two, and
/// the other way about.
const CARD_WIDTH: f32 = 440.;
const CARD_PADDING: f32 = 24.;
const ROW_GAP: f32 = 16.;
const BUTTON_WIDTH: f32 = 96.;
const BLURB_WIDTH: f32 = CARD_WIDTH - 2. * CARD_PADDING - ROW_GAP - BUTTON_WIDTH;

/// One row of the right-hand card.
struct Choice {
    name: &'static str,
    blurb: &'static str,
    button: &'static str,
    /// Drawn in the accent, the one row Obsidian singles out (`mod-cta`).
    primary: bool,
    go: Go,
}

/// What a row's button does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Go {
    Create,
    Open,
    Sandbox,
}

/// The rows, in Obsidian's order and with its wording where Scoria does
/// the same thing. The third is Scoria's own: Obsidian offers Sync there.
const OPTIONS: &[Choice] = &[
    Choice {
        name: "Create new vault",
        blurb: "Create a new Scoria vault under a folder.",
        button: "Create",
        primary: true,
        go: Go::Create,
    },
    Choice {
        name: "Open folder as vault",
        blurb: "Choose an existing folder of Markdown files.",
        button: "Open",
        primary: false,
        go: Go::Open,
    },
    Choice {
        name: "Open sandbox vault",
        blurb: "Experiment in a fresh vault under the temporary folder.",
        button: "Open",
        primary: false,
        go: Go::Sandbox,
    },
];

/// A vault on the list, as a row draws it.
#[derive(Debug, Clone)]
struct Row {
    /// The registry's id for it, what "Copy vault ID" copies.
    id: SharedString,
    /// The folder's name, the row's heading.
    name: SharedString,
    /// The *parent* folder's path, the line under the name.
    parent: SharedString,
    /// The folder itself, the row's tooltip and what opening it loads.
    path: PathBuf,
}

/// What the ellipsis opens, matching Obsidian's menu order and groups:
/// Copy vault ID, Rename vault... / Move vault..., Reveal vault in system
/// explorer, and Remove from list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RowItem {
    CopyId,
    Rename,
    Move,
    Reveal,
    Forget,
}

impl RowItem {
    fn label(self) -> &'static str {
        match self {
            RowItem::CopyId => "Copy vault ID",
            RowItem::Rename => "Rename vault...",
            RowItem::Move => "Move vault...",
            RowItem::Reveal => "Reveal vault in system explorer",
            RowItem::Forget => "Remove from list",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            RowItem::CopyId => "copy",
            RowItem::Rename => "square-pen",
            RowItem::Move => "folder-tree",
            RowItem::Reveal => "folder-open",
            RowItem::Forget => "x",
        }
    }

    /// Obsidian draws "Remove from list" `is-warning`.
    fn warning(self) -> bool {
        self == RowItem::Forget
    }
}

/// The menu's rows, with a separator before each group, as Obsidian's are.
const ROW_ITEMS: &[(RowItem, bool)] = &[
    (RowItem::CopyId, false),
    (RowItem::Rename, true),
    (RowItem::Move, false),
    (RowItem::Reveal, true),
    (RowItem::Forget, true),
];

pub struct VaultManager {
    focus_handle: FocusHandle,
    /// The workspace that opened it: the window a picked vault loads into.
    workspace: WeakEntity<Workspace>,
    main: AnyWindowHandle,
    rows: Vec<Row>,
    /// The row whose "More options" menu is open.
    menu: Option<usize>,
    /// Whether the pointer is over that row's ellipsis: the menu closes on
    /// a mouse down outside itself, which a click on the ellipsis is, and
    /// without this the press would close the menu the click reopens.
    over_dots: Option<usize>,
    /// Modal used by "Rename vault...".
    rename_prompt: Entity<Prompt>,
    /// The row currently being renamed, while `rename_prompt` is open.
    renaming: Option<Row>,
    /// What went wrong, under the list.
    error: Option<SharedString>,
    _subscriptions: Vec<Subscription>,
}

impl VaultManager {
    /// Opens the window beside `main`, the workspace's own, which is the
    /// window a vault picked here is loaded into.
    pub fn open(
        workspace: WeakEntity<Workspace>,
        main: AnyWindowHandle,
        cx: &mut App,
    ) -> Task<anyhow::Result<WindowHandle<VaultManager>>> {
        let (w, h) = WINDOW_SIZE;
        let bounds = Bounds::centered(None, size(px(w), px(h)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                // Wide enough for the list and the card side by side.
                window_min_size: Some(size(px(880.), px(480.))),
                // The same frame the main window has: Scoria's own, with a
                // title row of its own for the window buttons, unless the
                // frame style is `native`.
                ..frame_window_options("Vaults")
            },
            move |window, cx| {
                let view = cx.new(|cx| {
                    let rename_prompt = cx.new(Prompt::new);
                    let sub = cx.subscribe_in(
                        &rename_prompt,
                        window,
                        |this: &mut Self, _, event: &PromptEvent, window, cx| match event {
                            PromptEvent::Submit(name) => this.submit_rename(name, window, cx),
                            PromptEvent::Cancel => {
                                this.renaming = None;
                                window.focus(&this.focus_handle, cx);
                                cx.notify();
                            }
                            PromptEvent::Secondary | PromptEvent::Tertiary => {}
                        },
                    );
                    VaultManager {
                        focus_handle: cx.focus_handle(),
                        workspace,
                        main,
                        rows: read_rows(),
                        menu: None,
                        over_dots: None,
                        rename_prompt,
                        renaming: None,
                        error: None,
                        _subscriptions: vec![sub],
                    }
                });
                let handle = view.read(cx).focus_handle.clone();
                window.focus(&handle, cx);
                view
            },
        )
    }

    /// Reads the list again, after something changed it.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.rows = read_rows();
        self.menu = None;
        cx.notify();
    }

    fn report(&mut self, message: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.error = Some(message.into());
        cx.notify();
    }

    /// Loads `root` in the workspace's window and closes this one.
    fn open_vault(&mut self, root: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if !root.is_dir() {
            self.report(format!("{} is not a folder any more", root.display()), cx);
            self.refresh(cx);
            return;
        }
        let workspace = self.workspace.clone();
        self.main
            .update(cx, |_, main_window, cx| {
                workspace
                    .update(cx, |ws, cx| ws.load_vault(root, main_window, cx))
                    .ok();
                main_window.activate_window();
            })
            .ok();
        window.remove_window();
    }

    fn go(&mut self, go: Go, window: &mut Window, cx: &mut Context<Self>) {
        match go {
            // The desktop's save dialog: the user says where the vault
            // goes and what the folder is called in one step.
            Go::Create => {
                let picked = cx.prompt_for_new_path(&home_dir(), Some("New vault"));
                cx.spawn_in(window, async move |this, cx| {
                    let root = match picked.await {
                        Ok(Ok(Some(path))) => path,
                        Ok(Ok(None)) => return,
                        Ok(Err(err)) => {
                            this.update(cx, |this, cx| {
                                this.report(format!("Could not open the dialog: {err}"), cx)
                            })
                            .ok();
                            return;
                        }
                        Err(_) => return,
                    };
                    let made = make_vault(&root);
                    this.update_in(cx, |this, window, cx| match made {
                        Ok(()) => this.open_vault(root, window, cx),
                        Err(err) => this.report(format!("Could not make the vault: {err}"), cx),
                    })
                    .ok();
                })
                .detach();
            }
            Go::Open => {
                let picked = cx.prompt_for_paths(gpui::PathPromptOptions {
                    files: false,
                    directories: true,
                    multiple: false,
                    prompt: Some("Open vault".into()),
                });
                cx.spawn_in(window, async move |this, cx| {
                    let root = match picked.await {
                        Ok(Ok(Some(mut paths))) if !paths.is_empty() => paths.remove(0),
                        Ok(Ok(_)) => return,
                        Ok(Err(err)) => {
                            this.update(cx, |this, cx| {
                                this.report(format!("Could not open the folder dialog: {err}"), cx)
                            })
                            .ok();
                            return;
                        }
                        Err(_) => return,
                    };
                    this.update_in(cx, |this, window, cx| this.open_vault(root, window, cx))
                        .ok();
                })
                .detach();
            }
            Go::Sandbox => {
                let workspace = self.workspace.clone();
                self.main
                    .update(cx, |_, main_window, cx| {
                        workspace
                            .update(cx, |ws, cx| ws.open_sandbox_vault(main_window, cx))
                            .ok();
                        main_window.activate_window();
                    })
                    .ok();
                window.remove_window();
            }
        }
    }

    /// One row of the ellipsis menu.
    fn run_item(&mut self, ix: usize, item: RowItem, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        let Some(row) = self.rows.get(ix).cloned() else {
            cx.notify();
            return;
        };
        match item {
            RowItem::CopyId => {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(row.id.to_string()));
            }
            RowItem::Rename => self.start_rename(row, window, cx),
            RowItem::Move => self.start_move(row, window, cx),
            RowItem::Reveal => cx.reveal_path(&row.path),
            RowItem::Forget => match forget(&row.id, &row.path) {
                Ok(left) => {
                    self.refresh(cx);
                    if !left.is_empty() {
                        self.report(left_answers(&left), cx);
                    }
                }
                Err(err) => self.report(format!("Could not change the list: {err}"), cx),
            },
        }
        cx.notify();
    }

    /// Opens the inline modal prompt for "Rename vault...".
    fn start_rename(&mut self, row: Row, window: &mut Window, cx: &mut Context<Self>) {
        let initial = row.name.to_string();
        self.renaming = Some(row);
        self.error = None;
        self.rename_prompt.update(cx, |prompt, cx| {
            prompt.open(
                PromptSpec {
                    title: "Rename vault".into(),
                    detail: vec!["Enter a new name for this vault folder.".into()],
                    input: Some(initial),
                    placeholder: "Vault name".into(),
                    confirm: "Rename".into(),
                    ..Default::default()
                },
                window,
                cx,
            );
        });
        cx.notify();
    }

    fn submit_rename(&mut self, raw_name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.renaming.clone() else {
            return;
        };
        match rename_vault(&row.id, &row.path, raw_name) {
            Ok(new_path) => {
                self.renaming = None;
                self.error = None;
                self.reload_if_open(&row.path, new_path, cx);
                self.refresh(cx);
                window.focus(&self.focus_handle, cx);
            }
            Err(err) => {
                self.rename_prompt
                    .update(cx, |prompt, cx| prompt.set_error(err, cx));
            }
        }
        cx.notify();
    }

    /// Opens the folder picker for "Move vault...".
    fn start_move(&mut self, row: Row, window: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Move vault here".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let dest_parent = match picked.await {
                Ok(Ok(Some(mut paths))) if !paths.is_empty() => paths.remove(0),
                Ok(Ok(_)) => return,
                Ok(Err(err)) => {
                    this.update(cx, |this, cx| {
                        this.report(format!("Could not open the folder dialog: {err}"), cx)
                    })
                    .ok();
                    return;
                }
                Err(_) => return,
            };
            let moved = move_vault(&row.id, &row.path, &dest_parent);
            this.update(cx, |this, cx| match moved {
                Ok(new_path) => {
                    this.error = None;
                    this.reload_if_open(&row.path, new_path, cx);
                    this.refresh(cx);
                }
                Err(err) => this.report(err, cx),
            })
            .ok();
        })
        .detach();
    }

    /// Reloads the workspace window when the renamed or moved vault is the
    /// one currently open there.
    fn reload_if_open(&self, old_path: &Path, new_path: PathBuf, cx: &mut App) {
        if same_folder(old_path, &new_path) {
            return;
        }
        let workspace = self.workspace.clone();
        self.main
            .update(cx, |_, main_window, cx| {
                workspace
                    .update(cx, |ws, cx| {
                        if ws
                            .vault_root()
                            .is_some_and(|open| same_folder(&open, old_path))
                        {
                            ws.load_vault(new_path, main_window, cx);
                        }
                    })
                    .ok();
            })
            .ok();
    }

    fn close(&mut self, _: &Close, window: &mut Window, cx: &mut Context<Self>) {
        if self.renaming.take().is_some() {
            window.focus(&self.focus_handle, cx);
            cx.notify();
            return;
        }
        window.remove_window();
    }

    /// A row of the list: the folder's name over its parent's path, with
    /// the ellipsis at the right.
    fn render_row(
        &self,
        ix: usize,
        row: &Row,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let path = row.path.clone();
        let open = self.menu == Some(ix);
        div()
            .id(("vault-row", ix))
            .relative()
            .flex()
            .flex_row()
            .items_start()
            .gap(px(4.))
            .px(px(12.))
            .py(px(8.))
            .rounded(px(6.))
            .cursor_pointer()
            .hover(|s| s.bg(theme.tokens.background_modifier_hover))
            .when(open, |d| d.bg(theme.tokens.background_modifier_hover))
            .tooltip(crate::canvas::menu::tooltip(row.path.display().to_string()))
            .on_click(
                cx.listener(move |this, _, window, cx| this.open_vault(path.clone(), window, cx)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(FONT_UI_MEDIUM))
                            .text_color(theme.tokens.text_normal)
                            .child(row.name.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(FONT_UI_SMALLER))
                            .text_color(theme.tokens.text_muted)
                            .child(row.parent.clone()),
                    ),
            )
            .child(
                div()
                    .id(("vault-row-options", ix))
                    .flex_shrink_0()
                    .size(px(24.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(4.))
                    .cursor_pointer()
                    .hover(|s| s.bg(theme.tokens.background_modifier_hover))
                    .tooltip(crate::canvas::menu::tooltip("More options"))
                    .on_hover(cx.listener(move |this, over: &bool, _, _| {
                        this.over_dots = if *over { Some(ix) } else { None };
                    }))
                    // The row under it opens the vault: a click on the
                    // ellipsis must not do both.
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.menu = if this.menu == Some(ix) {
                            None
                        } else {
                            Some(ix)
                        };
                        cx.stop_propagation();
                        cx.notify();
                    }))
                    .child(icon("ellipsis-vertical", 16., theme.tokens.text_muted)),
            )
            // The menu's anchor is this box, pinned at the row's top
            // right corner, where Obsidian drops it from the ellipsis: an
            // absolute element left to the row's own flow would hang off
            // whatever the last child laid out to.
            .child(
                div()
                    .absolute()
                    .top_0()
                    .right_0()
                    .size_0()
                    .children(self.render_row_menu(ix, theme, cx)),
            )
    }

    /// "More options": Copy vault ID, Reveal vault in system explorer,
    /// Remove from list.
    fn render_row_menu(
        &self,
        ix: usize,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        if self.menu != Some(ix) {
            return None;
        }
        let mut list = div()
            .id(("vault-row-menu", ix))
            .flex()
            .flex_col()
            .min_w(px(240.))
            .py_1()
            .bg(theme.tokens.background_secondary)
            .border_1()
            .border_color(theme.tokens.background_modifier_border)
            .rounded_md()
            .shadow_lg()
            .text_size(px(FONT_UI_SMALL))
            .text_color(theme.tokens.text_normal)
            .occlude()
            .on_mouse_down_out(cx.listener(move |this, _, _, cx| {
                // The ellipsis closes the menu itself, on the click that
                // ends the same press.
                if this.over_dots == Some(ix) {
                    return;
                }
                this.menu = None;
                cx.notify();
            }));
        for (n, (item, separator)) in ROW_ITEMS.iter().copied().enumerate() {
            if separator {
                list = list.child(
                    div()
                        .my_1()
                        .h(px(1.))
                        .bg(theme.tokens.background_modifier_border),
                );
            }
            // Obsidian draws "Remove from list" in `--text-error`, which
            // its default theme takes from `--color-red`: the first of the
            // canvas presets Scoria already reads from the same place.
            let color = if item.warning() {
                theme.canvas.presets[0]
            } else {
                theme.tokens.text_normal
            };
            list = list.child(
                div()
                    .id(("vault-row-menu-item", ix * ROW_ITEMS.len() + n))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py(px(5.))
                    .mx_1()
                    .rounded(px(4.))
                    .cursor_pointer()
                    .text_color(color)
                    .hover(|s| s.bg(theme.tokens.background_modifier_hover))
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.run_item(ix, item, window, cx);
                    }))
                    .child(icon(item.icon(), 14., color))
                    .child(item.label()),
            );
        }
        Some(
            deferred(
                anchored()
                    .anchor(gpui::Anchor::TopLeft)
                    .offset(point(px(4.), px(4.)))
                    .snap_to_window_with_margin(px(8.))
                    .child(list),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }

    /// One row of the right-hand card.
    fn render_option(
        &self,
        option: &'static Choice,
        last: bool,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let go = option.go;
        let (bg, fg, border) = if option.primary {
            (
                theme.tokens.interactive_accent,
                gpui::white(),
                theme.tokens.interactive_accent,
            )
        } else {
            (
                theme.tokens.background_modifier_hover,
                theme.tokens.text_normal,
                theme.tokens.background_modifier_border,
            )
        };
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(ROW_GAP))
            .py(px(18.))
            .when(!last, |d| {
                d.border_b_1()
                    .border_color(theme.tokens.background_modifier_border)
            })
            .child(
                div()
                    .w(px(BLURB_WIDTH))
                    .flex_shrink_0()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .text_size(px(FONT_UI_MEDIUM))
                            .text_color(theme.tokens.text_normal)
                            .child(option.name),
                    )
                    .child(
                        div()
                            .text_size(px(FONT_UI_SMALL))
                            .text_color(theme.tokens.text_muted)
                            .child(option.blurb),
                    ),
            )
            .child(
                div()
                    .id(option.name)
                    .flex_shrink_0()
                    .px(px(16.))
                    .h(px(32.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(BUTTON_WIDTH))
                    .rounded(px(6.))
                    .bg(bg)
                    .border_1()
                    .border_color(border)
                    .text_size(px(FONT_UI_SMALL))
                    .text_color(fg)
                    .cursor_pointer()
                    .hover(move |s| {
                        if option.primary {
                            s.opacity(0.9)
                        } else {
                            s.bg(theme.tokens.background_modifier_hover)
                        }
                    })
                    .on_click(cx.listener(move |this, _, window, cx| this.go(go, window, cx)))
                    .child(option.button),
            )
    }
}

impl Focusable for VaultManager {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for VaultManager {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let corners = WindowCorners::of(window);
        // The row is the splash's own ground rather than a bar: the
        // buttons sit in the dark, over nothing.
        let title_row = window_title_row(
            "Vaults",
            theme.tokens.background_primary,
            &theme,
            window,
            |w, _| w.remove_window(),
        );
        let version: SharedString = concat!("Version ", env!("CARGO_PKG_VERSION")).into();
        let rows = self.rows.clone();
        let mut list = div()
            .id("vault-list")
            .flex()
            .flex_col()
            .gap(px(2.))
            .p(px(8.))
            .size_full()
            .overflow_y_scroll();
        if rows.is_empty() {
            list = list.child(
                div()
                    .px(px(12.))
                    .py(px(8.))
                    .text_size(px(FONT_UI_SMALL))
                    .text_color(theme.tokens.text_faint)
                    .child("No vaults opened yet"),
            );
        }
        for (ix, row) in rows.iter().enumerate() {
            list = list.child(self.render_row(ix, row, &theme, cx));
        }
        // Nothing in the splash column shrinks: when the window is short
        // the column scrolls, rather than the card closing up on its
        // last row.
        let mut card = div()
            .flex_shrink_0()
            .w(px(CARD_WIDTH))
            .px(px(CARD_PADDING))
            .rounded(px(12.))
            .bg(theme.tokens.background_secondary)
            .flex()
            .flex_col();
        let count = OPTIONS.len();
        for (ix, option) in OPTIONS.iter().enumerate() {
            card = card.child(self.render_option(option, ix + 1 == count, &theme, cx));
        }
        let body = div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_row()
            .child(
                div()
                    .flex_shrink_0()
                    .w(px(LIST_WIDTH))
                    .h_full()
                    .flex()
                    .flex_col()
                    .bg(theme.tokens.background_secondary)
                    .map(|d| corners.left().apply(d))
                    // Clear of the traffic lights, which sit over this
                    // column's top on macOS.
                    .children(traffic_light_strip(window))
                    .child(div().flex_1().min_h_0().child(list))
                    .children(self.error.clone().map(|message| {
                        div()
                            .px(px(12.))
                            .py(px(8.))
                            .border_t_1()
                            .border_color(theme.tokens.background_modifier_border)
                            .text_size(px(FONT_UI_SMALLER))
                            .text_color(theme.tokens.text_muted)
                            .child(message)
                    })),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .map(|d| corners.right().apply(d))
                    // The title row sits over the splash alone, so the
                    // list runs the full height and meets the top-left
                    // corner itself.
                    .children(title_row)
                    .child(
                        div()
                            .id("vault-splash")
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .map(|d| corners.right().bottom().apply(d))
                            .overflow_y_scroll()
                            // The column is a block inside the scroll box, not
                            // the scroll box itself: a text that wraps inside
                            // a flex item of a scrolling column was measured
                            // at one line and painted at two, and the row
                            // under it lost a line of height.
                            .child(
                                div()
                                    .w_full()
                                    .min_h_full()
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .px(px(30.))
                                    .py(px(24.))
                                    // Two spacers rather than `justify_center`: they share
                                    // whatever height is spare and shrink to nothing when
                                    // there is none, so a short window scrolls to the top of
                                    // the mark instead of clipping it behind the centring.
                                    .child(div().flex_1())
                                    .child(logo(264.))
                                    .child(
                                        // The product name the way Anya's wordmark sets it:
                                        // the display face at its one weight, large, and
                                        // the line box no taller than the type.
                                        div()
                                            .flex_shrink_0()
                                            .mt(px(16.))
                                            .font_family(DISPLAY_FONT_FAMILY)
                                            .text_size(px(104.))
                                            .line_height(px(104.))
                                            .font_weight(FontWeight::BLACK)
                                            .text_color(theme.tokens.text_normal)
                                            .child("Scoria"),
                                    )
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .mt(px(4.))
                                            .text_size(px(FONT_UI_SMALL))
                                            .text_color(theme.tokens.text_muted)
                                            .child(version),
                                    )
                                    .child(div().flex_shrink_0().h(px(32.)))
                                    .child(card)
                                    .child(div().flex_1()),
                            ),
                    ),
            );
        let root = div()
            .id("vault-manager")
            .relative()
            .key_context("Vaults")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::close))
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.tokens.background_primary)
            .map(|d| corners.apply(d))
            .font_family(theme.ui_font.clone())
            .text_color(theme.tokens.text_normal)
            .child(body)
            .when(self.renaming.is_some(), |d| {
                d.child(
                    div()
                        .id("vault-rename-backdrop")
                        .absolute()
                        .inset_0()
                        .flex()
                        .flex_col()
                        .items_center()
                        .px(px(16.))
                        .pt((window.viewport_size().height * 0.16).min(px(140.)))
                        .bg(theme.tokens.background_modifier_cover)
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .child(self.rename_prompt.clone()),
                )
            });
        client_frame(root.into_any_element(), &theme, window)
    }
}

/// The list the window draws: every vault the registry remembers whose
/// folder is still there, most recently opened first. Obsidian's manager
/// sorts by `ts` descending — unlike its switcher menu, which keeps the
/// document's key order — and leaves a vault whose folder is gone out
/// (probe of 2026-10-29). Entries with the same `ts` keep the document's
/// order, as Obsidian's did.
fn read_rows() -> Vec<Row> {
    let Some(registry) = VaultRegistry::open().ok().flatten() else {
        return Vec::new();
    };
    let mut rows: Vec<(i64, Row)> = registry
        .vaults()
        .into_iter()
        .filter(|(_, e)| e.path.is_dir())
        .map(|(id, e)| {
            (
                e.ts,
                Row {
                    id: id.to_string().into(),
                    name: e.name().into(),
                    parent: e
                        .path
                        .parent()
                        .map(|p| wrappable(&p.display().to_string()))
                        .unwrap_or_default()
                        .into(),
                    path: e.path.clone(),
                },
            )
        })
        .collect();
    rows.sort_by_key(|(ts, _)| std::cmp::Reverse(*ts));
    rows.into_iter().map(|(_, row)| row).collect()
}

/// Validates a folder name entered in "Rename vault...".
fn validate_vault_name(raw: &str) -> Result<String, &'static str> {
    let name = raw.trim();
    if name.is_empty() {
        return Err("Enter a vault name.");
    }
    if name == "." || name == ".." {
        return Err("That is not a valid folder name.");
    }
    if name.contains('/') || name.contains('\\') {
        return Err("A vault name cannot contain path separators.");
    }
    if cfg!(target_os = "windows")
        && name
            .chars()
            .any(|c| matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*') || c.is_control())
    {
        return Err("A vault name cannot contain reserved filename characters.");
    }
    Ok(name.to_string())
}

pub(crate) fn rename_vault(id: &str, old_path: &Path, raw_name: &str) -> Result<PathBuf, String> {
    let name = validate_vault_name(raw_name)?;
    let Some(parent) = old_path.parent() else {
        return Err("This vault folder cannot be renamed.".to_string());
    };
    let new_path = parent.join(&name);
    if same_folder(old_path, &new_path) {
        return Ok(old_path.to_path_buf());
    }
    if new_path.exists() {
        return Err(format!("A file or folder named \"{name}\" already exists."));
    }
    let moved = relocate_vault(id, old_path, &new_path, None)?;
    clear_old_path_answers(old_path);
    Ok(moved)
}

pub(crate) fn move_vault(id: &str, old_path: &Path, dest_parent: &Path) -> Result<PathBuf, String> {
    if !dest_parent.is_dir() {
        return Err("The chosen destination is not a folder.".to_string());
    }
    if same_folder(old_path, dest_parent) || dest_parent.starts_with(old_path) {
        return Err("Cannot move a vault into itself.".to_string());
    }
    let Some(name) = old_path.file_name() else {
        return Err("This vault folder cannot be moved.".to_string());
    };
    let new_path = dest_parent.join(name);
    if same_folder(old_path, &new_path) {
        return Ok(old_path.to_path_buf());
    }
    if new_path.exists() {
        return Err(format!(
            "A file or folder named \"{}\" already exists in that folder.",
            name.to_string_lossy()
        ));
    }
    let moved = relocate_vault(id, old_path, &new_path, None)?;
    clear_old_path_answers(old_path);
    Ok(moved)
}

/// Renames `old_path` to `new_path` and updates `id`'s entry in the
/// registry, rolling the filesystem rename back if saving the registry fails.
fn relocate_vault(
    id: &str,
    old_path: &Path,
    new_path: &Path,
    registry_path: Option<&Path>,
) -> Result<PathBuf, String> {
    std::fs::rename(old_path, new_path).map_err(|err| {
        if err.kind() == std::io::ErrorKind::CrossesDevices {
            "Moving a vault across drives is not supported yet.".to_string()
        } else {
            format!("Could not move the vault folder: {err}")
        }
    })?;
    let loaded = match registry_path {
        Some(path) => VaultRegistry::load(path).map(Some),
        None => VaultRegistry::open(),
    };
    let save_res = loaded.and_then(|opt| {
        if let Some(mut registry) = opt {
            if registry.set_path(id, new_path) {
                registry.save()?;
            }
        }
        Ok(())
    });
    if let Err(err) = save_res {
        let _ = std::fs::rename(new_path, old_path);
        return Err(format!("Could not update the vault list: {err}"));
    }
    Ok(new_path.to_path_buf())
}

/// Drops path-bound trust decisions for the old folder path after a rename
/// or move so stale consent cannot linger if another folder takes that path.
fn clear_old_path_answers(old_path: &Path) {
    let _ = scoria_vault::restricted::forget(old_path);
    let _ = scoria_vault::git_consent::withdraw(old_path);
}

/// "Remove from list": the entry goes, the folder stays.
///
/// The answer about Restricted mode goes with it, as Obsidian's does, whose
/// switch hangs on the id its list gave the vault: a folder opened there
/// later, this one or another, starts restricted. So does the answer that
/// Git may run there. An answer that cannot be removed does not keep the
/// entry: which one, and the reason, is what comes back.
fn forget(id: &str, root: &std::path::Path) -> std::io::Result<Vec<(&'static str, String)>> {
    if let Some(mut registry) = VaultRegistry::open()? {
        if registry.forget(id) {
            registry.save()?;
        }
    }
    let answers = [
        ("Restricted mode", scoria_vault::restricted::forget(root)),
        ("Git", scoria_vault::git_consent::withdraw(root)),
    ];
    Ok((answers.into_iter())
        .filter_map(|(about, gone)| Some((about, gone.err()?)))
        .collect())
}

/// What is said of answers that [`forget`] could not remove.
fn left_answers(left: &[(&str, String)]) -> String {
    let left: Vec<String> = (left.iter())
        .map(|(about, why)| format!("its {about} answer may still be kept: {why}"))
        .collect();
    format!("The vault is off the list, but {}", left.join("; "))
}

/// A path as the list shows it, free to wrap after any separator. Line
/// breaking allows a break after `/` but not after `\`, so a Windows path
/// broke after its `C:` and then wherever the column ran out, in the middle
/// of a folder's name; a zero-width space after each `\` gives it the
/// breaks a `/` already has.
fn wrappable(path: &str) -> String {
    path.replace('\\', "\\\u{200B}")
}

/// "Create new vault": the folder and the `.obsidian` beside it, which is
/// all a vault is. An existing folder is adopted rather than refused —
/// the dialog has already asked about overwriting.
fn make_vault(root: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(root.join(".obsidian"))
}

fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_that_stay_behind_are_told_apart() {
        let left = [
            ("Restricted mode", "a".to_string()),
            ("Git", "b".to_string()),
        ];
        assert_eq!(
            left_answers(&left),
            "The vault is off the list, but its Restricted mode answer may still be kept: a; \
             its Git answer may still be kept: b"
        );
    }

    /// Obsidian's manager window sorts the list by `ts` descending, where
    /// its switcher menu keeps the registry's key order (probe of
    /// 2026-10-29): the newest vault heads the list however late its key
    /// was written.
    #[test]
    fn the_list_is_most_recently_opened_first() {
        let dir = tempfile::tempdir().unwrap();
        let mut made = Vec::new();
        for name in ["first", "second", "third"] {
            let path = dir.path().join(name);
            std::fs::create_dir_all(&path).unwrap();
            made.push(path);
        }
        let registry_path = dir.path().join("scoria.json");
        let doc = serde_json::json!({
            "vaults": {
                "aa00000000000001": { "path": made[0], "ts": 100 },
                "aa00000000000002": { "path": made[1], "ts": 300 },
                "aa00000000000003": { "path": made[2], "ts": 200 },
            }
        });
        std::fs::write(&registry_path, serde_json::to_vec(&doc).unwrap()).unwrap();
        let registry = VaultRegistry::load(&registry_path).unwrap();
        let mut rows: Vec<(i64, String)> = registry
            .vaults()
            .into_iter()
            .filter(|(_, e)| e.path.is_dir())
            .map(|(_, e)| (e.ts, e.name()))
            .collect();
        rows.sort_by_key(|(ts, _)| std::cmp::Reverse(*ts));
        let names: Vec<&str> = rows.iter().map(|(_, n)| n.as_str()).collect();
        assert_eq!(names, ["second", "third", "first"]);
    }

    /// A row is the folder's name over its *parent's* path, which is what
    /// Obsidian's `.recent-vaults-list-item-name` and `-path` hold.
    #[test]
    fn a_row_is_the_name_over_the_parent_folder() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Field notes");
        std::fs::create_dir_all(&path).unwrap();
        let row = Row {
            id: "aa00000000000001".into(),
            name: path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned()
                .into(),
            parent: path.parent().unwrap().display().to_string().into(),
            path: path.clone(),
        };
        assert_eq!(row.name.as_ref(), "Field notes");
        assert_eq!(row.parent.as_ref(), dir.path().display().to_string());
        assert!(!row.parent.as_ref().ends_with("Field notes"));
    }

    #[test]
    fn a_backslash_path_can_wrap_after_each_separator() {
        assert_eq!(
            wrappable(r"C:\Users\me\Notes"),
            "C:\\\u{200B}Users\\\u{200B}me\\\u{200B}Notes"
        );
        assert_eq!(wrappable("/home/me/Notes"), "/home/me/Notes");
    }

    /// "Create new vault" makes the folder and the `.obsidian` in it.
    #[test]
    fn creating_a_vault_writes_the_config_folder() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("New vault");
        make_vault(&root).unwrap();
        assert!(root.join(".obsidian").is_dir());
    }

    #[test]
    fn validates_vault_names() {
        assert_eq!(validate_vault_name("  Notes  "), Ok("Notes".to_string()));
        assert!(validate_vault_name("").is_err());
        assert!(validate_vault_name("   ").is_err());
        assert!(validate_vault_name(".").is_err());
        assert!(validate_vault_name("..").is_err());
        assert!(validate_vault_name("a/b").is_err());
        assert!(validate_vault_name(r"a\b").is_err());
    }

    #[test]
    fn relocate_vault_updates_registry_entry_and_preserves_metadata() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("OldVault");
        let new = dir.path().join("NewVault");
        std::fs::create_dir_all(old.join(".obsidian")).unwrap();
        let registry_path = dir.path().join("scoria.json");
        let doc = serde_json::json!({
            "vaults": {
                "aa00000000000001": { "path": old, "ts": 42, "open": true, "custom": "keep" }
            }
        });
        std::fs::write(&registry_path, serde_json::to_vec(&doc).unwrap()).unwrap();

        let moved = relocate_vault("aa00000000000001", &old, &new, Some(&registry_path)).unwrap();
        assert_eq!(moved, new);
        assert!(!old.exists());
        assert!(new.join(".obsidian").is_dir());

        let reloaded = VaultRegistry::load(&registry_path).unwrap();
        let (_, entry) = reloaded.vaults()[0];
        assert_eq!(entry.path, new);
        assert_eq!(entry.ts, 42);
        assert!(entry.open);
        assert_eq!(entry.extra.get("custom"), Some(&serde_json::json!("keep")));
    }

    #[test]
    fn move_vault_refuses_moving_into_itself_or_colliding() {
        let dir = tempfile::tempdir().unwrap();
        let vault = dir.path().join("Alpha");
        let nested = vault.join("Sub");
        let dest = dir.path().join("Dest");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::create_dir_all(dest.join("Alpha")).unwrap();

        assert!(move_vault("id", &vault, &vault).is_err());
        assert!(move_vault("id", &vault, &nested).is_err());
        assert!(move_vault("id", &vault, &dest).is_err());
    }

    #[test]
    fn rename_vault_refuses_collision_and_invalid_names() {
        let dir = tempfile::tempdir().unwrap();
        let alpha = dir.path().join("Alpha");
        let beta = dir.path().join("Beta");
        std::fs::create_dir_all(&alpha).unwrap();
        std::fs::create_dir_all(&beta).unwrap();

        assert!(rename_vault("id", &alpha, "").is_err());
        assert!(rename_vault("id", &alpha, "a/b").is_err());
        assert!(rename_vault("id", &alpha, "Beta").is_err());
    }
}
