//! What Scoria's hand-drawn elements tell assistive technology.
//!
//! gpui hands a tree of AccessKit nodes to the platform (AT-SPI on Linux,
//! UI Automation on Windows, NSAccessibility on macOS) while a screen reader
//! or another client is listening, and builds nothing otherwise. An element
//! is in that tree when it has an element id and a role, and only then; a
//! `div` has neither until it is given them. [`Accessible`] is how a surface
//! gives them: one call per element, named for what the element is, so every
//! button in the app answers the same way and a change to how a button is
//! described is made here once.
//!
//! The names are Obsidian's: the string its element carries in `aria-label`,
//! which is also its tooltip (`docs/scoria/Accessibility.md` records what was
//! read and how). The roles are not always Obsidian's. Its ribbon and pane
//! header buttons are `div`s with a label and no role, which Chromium exposes
//! as a named `generic`; gpui leaves a generic container out of the tree, and
//! a screen reader that is not told a thing is a button does not say so.
//! Scoria says button.
//!
//! Nothing here makes an element reachable from the keyboard. The tree
//! describes; focus order and what Enter and Space do stay the element's own
//! business, and are held to what Obsidian does on the same element.

use accesskit::{ActionData, Live, Node, NodeId, TextPosition, TextSelection};
use gpui::{
    canvas, AccessibleAction, App, ClickEvent, ElementId, GlobalElementId, IntoElement,
    Orientation, Role, SharedString, StatefulInteractiveElement, Styled, Toggled, Window,
};
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::hash::{Hash, Hasher};
use std::rc::Rc;

/// The role, name and state of an element, for the ones Scoria draws itself.
///
/// Implemented for everything with an element id (`div().id(…)`), which is
/// what gpui needs to give a node an identity that lasts from frame to frame.
/// An element with an `on_click` is given the `click` action by gpui, and a
/// client's click arrives as a press and release at the element's centre, so
/// the element needs to be on screen and unobscured to take it.
pub trait Accessible: StatefulInteractiveElement + Sized {
    /// A button called `name`.
    fn a11y_button(self, name: impl Into<SharedString>) -> Self {
        self.role(Role::Button).aria_label(said(name))
    }

    /// A button called `name` that stays down: `pressed` says whether it is.
    /// AT-SPI reports it as a toggle button with or without `pressed`.
    fn a11y_toggle_button(self, name: impl Into<SharedString>, pressed: bool) -> Self {
        self.a11y_button(name).aria_toggled(toggled(pressed))
    }

    /// A button that cannot act now: Navigate back with nowhere to go back
    /// to, which Obsidian marks `aria-disabled`. It stays in the tree, as it
    /// stays on screen, and its node says it is unavailable. No AT-SPI
    /// client hears it: `accesskit_atspi_common` 0.19.1 gives every button
    /// `enabled sensitive` whatever the node says. gpui has no builder for
    /// it; it is set on the raw node, so an element takes this or
    /// [`a11y_dialog`](Accessible::a11y_dialog), not both.
    fn a11y_disabled(self, disabled: bool) -> Self {
        if disabled {
            self.a11y_synthetic_children(|builder| builder.parent_node().set_disabled())
        } else {
            self
        }
    }

    /// A check box called `name`, ticked or not: a confirmation's "Don't
    /// ask again", the one check box of Obsidian's that has a name (probe
    /// of 2026-12-25; a setting row's toggle is a check box without one).
    fn a11y_checkbox(self, name: impl Into<SharedString>, checked: bool) -> Self {
        self.role(Role::CheckBox)
            .aria_label(said(name))
            .aria_toggled(toggled(checked))
    }

    /// A setting row's button: named by its label ("Check for updates"),
    /// as Obsidian's `<button>` is by its text, and described by its row's
    /// title, which says of what. A row a plugin made of the button alone
    /// has the label for a title, and that is said once.
    fn a11y_row_button(self, label: impl Into<SharedString>, row: impl Into<SharedString>) -> Self {
        let (label, row) = (label.into(), row.into());
        let said_twice = row == label;
        let button = self.a11y_button(label);
        if said_twice {
            button
        } else {
            button.a11y_described(row)
        }
    }

    /// A click handler that answers a client's `click` itself, wherever the
    /// element is: gpui's own answer is a press at the node's centre, which
    /// a control scrolled out of its pane's sight never gets, and a section
    /// of Settings is longer than its window. The mouse's click and the
    /// client's run the same closure; the client's comes as a keyboard
    /// click, with no position and no modifiers.
    fn a11y_on_click(
        self,
        listener: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        let listener = Rc::new(listener);
        let asked = listener.clone();
        self.on_click(move |event, window, cx| listener(event, window, cx))
            .on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
                asked(&ClickEvent::default(), window, cx)
            })
    }

    /// What a control is for, beyond its name: a setting row's description
    /// under its title. Nothing is said for an empty one.
    fn a11y_described(self, description: impl Into<SharedString>) -> Self {
        let description = description.into();
        if description.is_empty() {
            self
        } else {
            self.aria_description(said(description))
        }
    }

    /// A setting row's toggle: a switch named by the row's title and
    /// described by the text under it, on or off. Obsidian's is an
    /// `<input type="checkbox">` inside a `label.checkbox-container` with
    /// no text: a `checkbox` with `checked` and **no name** (probe of
    /// 2026-12-25, `accessibility-settings.mjs`). The name here is the
    /// row's own title, which is the one string a person reads the toggle
    /// by; it is a departure, and a deliberate one. AT-SPI has no switch:
    /// it is told as a toggle button, `pressed` while it is on.
    fn a11y_switch(
        self,
        name: impl Into<SharedString>,
        description: impl Into<SharedString>,
        on: bool,
    ) -> Self {
        self.role(Role::Switch)
            .aria_label(said(name))
            .a11y_described(description)
            .aria_toggled(toggled(on))
    }

    /// A dropdown's closed face: a combo box named by its row's title,
    /// holding the option it shows, and `expanded` while its list is up.
    /// Obsidian's is a `<select>`: a `combobox` with its value, `expanded`
    /// and no name. The list, while it is up, is a
    /// [`a11y_list_box`](Accessible::a11y_list_box) of
    /// [`a11y_option`](Accessible::a11y_option)s drawn after the face.
    ///
    /// The value is also told as a child, the way Chromium tells a
    /// `<select>`'s (a `MenuListPopup` of `option`s under the combo box):
    /// one selected option named by the value. AT-SPI has no string value
    /// for a combo box and its adapter drops `expanded`, so on Linux the
    /// child is the only place the value is. `disabled` is a control that
    /// takes no click (a plugin's disabled row), set on the raw node
    /// here because the child already takes the element's one closure.
    fn a11y_combo_box(self, combo: ComboBox) -> Self {
        let ComboBox {
            name,
            description,
            value,
            expanded,
            disabled,
        } = combo;
        let shown = value.clone();
        self.role(Role::ComboBox)
            .aria_label(said(name))
            .a11y_described(description)
            .aria_value(said(value))
            .aria_expanded(expanded)
            .a11y_synthetic_children(move |builder| {
                if disabled {
                    builder.parent_node().set_disabled();
                }
                if shown.is_empty() {
                    return;
                }
                let mut option = Node::new(Role::MenuListOption);
                option.set_label(said(shown.clone()).to_string());
                option.set_selected(true);
                if let Some(bounds) = builder.parent_node().bounds() {
                    option.set_bounds(bounds);
                }
                let id = builder.synthetic_node_id("combo-value");
                builder.push_child(id, option);
            })
    }

    /// A slider: named by its row's title, with its number, its ends and
    /// its step, and the text drawn beside it ("16", "100%") as its value.
    /// Obsidian's is an `<input type="range">`: a `slider` with its
    /// numbers and no name.
    ///
    /// `on_set` is a client changing it: AT-SPI's `Value.SetCurrentValue`
    /// arrives as `SetValue` with a number, and `Increment` and `Decrement`
    /// are what UI Automation and VoiceOver ask for (AT-SPI has no way to
    /// ask for either). It is handed the value to set, already on the
    /// slider's grid and inside its ends, and only when that differs from
    /// the value now: see [`slider_request`].
    fn a11y_slider(
        self,
        name: impl Into<SharedString>,
        description: impl Into<SharedString>,
        slider: Slider,
        on_set: impl Fn(f64, &mut Window, &mut App) + 'static,
    ) -> Self {
        let on_set = Rc::new(on_set);
        let mut element = self
            .role(Role::Slider)
            .aria_label(said(name))
            .a11y_described(description)
            .aria_orientation(Orientation::Horizontal)
            .aria_numeric_value(slider.value)
            .aria_min_numeric_value(slider.min)
            .aria_max_numeric_value(slider.max)
            .aria_numeric_value_step(slider.step);
        if !slider.shown.is_empty() {
            element = element.aria_value(said(slider.shown.clone()));
        }
        for action in [
            AccessibleAction::SetValue,
            AccessibleAction::Increment,
            AccessibleAction::Decrement,
        ] {
            let (on_set, slider) = (on_set.clone(), slider.clone());
            element = element.on_a11y_action(action, move |data, window, cx| {
                if let Some(value) = slider_request(&slider, action, data) {
                    on_set(value, window, cx);
                }
            });
        }
        element
    }

    /// A text setting's closed face: Scoria draws a field's value as plain
    /// text until a click opens the real input in its place, so the face
    /// is what stands for the field in the tree: a text input named by its
    /// row's title, holding the value, with the placeholder told as one.
    /// Its `click` opens the input, which then has the focus and the text
    /// interface. Obsidian's `<input type="text">` is a `textbox` named by
    /// its placeholder, or by nothing when it has none (a number field, a
    /// text area).
    fn a11y_field_face(
        self,
        name: impl Into<SharedString>,
        description: impl Into<SharedString>,
        value: impl Into<SharedString>,
        placeholder: impl Into<SharedString>,
    ) -> Self {
        let placeholder = placeholder.into();
        let element = self
            .role(Role::TextInput)
            .aria_label(said(name))
            .a11y_described(description)
            .aria_value(said(value));
        if placeholder.is_empty() {
            element
        } else {
            element.aria_placeholder(said(placeholder))
        }
    }

    /// A colour swatch that opens a picker: the Appearance tab's accent.
    /// Named by its row's title and holding the colour stored (a hex, or
    /// nothing at the default), as Obsidian's `<input type="color">` is a
    /// `ColorWell` with its value and no name. AT-SPI calls it a button.
    fn a11y_color_well(
        self,
        name: impl Into<SharedString>,
        description: impl Into<SharedString>,
        value: impl Into<SharedString>,
    ) -> Self {
        self.role(Role::ColorWell)
            .aria_label(said(name))
            .a11y_described(description)
            .aria_value(said(value))
    }

    /// A heading: a section's title inside a Settings tab, which a screen
    /// reader's heading keys stop at. Text has no node of its own.
    fn a11y_heading(self, name: impl Into<SharedString>, level: usize) -> Self {
        self.role(Role::Heading)
            .aria_label(said(name))
            .aria_level(level)
    }

    /// A list that is read, not picked from: the Hotkeys tab's commands,
    /// the pinned commands. `size` is how many rows it has, drawn or not.
    fn a11y_list(self, size: usize) -> Self {
        self.role(Role::List).aria_size_of_set(size)
    }

    /// A row of such a list, named by its text; `set` is its position
    /// counted from 1 and the list's size.
    fn a11y_list_item(self, name: impl Into<SharedString>, set: (usize, usize)) -> Self {
        self.role(Role::ListItem)
            .aria_label(said(name))
            .aria_position_in_set(set.0.saturating_sub(1))
            .aria_size_of_set(set.1)
    }

    /// A group of controls laid out along `orientation`. It has no name of
    /// its own: a name is what a person would be told on entering it, and
    /// Scoria only uses the strings Obsidian shows.
    fn a11y_toolbar(self, orientation: Orientation) -> Self {
        self.role(Role::Toolbar).aria_orientation(orientation)
    }

    /// A tree: the element its rows are in. It has no name, as Obsidian's
    /// trees have none (they are not trees there at all: a pane's rows are
    /// unnamed `group`s or nothing, probe of 2026-12-24).
    ///
    /// For the keyboard's row to be told as the focus, the element that
    /// holds the keyboard has to be the tree or something around it, with a
    /// node: gpui reports a row that claims
    /// [`a11y_tree_row`](Accessible::a11y_tree_row)'s `keyboard` only while
    /// the focused node is above it.
    fn a11y_tree(self) -> Self {
        self.role(Role::Tree)
    }

    /// A pane that holds the keyboard for a tree inside it: Files and
    /// Bookmarks keep it on the whole pane, header included, so the pane is
    /// what has to have a node. Without a row of the keyboard's it is all a
    /// screen reader has to stand on.
    fn a11y_pane(self) -> Self {
        self.role(Role::Group)
    }

    /// What a tree's row is, apart from its name: how deep (`level` counts
    /// from 1), whether it is open (`None` for a row with nothing under
    /// it), and whether it is the pane's marked row (Obsidian's `is-active`:
    /// the open file in Files, the heading the caret is under in Outline),
    /// which is told as selected. A row that is not marked says nothing
    /// about selection, since the panes without a mark have no selection.
    fn a11y_tree_item(self, level: usize, expanded: Option<bool>, marked: bool) -> Self {
        let mut element = self.role(Role::TreeItem).aria_level(level);
        if let Some(expanded) = expanded {
            element = element.aria_expanded(expanded);
        }
        if marked {
            element = element.aria_selected(true);
        }
        element
    }

    /// A tree row's name, its place among the rows under the same parent
    /// (`set` is the position counted from 1 and the size, from
    /// [`set_positions`]) and whether it is the keyboard's row (Obsidian's
    /// `has-focus` ring) in a pane that has the keyboard. The name is the
    /// row's text, which is all Obsidian gives a row. The keyboard's row is
    /// the tree's active descendant: the pane keeps the focus, as it does
    /// in Obsidian, and the row is what a screen reader is told it is on.
    /// At most one row of a window may claim it in a frame.
    ///
    /// AccessKit counts a position from zero (its adapters add the one), so
    /// that is what it is handed. Its adapters take the size of a set from
    /// the row's container and not from the row, which a tree drawn as a
    /// flat list of rows cannot answer for more than one set; the row says
    /// its own set's size all the same, which is what the property means,
    /// and until an adapter reads it a client is told the position alone
    /// (`docs/scoria/Accessibility.md`, "What reaches AT-SPI").
    fn a11y_tree_row(
        self,
        name: impl Into<SharedString>,
        set: (usize, usize),
        keyboard: bool,
    ) -> Self {
        let element = self
            .aria_label(said(name))
            .aria_position_in_set(set.0.saturating_sub(1))
            .aria_size_of_set(set.1);
        if keyboard {
            element.aria_active_descendant()
        } else {
            element
        }
    }

    /// A one-line text field: its name, what it holds, and where the caret
    /// and the selection are in it. See [`TextField`].
    ///
    /// The text is told twice, as the node's value and as text runs under
    /// it. The runs are what makes a platform's text interface (AT-SPI's
    /// `Text`, UI Automation's text pattern) answer for the field at all:
    /// AccessKit offers it only for a text input that has them, and a screen
    /// reader reads a character, a word or the selection through it. The
    /// runs are not elements, so they are synthetic children, and the
    /// selection, which gpui has no builder for, is set on the raw node from
    /// the same place.
    ///
    /// `on_select` is a client moving the caret or the selection (AT-SPI's
    /// `SetCaretOffset` and `SetSelection`, which a screen reader's review
    /// commands and a braille display's routing keys use): it is handed the
    /// new anchor and head as byte offsets into the text this frame told.
    fn a11y_text_field(
        self,
        field: TextField,
        on_select: impl Fn(usize, usize, &mut Window, &mut App) + 'static,
    ) -> Self {
        let TextField {
            search,
            name,
            text,
            anchor,
            head,
            list,
        } = field;
        // A NUL as a space, which is as long: the offsets still hold
        // (see [`said`]).
        let text = if text.contains('\0') {
            text.replace('\0', " ")
        } else {
            text
        };
        let mut element = self
            .role(if search {
                Role::SearchInput
            } else {
                Role::TextInput
            })
            .aria_value(text.clone());
        if !name.is_empty() {
            element = element
                .aria_label(said(name.clone()))
                .aria_placeholder(said(name));
        }
        // The runs' node ids exist only once the field's own node does, at
        // prepaint; the request for a selection names them, long after.
        let told: Rc<RefCell<Vec<(NodeId, TextRun)>>> = Rc::default();
        let asked = told.clone();
        element = element.on_a11y_action(
            AccessibleAction::SetTextSelection,
            move |data, window, cx| {
                let Some(ActionData::SetTextSelection(selection)) = data else {
                    return;
                };
                let offsets = {
                    let told = asked.borrow();
                    let offset = |position: &TextPosition| {
                        let run = told.iter().position(|(id, _)| *id == position.node)?;
                        let runs: Vec<&TextRun> = told.iter().map(|(_, run)| run).collect();
                        Some(text_offset(&runs, run, position.character_index))
                    };
                    offset(&selection.anchor).zip(offset(&selection.focus))
                };
                if let Some((anchor, head)) = offsets {
                    on_select(anchor, head, window, cx);
                }
            },
        );
        element.a11y_synthetic_children(move |builder| {
            let runs = text_runs(&text);
            // A run has no box of its own to measure; it is given the
            // field's, so a client asking where the text is gets the field.
            let bounds = builder.parent_node().bounds();
            let ids: Vec<NodeId> = (0..runs.len())
                .map(|ix| builder.synthetic_node_id(("text-run", ix)))
                .collect();
            let position = |offset: usize| {
                let (run, character_index) = text_position(&runs, offset);
                TextPosition {
                    node: ids[run],
                    character_index,
                }
            };
            let selection = TextSelection {
                anchor: position(anchor),
                focus: position(head),
            };
            for (id, run) in ids.iter().zip(&runs) {
                let mut node = Node::new(Role::TextRun);
                node.set_value(run.value.clone());
                node.set_character_lengths(run.character_lengths.clone());
                node.set_word_starts(run.word_starts.clone());
                if let Some(bounds) = bounds {
                    node.set_bounds(bounds);
                }
                builder.push_child(*id, node);
            }
            builder.parent_node().set_text_selection(selection);
            if let Some(list) = &list {
                list.write(builder.parent_node());
            }
            *told.borrow_mut() = ids.into_iter().zip(runs).collect();
        })
    }

    /// A list box: the element the rows of a list to pick from are in, the
    /// command palette's, the quick switcher's, a chooser's and the editor's
    /// suggestion popup. It has no name, as the lists have none in Obsidian
    /// (they are no lists there at all: a `div` of `div`s, the picked row
    /// marked by a class, probe of 2026-12-24). `size` is how many rows the
    /// list has, drawn or not: AccessKit's adapters read a row's set size
    /// from its container, and a flat list is one set, so here it arrives.
    fn a11y_list_box(self, size: usize) -> Self {
        self.role(Role::ListBox).aria_size_of_set(size)
    }

    /// A row of a list box: an option named by the row's text, its place
    /// among all the list's rows (`set` is the position counted from 1 and
    /// the size, since a list draws only the rows in view), and whether it
    /// is the row Enter takes (Obsidian's `is-selected`), which is told as
    /// selected; every other row says it is not, as an option does.
    ///
    /// That the keyboard is on the row is not said here. The keyboard is in
    /// a field beside the list, not above it, so gpui's active descendant
    /// does not apply; the field names the row instead, see [`ListFocus`].
    fn a11y_option(
        self,
        name: impl Into<SharedString>,
        set: (usize, usize),
        selected: bool,
    ) -> Self {
        self.role(Role::ListBoxOption)
            .aria_label(said(name))
            .aria_position_in_set(set.0.saturating_sub(1))
            .aria_size_of_set(set.1)
            .aria_selected(selected)
    }

    /// A tab list: the element a tab group's headers are in, the strip over
    /// a group of the main area and the row of icons over a sidebar. It has
    /// no name (Obsidian's container is ignored in its tree). `size` is how
    /// many tabs the group has; as with a list box, AccessKit's adapters
    /// read a tab's set size from here. They read it from here for
    /// everything else in the strip as well, so the "New tab" button and a
    /// tab's "Close" carry the number too, without a position to go with it.
    fn a11y_tab_list(self, size: usize) -> Self {
        self.role(Role::TabList).aria_size_of_set(size)
    }

    /// A tab's header: named by the tab's title, or by the pane's name for
    /// a sidebar's icon (the `aria-label` of Obsidian's
    /// `.workspace-tab-header`, which Chromium exposes as a `group` of that
    /// name, probe of 2026-12-24), its place among the group's tabs (`set`
    /// is the position counted from 1 and the size), and whether it is the
    /// group's active tab (Obsidian's `is-active`), which is told as
    /// selected; every other tab says it is not. Each group has its own
    /// selected tab, as each has its own tab list.
    fn a11y_tab(self, name: impl Into<SharedString>, set: (usize, usize), selected: bool) -> Self {
        self.role(Role::Tab)
            .aria_label(said(name))
            .aria_position_in_set(set.0.saturating_sub(1))
            .aria_size_of_set(set.1)
            .aria_selected(selected)
    }

    /// A modal: a dialog that takes the keyboard and the pointer from the
    /// window behind it, which stays in the tree as it stays on screen (and
    /// as Obsidian's stays in Chromium's). `name` is the modal's title, the
    /// text Obsidian draws in `.modal-title`; a modal without one (the
    /// command palette, the quick switcher, a chooser) has no name.
    /// `description` is what the modal asks or says under its title, if it
    /// says anything.
    ///
    /// The one modal of Obsidian's whose tree was read, the command
    /// palette, is no dialog: a `generic` around a text box, with nothing
    /// to say the rest of the window is out of reach (probe of 2026-12-24).
    /// That it is modal has no gpui builder, so it is set on the raw node.
    ///
    /// A dialog is told as the focus only if it is the element that tracks
    /// the focused handle. A modal whose keyboard is in a field of its own
    /// must not track that handle on the dialog as well: two nodes of one
    /// frame claiming the focus is a panic in a debug build.
    fn a11y_dialog(self, name: Option<SharedString>, description: Option<SharedString>) -> Self {
        let mut element = self.role(Role::Dialog);
        if let Some(name) = name {
            element = element.aria_label(said(name));
        }
        if let Some(description) = description.filter(|text| !text.is_empty()) {
            element = element.aria_description(said(description));
        }
        element.a11y_synthetic_children(|builder| builder.parent_node().set_modal())
    }

    /// The control of a dialog the keyboard is on, where the dialog itself
    /// holds the keyboard and moves a ring among its controls: told as the
    /// focus, the way a tree's keyboard row is. At most one element of a
    /// window may claim it in a frame, and only under the focused node.
    fn a11y_keyboard(self, here: bool) -> Self {
        if here {
            self.aria_active_descendant()
        } else {
            self
        }
    }

    /// A notice: the message that comes up in the window's corner and goes
    /// again by itself. Its text is its name, and it is a polite live
    /// region, so a screen reader says the text when the notice comes up
    /// (and again if the text changes) without the focus going anywhere:
    /// polite, because a notice reports what was done and interrupts
    /// nothing. The role is an alert, which AT-SPI calls a notification.
    /// gpui has no builder for a live region; it is set on the raw node.
    fn a11y_notice(self, text: impl Into<SharedString>) -> Self {
        self.role(Role::Alert)
            .aria_label(said(text))
            .a11y_synthetic_children(|builder| builder.parent_node().set_live(Live::Polite))
    }
}

/// What ties a text field to the list its Up and Down move through: the
/// combobox pattern, in which the field keeps the keyboard, says which list
/// it controls (AT-SPI's `controller-for`) and names the list's highlighted
/// row as its active descendant, which AccessKit's adapters report as the
/// focus. So a screen reader is told the row as the arrows move, though the
/// keyboard never leaves the field.
///
/// gpui has a builder for neither relation, and both take the node id of
/// another element, which gpui does not hand out. The id is the hash of the
/// element's id path, though, and `Window::with_global_id` builds the path
/// of any id under the element being drawn. So the surface draws
/// [`ListFocus::probe`] before the field, as a child of an element that is
/// around both the field and the list, and says by what ids the list and
/// the row are reached from there; the probe works the two node ids out in
/// prepaint, and the field, prepainted after it, writes them on its own
/// node ([`TextField::list`]). A row that is no node of the frame leaves
/// the focus on the field (AccessKit ignores an active descendant that is
/// not in the tree); a controlled list that is not in the tree it does not
/// forgive, so the surface names the list only in a frame it draws it in.
#[derive(Clone, Default)]
pub struct ListFocus(Rc<Cell<ListNodes>>);

/// The node of the list a field controls and of the list's highlighted row.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct ListNodes {
    list: Option<NodeId>,
    row: Option<NodeId>,
}

impl ListFocus {
    /// An element of no size that works out the node ids of the list and of
    /// its highlighted row. `list` is `None` in a frame that draws no list;
    /// otherwise the ids from the probe's parent down to the element with
    /// [`Accessible::a11y_list_box`] (or a tree), every element with an id
    /// on the way included, and then the ids from the list down to the
    /// highlighted row, if a row is highlighted.
    pub fn probe(
        &self,
        list: Option<(Vec<ElementId>, Option<Vec<ElementId>>)>,
    ) -> impl IntoElement {
        let nodes = self.0.clone();
        canvas(
            move |_, window, _| {
                let found = match &list {
                    // With nobody listening no tree is built, and the ids
                    // are not worth working out.
                    Some((list, row)) if window.is_a11y_active() => ListNodes {
                        list: node_id(window, list, &[]),
                        row: row.as_ref().and_then(|row| node_id(window, list, row)),
                    },
                    _ => ListNodes::default(),
                };
                nodes.set(found);
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_0()
    }

    /// The two relations, on the field's node.
    fn write(&self, node: &mut Node) {
        let ListNodes { list, row } = self.0.get();
        if let Some(list) = list {
            node.set_controls(vec![list]);
        }
        if let Some(row) = row {
            node.set_active_descendant(row);
        }
    }
}

/// The node id gpui gives the element reached by the ids of `path` and then
/// of `rest` from the element being drawn. A node's id is the hash of its
/// element's id path, and a [`GlobalElementId`] hashes as that number.
fn node_id(window: &mut Window, path: &[ElementId], rest: &[ElementId]) -> Option<NodeId> {
    let (first, path, rest) = match (path.split_first(), rest.split_first()) {
        (Some((first, path)), _) => (first, path, rest),
        (None, Some((first, rest))) => (first, rest, &[][..]),
        (None, None) => return None,
    };
    if path.is_empty() && rest.is_empty() {
        return Some(window.with_global_id(first.clone(), |id, _| path_hash(id)));
    }
    window.with_id(first.clone(), |window| node_id(window, path, rest))
}

/// The number a [`GlobalElementId`] hashes as: it writes one `u64`, the
/// hash of its path, and nothing else.
fn path_hash(id: &GlobalElementId) -> NodeId {
    struct Written(u64);
    impl Hasher for Written {
        fn write(&mut self, _: &[u8]) {}
        fn write_u64(&mut self, n: u64) {
            self.0 = n;
        }
        fn finish(&self) -> u64 {
            self.0
        }
    }
    let mut written = Written(0);
    id.hash(&mut written);
    NodeId(written.finish())
}

/// Each row's position among its siblings and how many they are, from the
/// rows' depths in the order they are drawn: the rows under one parent are
/// the ones at the same depth with nothing shallower between them. A tree
/// drawn as a flat list has no other record of it, and a virtualized one
/// draws only some of its rows, so a client cannot count them itself.
pub fn set_positions(depths: impl IntoIterator<Item = usize>) -> Vec<(usize, usize)> {
    fn close(sets: Vec<Vec<usize>>, out: &mut [(usize, usize)]) {
        for set in sets {
            for ix in &set {
                out[*ix].1 = set.len();
            }
        }
    }
    let mut out: Vec<(usize, usize)> = Vec::new();
    // The set still being walked at each depth.
    let mut open: Vec<Vec<usize>> = Vec::new();
    for (ix, depth) in depths.into_iter().enumerate() {
        if open.len() > depth + 1 {
            close(open.split_off(depth + 1), &mut out);
        }
        // A row more than one level under the row before it (an h3 right
        // under an h1) opens the levels between them empty.
        open.resize_with(depth + 1, Vec::new);
        open[depth].push(ix);
        out.push((open[depth].len(), 0));
    }
    close(open, &mut out);
    out
}

/// `name`'s position, counted from 1, among the tabs of `tabs` that are
/// shown (each is its name and whether it is), and how many are shown:
/// what a sidebar's tab says of its place, since a pane whose plugin is off
/// has no tab. `None` when no tab has that name. A tab that is not shown
/// gets the position it would have, and nothing draws it.
pub fn shown_position(tabs: &[(&str, bool)], name: &str) -> Option<(usize, usize)> {
    let at = tabs.iter().position(|(tab, _)| *tab == name)?;
    let shown = |tabs: &[(&str, bool)]| tabs.iter().filter(|(_, on)| *on).count();
    Some((shown(&tabs[..at]) + 1, shown(tabs)))
}

/// The name of the view header's mode switch: Obsidian's `aria-label`, three
/// lines there ("Current view: editing", "Click to read", "Ctrl+Click to open
/// to the right") that reach Chromium's tree joined by spaces, which is the
/// form a name can have here. Live Preview and source mode are both
/// "editing" (probe of 2026-12-25).
pub fn mode_switch_name(reading: bool) -> &'static str {
    if reading {
        "Current view: reading Click to edit Ctrl+Click to open to the right"
    } else {
        "Current view: editing Click to read Ctrl+Click to open to the right"
    }
}

/// The name of a sidebar's collapse toggle. Obsidian 1.15.1 gives the two
/// none at all (`aria-label=""`; a hover says "Collapse" or "Expand" for
/// either); these are the labels 1.16.2 gave them when it made them buttons,
/// taken early because a button without a name tells a screen reader
/// nothing, and "Collapse" would not say which sidebar.
pub fn sidebar_toggle_name(left: bool) -> &'static str {
    if left {
        "Toggle left sidebar"
    } else {
        "Toggle right sidebar"
    }
}

/// A string as assistive technology is told it: without its NUL characters.
/// A name, a description or a value goes to a Linux screen reader as a
/// D-Bus string, which cannot hold one, and the accessibility bus drops the
/// whole application for sending it: one heading `# a\0b` in the Outline,
/// one installed plugin whose manifest names it so, and the window is gone
/// from the tree until Scoria is started again. A NUL draws as nothing, so
/// what is told is still what is read on screen.
pub fn said(text: impl Into<SharedString>) -> SharedString {
    let text = text.into();
    if text.contains('\0') {
        text.replace('\0', "").into()
    } else {
        text
    }
}

/// What a dropdown's closed face tells assistive technology: see
/// [`Accessible::a11y_combo_box`].
pub struct ComboBox {
    /// The row's title.
    pub name: SharedString,
    /// The text under the title; empty for none.
    pub description: SharedString,
    /// The option shown.
    pub value: SharedString,
    /// Whether the option list is up.
    pub expanded: bool,
    /// A control that takes no click.
    pub disabled: bool,
}

/// A slider's numbers and the text drawn beside it: see
/// [`Accessible::a11y_slider`].
#[derive(Clone, Debug, PartialEq)]
pub struct Slider {
    pub value: f64,
    pub min: f64,
    pub max: f64,
    /// The distance between two values the slider can hold; not above zero
    /// for a slider without a grid.
    pub step: f64,
    /// What is drawn beside the track: "16", "100%". Empty for nothing.
    pub shown: SharedString,
}

/// The value a client's request sets a slider to, or `None` when the
/// request changes nothing or is not one a slider answers. `SetValue` with
/// a number goes to the nearest value on the slider's grid (the values a
/// click on its track can reach: the least plus a whole number of steps),
/// `Increment` and `Decrement` one step up or down; all three stop at the
/// ends, and the far end is always one of the values. A number that is not
/// one (`NaN`) is refused.
pub fn slider_request(
    slider: &Slider,
    action: AccessibleAction,
    data: Option<&ActionData>,
) -> Option<f64> {
    let (low, high) = (slider.min.min(slider.max), slider.min.max(slider.max));
    let step = if slider.step > 0. { slider.step } else { 1. };
    let asked = match (action, data) {
        (AccessibleAction::SetValue, Some(ActionData::NumericValue(value))) => *value,
        (AccessibleAction::Increment, _) => slider.value + step,
        (AccessibleAction::Decrement, _) => slider.value - step,
        _ => return None,
    };
    if asked.is_nan() {
        return None;
    }
    let asked = asked.clamp(low, high);
    // The far end is a value of its own even where the range is no whole
    // number of steps: a track's last cell is the most it holds.
    let value = if asked >= high {
        high
    } else {
        (low + ((asked - low) / step).round() * step).min(high)
    };
    ((value - slider.value).abs() > 1e-9).then_some(value)
}

/// What a text field tells assistive technology.
///
/// `name` is the field's placeholder, because that is the name Obsidian's
/// fields have: none of its inputs carries an `aria-label` or a `<label>`,
/// and Chromium names an unlabelled input by its placeholder ("Select a
/// command...", "Search...", probe of 2026-12-24). It is told as the
/// placeholder too, as Chromium tells it. A field without a placeholder has
/// no name, in Obsidian and here. `search` is an `<input type="search">`,
/// the panes' filters and the Search pane's field, which Chromium calls a
/// search box. `anchor` and `head` are byte offsets into `text`, the head
/// being where the caret is. `list` is the list the field's Up and Down
/// move through, if it has one: see [`ListFocus`].
pub struct TextField {
    pub search: bool,
    pub name: SharedString,
    pub text: String,
    pub anchor: usize,
    pub head: usize,
    pub list: Option<ListFocus>,
}

/// One AccessKit text run: a stretch of a field's text with the byte length
/// of each of its characters and the characters its words start at.
#[derive(Debug, PartialEq)]
struct TextRun {
    value: String,
    character_lengths: Vec<u8>,
    word_starts: Vec<u8>,
}

/// AccessKit indexes a run's characters with a byte, so a run holds at most
/// this many; a longer text is told as several runs in a row.
const RUN_CHARACTERS: usize = 255;

/// A field's text as text runs: always at least one, an empty one for an
/// empty field, since a field with no run has no text interface. A character
/// is a `char`, the unit the field's own Left and Right step by; a word
/// starts at the first character and at every character that follows
/// whitespace, so trailing spaces belong to the word before them, which is
/// AccessKit's convention and the stops the field's Ctrl+Right makes less
/// the spaces.
fn text_runs(text: &str) -> Vec<TextRun> {
    let chars: Vec<char> = text.chars().collect();
    let starts_word =
        |ix: usize| ix == 0 || (chars[ix - 1].is_whitespace() && !chars[ix].is_whitespace());
    let mut runs: Vec<TextRun> = chars
        .chunks(RUN_CHARACTERS)
        .enumerate()
        .map(|(chunk, run)| TextRun {
            value: run.iter().collect(),
            character_lengths: run.iter().map(|c| c.len_utf8() as u8).collect(),
            word_starts: (0..run.len())
                .filter(|ix| starts_word(chunk * RUN_CHARACTERS + ix))
                .map(|ix| ix as u8)
                .collect(),
        })
        .collect();
    if runs.is_empty() {
        runs.push(TextRun {
            value: String::new(),
            character_lengths: Vec::new(),
            word_starts: Vec::new(),
        });
    }
    runs
}

/// The byte offset in the whole text of a character of a run: the inverse of
/// [`text_position`], for a selection a client asks for. A character past
/// the run's end is the run's end.
fn text_offset(runs: &[&TextRun], run: usize, character: usize) -> usize {
    let before: usize = runs[..run].iter().map(|run| run.value.len()).sum();
    let within: usize = runs[run]
        .character_lengths
        .iter()
        .take(character)
        .map(|len| *len as usize)
        .sum();
    before + within
}

/// The run and the character in it that the byte `offset` of the whole text
/// falls on. The end of one run is told as the start of the next, and the
/// end of the text as one past the last run's last character.
fn text_position(runs: &[TextRun], offset: usize) -> (usize, usize) {
    let mut before = 0;
    for (ix, run) in runs.iter().enumerate() {
        let last = ix + 1 == runs.len();
        if offset < before + run.value.len() || last {
            let mut bytes = before;
            let character = run
                .character_lengths
                .iter()
                .take_while(|len| {
                    bytes += **len as usize;
                    bytes <= offset
                })
                .count();
            return (ix, character);
        }
        before += run.value.len();
    }
    (0, 0)
}

impl<E: StatefulInteractiveElement> Accessible for E {}

/// AccessKit's three-valued toggle from a button that is down or up.
fn toggled(pressed: bool) -> Toggled {
    if pressed {
        Toggled::True
    } else {
        Toggled::False
    }
}

/// The control socket's `a11y_tree`: the tree gpui last built for a window,
/// nested the way a client walks it, so a check of a surface's roles and
/// names needs no accessibility bus client. `dump` is
/// `Window::debug_a11y_tree_json`, a flat table of nodes under ephemeral ids;
/// `active` is whether assistive technology is listening, without which gpui
/// builds nothing and a `dump` left from earlier would be stale.
///
/// A node is its `aria` object (gpui's name for a node's role, label, value
/// and states) with its `children` nested and `focused: true` on the one
/// node the platform is told has the focus: the active descendant when a
/// row claims it, the focused element otherwise, the window when the
/// focused element has no node. `outline` is the same tree as indented
/// lines, the form `tools/atspi-probe/dump.py` prints the platform's in.
pub fn tree_report(active: bool, dump: Option<&str>, raw: bool) -> Value {
    let dump = dump
        .filter(|_| active)
        .and_then(|text| serde_json::from_str::<Value>(text).ok());
    let Some(dump) = dump else {
        return json!({"active": active, "tree": Value::Null, "focus": Value::Null, "outline": ""});
    };
    let id = |key: &str| dump.get(key).and_then(Value::as_str);
    let root = id("root");
    let focus = id("active_descendant_focus").or(id("gpui_focus")).or(root);
    let tree = root.map(|root| nest(&dump["nodes"], root, focus, 0));
    let mut lines = Vec::new();
    let mut focused = Value::Null;
    if let Some(tree) = &tree {
        outline(tree, 0, &mut lines, &mut focused);
    }
    let mut report = json!({
        "active": active,
        "frame": dump["frame"],
        "tree": tree,
        "focus": focused,
        "outline": lines.join("\n"),
    });
    if raw {
        report["raw"] = dump;
    }
    report
}

/// One node of gpui's flat table with its children nested under it.
fn nest(nodes: &Value, id: &str, focus: Option<&str>, depth: usize) -> Value {
    let node = &nodes[id];
    let mut out = node
        .get("aria")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    if focus == Some(id) {
        out.insert("focused".into(), json!(true));
    }
    // A table that names a node as its own descendant would never end.
    let children: Vec<Value> = node
        .get("children")
        .and_then(Value::as_array)
        .filter(|_| depth < 64)
        .map(|children| {
            children
                .iter()
                .filter_map(Value::as_str)
                .map(|child| nest(nodes, child, focus, depth + 1))
                .collect()
        })
        .unwrap_or_default();
    if !children.is_empty() {
        out.insert("children".into(), Value::Array(children));
    }
    Value::Object(out)
}

/// The nested tree as one line per node: the role, the name in quotes, then
/// every other property as `key=value`. The focused node (without its
/// children) is left in `focused`.
fn outline(node: &Value, depth: usize, lines: &mut Vec<String>, focused: &mut Value) {
    let Some(map) = node.as_object() else {
        return;
    };
    let mut line = "  ".repeat(depth);
    line.push_str(map.get("role").and_then(Value::as_str).unwrap_or("?"));
    if let Some(label) = map.get("label") {
        line.push_str(&format!(" {label}"));
    }
    let mut rest: Vec<(&String, &Value)> = map
        .iter()
        .filter(|(key, _)| !matches!(key.as_str(), "role" | "label" | "children" | "on_action"))
        .collect();
    rest.sort_by_key(|(key, _)| key.as_str());
    for (key, value) in rest {
        line.push_str(&format!(" {key}={value}"));
    }
    lines.push(line);
    if map.contains_key("focused") {
        let mut own = map.clone();
        own.remove("children");
        *focused = Value::Object(own);
    }
    for child in map
        .get("children")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        outline(child, depth + 1, lines, focused);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// gpui's dump of a window with a tool bar of one button and a focused
    /// field whose list row is the active descendant.
    const DUMP: &str = r#"{
      "root": "d", "gpui_focus": "b", "active_descendant_focus": "c",
      "frame": {"frame_number": 7, "node_count": 4},
      "nodes": {
        "a": {"accesskit_id": "1", "aria": {"role": "Button", "label": "Open graph view", "on_action": ["Click"]}},
        "c": {"accesskit_id": "3", "aria": {"role": "TreeItem", "label": "Alpha", "level": 1, "selected": true}},
        "b": {"accesskit_id": "2", "children": ["c"], "aria": {"role": "Tree"}},
        "d": {"accesskit_id": "0", "children": ["a", "b"], "aria": {"role": "Window", "label": "v - Scoria"}}
      }
    }"#;

    #[test]
    fn the_report_nests_the_nodes_and_marks_the_reported_focus() {
        let report = tree_report(true, Some(DUMP), false);
        assert_eq!(report["active"], true);
        assert_eq!(report["tree"]["role"], "Window");
        assert_eq!(report["tree"]["children"][0]["label"], "Open graph view");
        let row = &report["tree"]["children"][1]["children"][0];
        assert_eq!(row["label"], "Alpha");
        // The active descendant is what the platform is told, not the
        // container gpui's focus is on.
        assert_eq!(row["focused"], true);
        assert!(report["tree"]["children"][1].get("focused").is_none());
        assert_eq!(report["focus"]["label"], "Alpha");
        assert!(report["focus"].get("children").is_none());
        assert_eq!(
            report["outline"],
            "Window \"v - Scoria\"\n  Button \"Open graph view\"\n  Tree\n    TreeItem \"Alpha\" focused=true level=1 selected=true"
        );
        assert!(report.get("raw").is_none());
        assert_eq!(tree_report(true, Some(DUMP), true)["raw"]["root"], "d");
    }

    #[test]
    fn the_focus_falls_back_to_the_element_and_then_to_the_window() {
        let mut dump: Value = serde_json::from_str(DUMP).unwrap();
        dump["active_descendant_focus"] = Value::Null;
        let report = tree_report(true, Some(&dump.to_string()), false);
        assert_eq!(report["focus"]["role"], "Tree");
        dump["gpui_focus"] = Value::Null;
        let report = tree_report(true, Some(&dump.to_string()), false);
        assert_eq!(report["focus"]["role"], "Window");
    }

    #[test]
    fn nothing_is_reported_while_no_client_listens() {
        // A dump left from when one did is stale, and is not passed on.
        for dump in [None, Some(DUMP)] {
            let report = tree_report(false, dump, true);
            assert_eq!(report["active"], false);
            assert!(report["tree"].is_null());
            assert_eq!(report["outline"], "");
        }
        assert!(tree_report(true, Some("not json"), false)["tree"].is_null());
    }

    /// The 2026-12-24 probe of what Obsidian 1.15.1 tells assistive
    /// technology about its text fields, trees and suggestion lists
    /// (`tools/obsidian-probe/accessibility-trees.mjs`).
    const AX: &str =
        include_str!("../../../tools/obsidian-probe/results/2026-12-24-accessibility-trees.json");

    /// A field's accessible name is its placeholder, in Obsidian because
    /// Chromium falls back to it and in Scoria because [`TextField`] is
    /// given it. So the placeholders Scoria's fields are made with have to
    /// be the names in Obsidian's tree, and the two kinds of field the roles
    /// there: a text box, and a search box for the panes' fields.
    #[test]
    fn the_fields_are_named_as_obsidians_tree_names_them() {
        let probe: Value = serde_json::from_str(AX).unwrap();
        let field = |node: &Value| {
            assert_eq!(node["nameFrom"], json!(["placeholder"]), "{node}");
            (
                node["role"].as_str().unwrap().to_string(),
                node["name"].as_str().unwrap().to_string(),
            )
        };
        let observed = [
            (
                field(&probe["s07-palette"]["field"][0]["ax"]),
                include_str!("palette.rs"),
            ),
            (
                field(&probe["s08-switcher"]["field"][0]["ax"]),
                include_str!("switcher.rs"),
            ),
        ];
        assert_eq!(observed[0].0 .1, "Select a command...");
        assert_eq!(observed[1].0 .1, "Find or create a note...");
        for ((role, name), source) in observed {
            assert_eq!(role, "textbox");
            assert!(
                source.contains(&format!("TextInput::new(\"{name}\", cx)")),
                "no field is made with the placeholder {name:?}"
            );
        }
        // The panes' filters and the Search pane's field: `type="search"`.
        for (step, key) in [
            ("s06-fields", "outline"),
            ("s06-fields", "tag"),
            ("s06-fields", "bookmarks"),
            ("s06-fields", "search"),
        ] {
            let (role, name) = field(&probe[step][key]["fields"][0]["ax"]);
            assert_eq!((role.as_str(), name.as_str()), ("searchbox", "Search..."));
        }
        for source in [include_str!("tree.rs"), include_str!("search.rs")] {
            let made = source.find("TextInput::new(\"Search...\", cx)").unwrap();
            assert!(
                source[made..]
                    .lines()
                    .take(8)
                    .any(|l| l.contains("set_search()")),
                "a Search... field is not a search box"
            );
        }
    }

    /// What Scoria departs from, pinned so a later Obsidian that changes it
    /// is noticed when the probe is re-run: none of its trees is a tree.
    /// No pane has a `tree` or `treeitem` node, no row has a `role`, an
    /// `aria-` attribute or a tab stop, and the rows that are draggable come
    /// out as unnamed `group`s around their text.
    #[test]
    fn obsidians_trees_are_not_trees() {
        let probe: Value = serde_json::from_str(AX).unwrap();
        for step in ["s01-files", "s02-bookmarks", "s03-outline", "s04-tags"] {
            let pane = &probe[step]["open"];
            let roles = pane["roles"].as_object().unwrap();
            for role in ["tree", "treeitem", "list", "listitem"] {
                assert!(!roles.contains_key(role), "{step} has a {role}");
            }
            let rows = pane["rows"].as_array().unwrap();
            assert!(!rows.is_empty(), "{step}");
            for row in rows {
                assert_eq!(row["tabIndex"], -1, "{step}: {row}");
                for key in row["attrs"].as_object().unwrap().keys() {
                    assert!(key != "role" && !key.starts_with("aria-"), "{step}: {key}");
                }
            }
        }
        let results = &probe["s05-search"]["results"];
        assert!(!results["roles"].as_object().unwrap().contains_key("tree"));
        // Nor is a suggestion list a list box: the palette, the switcher and
        // the editor's popup mark their row with a class and nothing else.
        for (step, state) in [
            ("s07-palette", "down"),
            ("s08-switcher", "down"),
            ("s09-editor-suggest", "down"),
        ] {
            let chooser = &probe[step][state];
            let roles = chooser["roles"].as_object().unwrap();
            assert!(!roles.contains_key("listbox") && !roles.contains_key("option"));
            for row in chooser["rows"].as_array().unwrap() {
                for key in row["attrs"].as_object().unwrap().keys() {
                    assert!(key != "role" && !key.starts_with("aria-"), "{step}: {key}");
                }
            }
            for input in chooser["input"].as_array().into_iter().flatten() {
                assert!(input["attrs"].get("aria-activedescendant").is_none());
            }
        }
    }

    #[test]
    fn a_field_names_its_list_and_the_lists_row_on_its_own_node() {
        let focus = ListFocus::default();
        // Before a probe has run, and in a frame without the list: nothing.
        let mut node = Node::new(Role::TextInput);
        focus.write(&mut node);
        assert!(node.controls().is_empty());
        assert_eq!(node.active_descendant(), None);
        // The list with no row highlighted is controlled all the same.
        focus.0.set(ListNodes {
            list: Some(NodeId(7)),
            row: None,
        });
        focus.clone().write(&mut node);
        assert_eq!(node.controls(), [NodeId(7)]);
        assert_eq!(node.active_descendant(), None);
        focus.0.set(ListNodes {
            list: Some(NodeId(7)),
            row: Some(NodeId(9)),
        });
        let mut node = Node::new(Role::TextInput);
        focus.write(&mut node);
        assert_eq!(node.controls(), [NodeId(7)]);
        assert_eq!(node.active_descendant(), Some(NodeId(9)));
    }

    /// What `node_id` rests on: a global element id hashes as one `u64`,
    /// the hash of its path, which for the empty path is zero. A gpui that
    /// hashed the ids themselves would write more than that and fail here.
    #[test]
    fn a_global_element_id_hashes_as_its_path_hash() {
        assert_eq!(path_hash(&GlobalElementId::default()), NodeId(0));
        let mut counted = std::collections::hash_map::DefaultHasher::new();
        GlobalElementId::default().hash(&mut counted);
        let mut one = std::collections::hash_map::DefaultHasher::new();
        one.write_u64(0);
        assert_eq!(counted.finish(), one.finish());
    }

    #[test]
    fn a_row_is_counted_among_the_rows_under_its_parent() {
        // Rocks { Igneous { Scoria }, Basalt }, Alpha, Beta
        assert_eq!(
            set_positions([0, 1, 2, 1, 0, 0]),
            [(1, 3), (1, 2), (1, 1), (2, 2), (2, 3), (3, 3)]
        );
        // Two folders' children are two sets, not one.
        assert_eq!(
            set_positions([0, 1, 1, 0, 1]),
            [(1, 2), (1, 2), (2, 2), (2, 2), (1, 1)]
        );
        // An h3 straight under an h1, then an h2: each its own set.
        assert_eq!(set_positions([0, 2, 1]), [(1, 1), (1, 1), (1, 1)]);
        assert_eq!(set_positions([0, 0, 0]), [(1, 3), (2, 3), (3, 3)]);
        assert!(set_positions([]).is_empty());
    }

    #[test]
    fn a_sidebars_tab_is_counted_among_the_tabs_that_are_shown() {
        let dock = [("Files", true), ("Search", false), ("Bookmarks", true)];
        assert_eq!(shown_position(&dock, "Files"), Some((1, 2)));
        // Search has no tab, so Bookmarks is the second of two.
        assert_eq!(shown_position(&dock, "Bookmarks"), Some((2, 2)));
        assert_eq!(shown_position(&dock, "Search"), Some((2, 2)));
        assert_eq!(shown_position(&dock, "Outline"), None);
        assert_eq!(shown_position(&[], "Files"), None);
    }

    /// What Obsidian 1.15.1 tells assistive technology about its tab
    /// headers (`tools/obsidian-probe/accessibility-ribbon.mjs`, the whole
    /// window's tree): a `group` named by the tab's title, or by the pane's
    /// name for a sidebar's icon, a "Close" inside a main-area tab and a
    /// "New tab" beside it, and no tab list, tab, dialog or alert anywhere.
    /// The names are the ones Scoria's tabs are given; the roles are the
    /// departure.
    #[test]
    fn the_tabs_are_named_as_obsidians_tree_names_them() {
        const RIBBON: &str = include_str!(
            "../../../tools/obsidian-probe/results/2026-12-24-accessibility-ribbon.json"
        );
        let probe: Value = serde_json::from_str(RIBBON).unwrap();
        let window = &probe["s01-window-outline"];
        let roles = window["roles"].as_object().unwrap();
        for role in ["tablist", "tab", "dialog", "alertdialog", "alert", "status"] {
            assert!(!roles.contains_key(role), "Obsidian has a {role}");
        }
        fn named(node: &Value, role: &str, out: &mut Vec<(String, Vec<String>)>) {
            let children = node["children"].as_array().cloned().unwrap_or_default();
            if node["role"] == role {
                if let Some(name) = node["name"].as_str().filter(|n| !n.is_empty()) {
                    let inside = children
                        .iter()
                        .filter_map(|c| c["name"].as_str())
                        .filter(|n| !n.is_empty())
                        .map(str::to_string)
                        .collect();
                    out.push((name.to_string(), inside));
                }
            }
            for child in &children {
                named(child, role, out);
            }
        }
        let root = &window["tree"][0];
        let mut groups = Vec::new();
        named(root, "group", &mut groups);
        let names: Vec<&str> = groups.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["Files", "Search", "Bookmarks", "Alpha"]);
        // A sidebar's tab holds its icon alone; the note's holds its Close.
        assert!(groups[0].1.is_empty());
        assert_eq!(groups[3].1, ["Close"]);
        let mut generics = Vec::new();
        named(root, "generic", &mut generics);
        assert!(generics.iter().any(|(name, _)| name == "New tab"));
        // The sidebars' names are the labels their tabs are made with, and
        // the two buttons' the ones the strip gives them.
        let source: String = include_str!("workspace.rs")
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        for name in ["Files", "Search", "Bookmarks"] {
            let made = format!("self.dock_tab(\"{name}\",");
            assert!(source.contains(&made), "no sidebar tab is called {name:?}");
        }
        assert!(source.contains(".a11y_button(\"Newtab\")"));
        assert!(source.contains("a11y_button(ifpinned{\"Unpin\"}else{\"Close\"})"));
    }

    /// The 2026-12-25 probe of the shell's remaining icon buttons and of
    /// the titled modals on Obsidian 1.15.1
    /// (`tools/obsidian-probe/accessibility-shell-buttons.mjs`).
    const SHELL: &str = include_str!(
        "../../../tools/obsidian-probe/results/2026-12-25-accessibility-shell-buttons.json"
    );

    /// The names of the nodes of `role` under `tree`, in order.
    fn names_of(tree: &Value, role: &str, out: &mut Vec<String>) {
        if let Some(nodes) = tree.as_array() {
            for node in nodes {
                names_of(node, role, out);
            }
            return;
        }
        if !tree.is_object() {
            return;
        }
        if tree["role"] == role {
            if let Some(name) = tree["name"].as_str() {
                out.push(name.to_string());
            }
        }
        names_of(&tree["children"], role, out);
    }

    /// A source file without its whitespace, so a call rustfmt broke over
    /// lines is still found.
    fn squeezed(source: &str) -> String {
        source.chars().filter(|c| !c.is_whitespace()).collect()
    }

    /// The view header's buttons, the Files header's, "Clear search" and
    /// the sidebar toggles: each name Scoria gives is the one in Obsidian's
    /// tree, the toggles' excepted, which 1.15.1 leaves without one.
    #[test]
    fn the_shell_buttons_are_named_as_obsidians_tree_names_them() {
        let probe: Value = serde_json::from_str(SHELL).unwrap();
        for title in [&probe["s00-context"]["title"], &probe["end"]["title"]] {
            assert!(title.as_str().unwrap().ends_with("Obsidian 1.15.1"));
        }
        let header = |state: &str| {
            let mut names = Vec::new();
            names_of(&probe["s01-view-header"][state]["ax"], "button", &mut names);
            names
        };
        assert_eq!(
            header("editing"),
            [
                "Navigate back",
                "Navigate forward",
                mode_switch_name(false),
                "More options"
            ]
        );
        // Source mode is "editing" too; the reading view has its own name.
        assert_eq!(header("sourceMode")[2], mode_switch_name(false));
        assert_eq!(header("reading")[2], mode_switch_name(true));
        assert_eq!(header("bookmarked")[2], "Bookmarked");
        // The label itself has line breaks where the tree's name has spaces.
        let label = probe["s01-view-header"]["reading"]["controls"][3]["attrs"]["aria-label"]
            .as_str()
            .unwrap();
        assert_eq!(label.replace('\n', " "), mode_switch_name(true));
        // Disabled is said of an arrow with nowhere to go, and of no other.
        let arrows = |state: &str| {
            let ax = &probe["s01-view-header"][state]["ax"][0]["children"];
            [0, 1].map(|ix| ax[ix]["disabled"] == true)
        };
        assert_eq!(arrows("editing"), [true, true]);
        assert_eq!(arrows("afterNavigation"), [false, true]);
        assert_eq!(arrows("afterBack"), [true, false]);
        let workspace = squeezed(include_str!("workspace.rs"));
        for made in [
            r#".a11y_button("Navigateback").a11y_disabled(!can_back)"#,
            r#".a11y_button("Navigateforward").a11y_disabled(!can_forward)"#,
            r#".a11y_button("Bookmarked")"#,
            r#".a11y_button("Moreoptions")"#,
            "crate::a11y::mode_switch_name(reading)",
            ".a11y_toggle_button(crate::a11y::sidebar_toggle_name(left),visible)",
        ] {
            assert!(workspace.contains(made), "workspace.rs has no {made}");
        }

        // The Files header: five names, and the fold button's other one.
        let files = &probe["s03-files-header"];
        let mut names = Vec::new();
        names_of(&files["asFound"]["ax"], "generic", &mut names);
        names_of(&files["afterExpandAll"]["ax"], "generic", &mut names);
        let explorer = include_str!("explorer.rs");
        for name in [
            "New note",
            "New folder",
            "Change sort order",
            "Auto-reveal current file",
            "Expand all",
            "Collapse all",
        ] {
            assert!(names.iter().any(|n| n == name), "Obsidian has no {name:?}");
            assert!(explorer.contains(&format!("\"{name}\"")), "{name:?}");
        }
        // Auto-reveal turned on says so with a class and nothing else.
        let on = &files["afterAutoReveal"]["buttons"][3]["attrs"];
        assert!(on["class"].as_str().unwrap().ends_with("is-active"));
        assert!(on.get("aria-pressed").is_none());

        let mut names = Vec::new();
        let field = &probe["s04-clear-search"]["withText"]["ax"];
        names_of(field, "generic", &mut names);
        assert!(names.iter().any(|n| n == "Clear search"));
        assert!(include_str!("tree.rs").contains(r#".a11y_button("Clear search")"#));

        // 1.15.1's toggles have no name in either state; the names used
        // are the `aria-label`s of 1.16.2's.
        let toggles = &probe["s02-sidebar-toggles"];
        for state in ["open", "leftCollapsed", "rightCollapsed"] {
            for side in [0, 1] {
                assert_eq!(toggles[state]["dom"][side]["attrs"]["aria-label"], "");
                assert!(toggles[state]["ax"][side][0].get("name").is_none());
            }
        }
        const LATER: &str = include_str!(
            "../../../tools/obsidian-probe/results/2026-12-24-accessibility-ribbon-1.16.2.json"
        );
        let later: Value = serde_json::from_str(LATER).unwrap();
        let labels: Vec<&str> = later["s02-ribbon"]["toggles"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|t| t["attrs"]["aria-label"].as_str())
            .collect();
        assert_eq!(
            labels,
            [sidebar_toggle_name(true), sidebar_toggle_name(false)]
        );
    }

    /// The departure the dialogs make, and the names they are given: no
    /// modal of Obsidian's has a `dialog` in its tree, its title is text
    /// tied to nothing, and its buttons are named by their text. The titles
    /// and the button labels are the ones Scoria's modals are made with.
    #[test]
    fn obsidians_modals_are_not_dialogs_and_their_titles_are_scorias() {
        let probe: Value = serde_json::from_str(SHELL).unwrap();
        let modals = &probe["s05-modals"];
        let observed = [
            (
                "app:show-debug-info",
                "Debug info",
                &["Copy to clipboard", "Sandbox vault", "Done"][..],
                include_str!("debug_info.rs"),
            ),
            (
                "workspaces:open-modal",
                "Manage workspace layouts",
                &["Save"][..],
                include_str!("workspace/layouts.rs"),
            ),
            (
                "workspace:export-pdf",
                "Export to PDF",
                &["Export to PDF", "Cancel"][..],
                include_str!("export_modals.rs"),
            ),
            (
                "app:migrate-frontmatter",
                "Frontmatter migration",
                &["Cancel", "Start conversion"][..],
                include_str!("migrate_modal.rs"),
            ),
            (
                "file-recovery:open",
                "Alpha",
                &["Copy", "Restore"][..],
                include_str!("recovery_modal.rs"),
            ),
        ];
        for (command, title, buttons, source) in observed {
            let modal = &modals[command];
            let roles = modal["roles"].as_object().unwrap();
            assert!(!roles.contains_key("dialog") && !roles.contains_key("alertdialog"));
            for container in modal["containers"].as_array().unwrap() {
                for key in container["attrs"].as_object().unwrap().keys() {
                    assert!(
                        key != "role" && !key.starts_with("aria-"),
                        "{command}: {key}"
                    );
                }
            }
            assert_eq!(modal["title"][1]["text"], title, "{command}");
            let mut names = Vec::new();
            names_of(&modal["ax"], "button", &mut names);
            assert_eq!(names, buttons, "{command}");
            for label in buttons {
                assert!(
                    source.contains(&format!("\"{label}\"")),
                    "{command}: {label}"
                );
            }
            // File recovery's title is the chosen file's name, not a string.
            if command != "file-recovery:open" {
                assert!(
                    source.contains(&format!("\"{title}\"")),
                    "{command}: {title}"
                );
            }
            assert!(source.contains(".a11y_dialog("), "{command}");
        }
        // The Note composer's confirmation: its title, its two buttons and
        // the one check box in any of these that has a name.
        let confirm = &modals["note-composer:merge-file+Enter"];
        assert_eq!(confirm["title"][1]["text"], scoria_composer::CONFIRM_TITLE);
        let mut names = Vec::new();
        names_of(&confirm["ax"], "button", &mut names);
        assert_eq!(names, [scoria_composer::MERGE, scoria_composer::CANCEL]);
        let mut boxes = Vec::new();
        names_of(&confirm["ax"], "checkbox", &mut boxes);
        assert_eq!(boxes, [scoria_composer::DONT_ASK_AGAIN]);
        // A setting row's toggle is a check box with no name at all.
        let pdf = &modals["workspace:export-pdf"];
        let mut named = Vec::new();
        names_of(&pdf["ax"], "checkbox", &mut named);
        assert!(named.is_empty());
        assert_eq!(pdf["roles"]["checkbox"], 2);
    }

    #[test]
    fn a_field_is_one_run_with_a_length_per_character_and_its_word_starts() {
        let runs = text_runs("na\u{ef}ve  caf\u{e9} x");
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].value, "na\u{ef}ve  caf\u{e9} x");
        assert_eq!(
            runs[0].character_lengths,
            [1, 1, 2, 1, 1, 1, 1, 1, 1, 1, 2, 1, 1]
        );
        // The sum of the lengths is the value's length in bytes, which
        // AccessKit requires.
        let bytes: usize = runs[0].character_lengths.iter().map(|l| *l as usize).sum();
        assert_eq!(bytes, runs[0].value.len());
        // "naive" with its two spaces, "cafe" with its one, "x".
        assert_eq!(runs[0].word_starts, [0, 7, 12]);
        // Offsets are bytes; positions are characters.
        assert_eq!(text_position(&runs, 0), (0, 0));
        assert_eq!(text_position(&runs, 4), (0, 3));
        assert_eq!(text_position(&runs, runs[0].value.len()), (0, 13));
        // And back, for a selection a client asks for.
        let by_ref: Vec<&TextRun> = runs.iter().collect();
        assert_eq!(text_offset(&by_ref, 0, 3), 4);
        assert_eq!(text_offset(&by_ref, 0, 13), runs[0].value.len());
        assert_eq!(text_offset(&by_ref, 0, 99), runs[0].value.len());
    }

    #[test]
    fn an_empty_field_still_has_a_run_for_the_caret_to_be_in() {
        let runs = text_runs("");
        assert_eq!(runs.len(), 1);
        assert!(runs[0].value.is_empty() && runs[0].character_lengths.is_empty());
        assert_eq!(text_position(&runs, 0), (0, 0));
    }

    #[test]
    fn a_long_text_is_split_where_a_byte_can_no_longer_index_it() {
        let text = "ab ".repeat(100);
        let runs = text_runs(&text);
        assert_eq!(runs.len(), 2);
        assert_eq!(runs[0].character_lengths.len(), 255);
        assert_eq!(runs[1].character_lengths.len(), 45);
        assert_eq!(
            runs.iter().map(|r| r.value.as_str()).collect::<String>(),
            text
        );
        // 255 is a multiple of three, so the second run opens on a word.
        assert_eq!(runs[1].word_starts[..2], [0, 3]);
        // The seam is the start of the second run, the end the last run's.
        assert_eq!(text_position(&runs, 254), (0, 254));
        assert_eq!(text_position(&runs, 255), (1, 0));
        assert_eq!(text_position(&runs, 300), (1, 45));
        let by_ref: Vec<&TextRun> = runs.iter().collect();
        assert_eq!(text_offset(&by_ref, 1, 0), 255);
        assert_eq!(text_offset(&by_ref, 1, 45), 300);
        // A run that opens inside a word does not claim a word start.
        let runs = text_runs(&"a".repeat(300));
        assert_eq!(runs[0].word_starts, [0]);
        assert!(runs[1].word_starts.is_empty());
    }

    #[test]
    fn a_pressed_button_is_toggled_true_and_a_released_one_false() {
        assert_eq!(toggled(true), Toggled::True);
        assert_eq!(toggled(false), Toggled::False);
    }

    /// A NUL never reaches the tree: the accessibility bus drops an
    /// application that sends one in a string.
    #[test]
    fn what_is_said_holds_no_nul() {
        assert_eq!(said("Evil\0Twin v1.0").as_ref(), "EvilTwin v1.0");
        assert_eq!(said("\0\0").as_ref(), "");
        // Anything else is told as it is drawn: a line break, a bell, a
        // direction override and a non-character went through AT-SPI whole.
        let odd = "a\nb\u{7}c\u{202e}d\u{ffff}";
        assert_eq!(said(odd).as_ref(), odd);
        // No method of the trait hands gpui a string of its own.
        let source = include_str!("a11y.rs");
        let trait_body = &source[..source.find("\npub fn said").unwrap()];
        for line in trait_body.lines() {
            let code = line.trim_start();
            if code.starts_with("//") {
                continue;
            }
            for told in [
                ".aria_label(",
                ".aria_description(",
                ".aria_value(",
                ".aria_placeholder(",
            ] {
                if let Some(at) = code.find(told) {
                    let argument = &code[at + told.len()..];
                    assert!(
                        // The text field's own text has its NULs made
                        // spaces just above, to keep its offsets.
                        argument.starts_with("said(") || argument.starts_with("text.clone())"),
                        "a string goes to the tree as it came: {line}"
                    );
                }
            }
        }
    }

    fn slider(value: f64, min: f64, max: f64, step: f64) -> Slider {
        Slider {
            value,
            min,
            max,
            step,
            shown: "".into(),
        }
    }

    /// What a client asks of a slider is held to the values a click on its
    /// track can reach: on the grid, inside the ends, and nothing at all
    /// when it would change nothing.
    #[test]
    fn a_sliders_request_lands_on_its_grid_and_inside_its_ends() {
        let set = |s: &Slider, v: f64| {
            slider_request(
                s,
                AccessibleAction::SetValue,
                Some(&ActionData::NumericValue(v)),
            )
        };
        let font = slider(16., 10., 30., 1.);
        assert_eq!(set(&font, 20.), Some(20.));
        assert_eq!(set(&font, 20.4), Some(20.));
        assert_eq!(set(&font, 99.), Some(30.));
        assert_eq!(set(&font, -5.), Some(10.));
        // The value it already holds, and what rounds to it.
        assert_eq!(set(&font, 16.), None);
        assert_eq!(set(&font, 16.3), None);
        assert_eq!(set(&font, f64::NAN), None);
        assert_eq!(
            slider_request(&font, AccessibleAction::Increment, None),
            Some(17.)
        );
        assert_eq!(
            slider_request(&font, AccessibleAction::Decrement, None),
            Some(15.)
        );
        // At an end a step further is no change.
        let top = slider(30., 10., 30., 1.);
        assert_eq!(
            slider_request(&top, AccessibleAction::Increment, None),
            None
        );
        let bottom = slider(10., 10., 30., 1.);
        assert_eq!(
            slider_request(&bottom, AccessibleAction::Decrement, None),
            None
        );
        // A fractional grid (the Canvas zoom threshold's hundredths).
        let zoom = slider(-0.7, -1., 1., 0.05);
        let near = |got: Option<f64>, want: f64| (got.unwrap() - want).abs() < 1e-9;
        assert!(near(set(&zoom, 0.26), 0.25));
        assert!(near(
            slider_request(&zoom, AccessibleAction::Increment, None),
            -0.65
        ));
        // A range that is no whole number of steps: the far end is still a
        // value, as the track's last cell is.
        let coarse = slider(0., 0., 10., 4.);
        assert_eq!(set(&coarse, 5.), Some(4.));
        assert_eq!(set(&coarse, 9.), Some(8.));
        assert_eq!(set(&coarse, 10.), Some(10.));
        let near_top = slider(8., 0., 10., 4.);
        assert_eq!(
            slider_request(&near_top, AccessibleAction::Increment, None),
            Some(10.)
        );
        // A request a slider does not answer, and a value that is no number.
        assert_eq!(slider_request(&font, AccessibleAction::Click, None), None);
        assert_eq!(
            slider_request(
                &font,
                AccessibleAction::SetValue,
                Some(&ActionData::Value("20".into()))
            ),
            None
        );
        // No step at all steps by one.
        let loose = slider(3., 0., 10., 0.);
        assert_eq!(
            slider_request(&loose, AccessibleAction::Increment, None),
            Some(4.)
        );
    }

    /// The fourth probe's JSON: Settings
    /// (`tools/obsidian-probe/accessibility-settings.mjs`).
    const SETTINGS: &str = include_str!(
        "../../../tools/obsidian-probe/results/2026-12-25-accessibility-settings.json"
    );

    /// Every control of every section the probe read, and of the plugin
    /// lists and the pages.
    fn settings_controls(probe: &Value) -> Vec<&Value> {
        let sections = probe["s02-sections"]
            .as_object()
            .unwrap()
            .values()
            .chain(probe["s04-plugins"].as_object().unwrap().values())
            .chain(probe["s08-pages"].as_object().unwrap().values())
            .chain([&probe["s05-pinned-commands"]]);
        let mut found: Vec<&Value> = sections
            .flat_map(|section| section["controls"].as_array().into_iter().flatten())
            .collect();
        found.extend(probe["s03-hotkeys"]["customized"].as_array().unwrap());
        found
    }

    /// Obsidian gives a setting row's toggle, dropdown, slider, number
    /// field and colour well a role and no name, and its text fields their
    /// placeholder: the departure Scoria makes, naming each by its row's
    /// title, is from this, and a later Obsidian that names them fails
    /// here.
    #[test]
    fn obsidians_setting_controls_have_a_role_and_no_name() {
        let probe: Value = serde_json::from_str(SETTINGS).unwrap();
        let version = |key: &str| {
            let title = probe[key]["title"].as_str().unwrap();
            title.rsplit(" - ").next().unwrap().to_string()
        };
        assert_eq!(version("s00-context"), "Obsidian 1.15.1");
        assert_eq!(version("end"), "Obsidian 1.15.1");
        assert_eq!(probe["s00-context"]["updateDisabled"], json!(true));
        let mut seen = std::collections::BTreeMap::new();
        for control in settings_controls(&probe) {
            let role = control["ax"]["role"].as_str().unwrap_or("");
            if !matches!(
                role,
                "checkbox" | "combobox" | "slider" | "spinbutton" | "ColorWell" | "textbox"
            ) {
                continue;
            }
            *seen.entry(role).or_insert(0usize) += 1;
            let row = control["row"].as_str().unwrap_or("");
            match (role, control["ax"]["name"].as_str()) {
                (_, None) => {}
                // A text field with a placeholder is named by it, never by
                // its row.
                ("textbox", Some(name)) => {
                    assert_eq!(
                        control["ax"]["nameFrom"],
                        json!(["placeholder"]),
                        "{control}"
                    );
                    assert_ne!(name, row);
                }
                (_, Some(name)) => panic!("Obsidian names the {role} of {row:?}: {name:?}"),
            }
            assert!(control["attrs"].get("aria-label").is_none(), "{control}");
            // A toggle sits in a `<label>` of its own, which holds no text
            // and so names nothing; nothing else has a label at all.
            let labels = control["labels"].as_u64().unwrap_or(0);
            assert_eq!(labels, u64::from(role == "checkbox"), "{control}");
        }
        for role in [
            "checkbox",
            "combobox",
            "slider",
            "spinbutton",
            "ColorWell",
            "textbox",
        ] {
            assert!(seen.get(role).is_some_and(|n| *n > 0), "no {role} was read");
        }
        // A dropdown's value is the option it shows, and its options are
        // under it whether or not it is open.
        let select = &probe["s06-operate"]["selectAx"][0];
        assert_eq!(select["role"], "combobox");
        assert_eq!(select["value"], "English");
        assert_eq!(select["expanded"], json!(false));
        assert_eq!(select["children"][0]["role"], "MenuListPopup");
        assert_eq!(select["children"][0]["children"][0]["role"], "option");
        // A toggle says checked and nothing else.
        assert_eq!(
            probe["s06-operate"]["toggleInputAfter"]["ax"]["role"],
            "checkbox"
        );
        // The section list: no tab list, no tab, and the section showing
        // is a class.
        let nav = probe["s01-settings-shell"]["nav"].as_array().unwrap();
        assert!(nav.len() > 8);
        for item in nav {
            assert_eq!(item["ax"]["role"], "generic", "{item}");
            for attribute in ["role", "aria-selected", "aria-current", "aria-label"] {
                assert!(item["attrs"].get(attribute).is_none(), "{item}");
            }
        }
        let active: Vec<&str> = nav
            .iter()
            .filter(|item| {
                item["attrs"]["class"]
                    .as_str()
                    .unwrap()
                    .contains("is-active")
            })
            .map(|item| item["text"].as_str().unwrap())
            .collect();
        assert_eq!(active, ["General"]);
        // Scoria's sections are named as Obsidian's are.
        let source = include_str!("settings.rs");
        for item in nav {
            let name = item["text"].as_str().unwrap();
            // The sections Scoria has no tab for.
            if matches!(name, "Keychain" | "Web viewer") {
                continue;
            }
            assert!(
                source.contains(&format!("\"{name}\"")),
                "no section is called {name:?}"
            );
        }
    }

    /// The icons of a setting row are named by Obsidian's `aria-label`s,
    /// and the three Obsidian gives none (the modal's close cross, a page's
    /// back chevron, the Spellcheck row's cog) are given none here.
    #[test]
    fn the_setting_icons_are_named_as_obsidians_tree_names_them() {
        let probe: Value = serde_json::from_str(SETTINGS).unwrap();
        let labels: std::collections::BTreeSet<&str> = settings_controls(&probe)
            .into_iter()
            .filter_map(|control| control["attrs"]["aria-label"].as_str())
            .collect();
        let source = include_str!("settings.rs");
        for (label, made) in [
            ("Restore default", ".a11y_button(\"Restore default\")"),
            ("Options", ".a11y_button(\"Options\")"),
            (
                "Customize this command",
                ".a11y_button(\"Customize this command\")",
            ),
            ("Delete hotkey", ".a11y_button(\"Delete hotkey\")"),
            ("Open themes folder", "\"Open themes folder\","),
            ("Add a command...", "\"Add a command...\","),
            ("Delete", "\"Delete\","),
            ("Drag to rearrange", "\"Drag to rearrange\","),
            ("Reload snippets", "\"Reload snippets\","),
            ("Open snippets folder", "\"Open snippets folder\","),
        ] {
            assert!(
                labels.contains(label),
                "Obsidian has no icon called {label:?}"
            );
            assert!(source.contains(made), "no control is made with {label:?}");
        }
        // The ones without a name.
        let class_has = |control: &Value, class: &str| {
            control["attrs"]["class"]
                .as_str()
                .is_some_and(|c| c.contains(class))
        };
        let close = probe["s01-settings-shell"]["containers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| class_has(c, "modal-header-button"))
            .unwrap();
        assert!(close["attrs"].get("aria-label").is_none());
        assert!(close["ax"].get("name").is_none());
        let back = probe["s08-pages"]["CSS snippets"]["header"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| class_has(c, "setting-page-back-button"))
            .unwrap();
        assert!(back["attrs"].get("aria-label").is_none());
        let cog = probe["s02-sections"]["editor"]["controls"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["row"] == "Spellcheck" && class_has(c, "extra-setting-button"))
            .unwrap();
        assert!(cog["attrs"].get("aria-label").is_none());
        for (id, why) in [
            ("\"settings-modal-close\"", "the close cross"),
            ("\"settings-page-back\"", "the back chevron"),
            ("\"settings-cog-{}\"", "the cog"),
        ] {
            let at = source.find(id).unwrap_or_else(|| panic!("{why} is gone"));
            let next: String = source[at..].lines().skip(1).take(2).collect();
            assert!(!next.contains("a11y_"), "{why} has no name in Obsidian");
        }
        // A hotkey's row waits with the text Scoria's row says.
        let waiting = probe["s03-hotkeys"]["capturing"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["text"] == "Press hotkey...");
        assert!(waiting);
    }

    /// A section of Settings is longer than its window, and gpui answers a
    /// client's `click` with a press at the node's centre: a control
    /// scrolled out of sight would take none. So the controls of a setting
    /// row answer the click themselves.
    #[test]
    fn a_setting_rows_control_answers_a_click_wherever_it_is() {
        let source = include_str!("settings.rs");
        for id in [
            "\"settings-toggle-{}\", item.name",
            "\"settings-menu-{}\", typed.key",
            "\"settings-field-{}\", field.key",
            "\"settings-toggle-{key}\"",
            "\"settings-button-{key}\"",
        ] {
            // The last element made with the id is the live one: the dead
            // face before it has no handler at all.
            let at = source.rfind(id).unwrap_or_else(|| panic!("{id} is gone"));
            let made = &source[at..];
            // The handler is the first one after the id.
            let first = made
                .find("on_click(")
                .unwrap_or_else(|| panic!("{id} takes no click"));
            assert!(
                made[..first].ends_with(".a11y_"),
                "{id} takes the mouse's click only"
            );
        }
    }
}
