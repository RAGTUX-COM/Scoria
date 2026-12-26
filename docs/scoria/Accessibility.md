---
tags:
  - scoria/dev
  - scoria/design
created: 2026-11-15
---
# Accessibility

Until 2026-12-24 Scoria told assistive technology one thing: that it has a window, and the
window's title. Now the ribbon and the dock panes' header buttons are in the tree, with roles,
names and a click a screen reader can make; every text field is a text field, with its name, its
text, its caret and the focus while it has the keyboard; and the panes' trees (Files, Bookmarks,
Outline, Tags, All properties, the search results) are trees, the keyboard's row told as the
focus where the pane holds the keyboard; and since 2026-12-25 the lists a field drives (the
command palette, the quick switcher, a chooser, the editor's suggestion popup) are list boxes of
options, the highlighted row told as the focus as the arrows move; and the tab headers of every
group and of both sidebars are tab lists of tabs with the active one selected, the prompts, the
open-link question, Settings, the palette, the switcher and a chooser are modal dialogs, named
where they have a title, and a notice is announced as it comes up; and the nine titled modals
that were left are dialogs too, and the Files pane's header, a note's view header, the sidebar
toggles and a filter's "Clear search" are buttons with names; and Settings' sections are a tab
list and its rows' controls are switches, combo boxes, sliders, fields and buttons named by
their rows. The note itself is still
silent. This is a parity gap, and still a large one; but the platform is in place and
five kinds of surface went through it end to end, so the rest is work of a known shape. This
note records where the support comes from, what it gives and withholds, what Obsidian exposes,
what Scoria exposes so far, how to check it, and the order of what is next.

## Where it comes from: GPUI, not a component kit

[gpui-kit's accessibility guide](https://gpui-kit.com/docs/accessibility/#accessibility) (read
2026-11-15, kit 0.9.1) was the prompt for this note. Its key sentence: "GPUI sends an
accessibility tree to platform assistive technology through [AccessKit](https://accesskit.dev/)."
The element API it documents belongs to GPUI. The kit only applies it to its own stock
components, and Scoria draws its own elements for the reasons in [[GPUI Kit]]. What Scoria
needed was the GPUI that has the API, and since the bump to gpui 0.3.0 (2026-12-11,
[[Development#Environment]]) it has it: `accesskit` 0.24.1, with `accesskit_unix` 0.22.1,
`accesskit_macos` 0.26.3 and `accesskit_windows` 0.34.0 behind gpui's three platform crates.

## What gpui 0.3.0 gives

Read from the release's source (`src/window/a11y.rs`, `src/elements/div.rs`,
`src/elements/text.rs`, and the Linux platform's `wayland/window.rs` and `x11/window.rs`), and
checked on Linux where the next section says so.

**It is on unless the app turns it off, and idle until someone listens.** `Application` builds
with accessibility enabled; `Application::new_inaccessible` is the way out, and Scoria does not
take it. Each window hands its platform an AccessKit adapter at creation. Scoria's zoom wrapper
around the platform (`zoom.rs`) already passes the three calls through. gpui builds a tree only
in frames where the adapter says a client is there (`Window::is_a11y_active`), so a session with
no screen reader pays nothing. On Linux "a client is there" is the session bus's
`org.a11y.Status.IsEnabled`, which `accesskit_unix` watches; the app joins the accessibility bus
when it turns true and leaves when it turns false.

**A node is an element with an id and a role.** The node's identity is a hash of the element's
global id, so it lasts from frame to frame as long as the id does. A `div` gets a role from
`.role(…)`; without one it is not in the tree, and neither is a `Role::GenericContainer`, which
gpui filters out. A `div` without an id cannot have a node at all. Children nest by element
nesting, skipping whatever has no node. The root is the window, named by its title.

**Text is not in the tree by default.** A string child of a `div` makes no node. A `Text` with an
id (`Text::new`, or the `text!` macro) and every `InteractiveText` become a `Label` whose value
is the string. Nothing gathers a container's text into its name: a button's name is its
`.aria_label(…)` or nothing.

**What can be said about a node**, all on `StatefulInteractiveElement`:

| Builder | AccessKit |
| --- | --- |
| `.role(Role)` | the role |
| `.aria_label`, `.aria_description`, `.aria_keyshortcuts` | label, description, keyboard shortcut (told, not bound) |
| `.accessibility_id` | author id: UIA `AutomationId`, `AXIdentifier`, AT-SPI `AccessibleId` |
| `.aria_selected`, `.aria_expanded`, `.aria_toggled(Toggled)` | selected, expanded, toggled (true, false, mixed) |
| `.aria_value`, `.aria_placeholder` | string value, placeholder |
| `.aria_numeric_value`, `_min_`, `_max_`, `_step` | a slider's or spin button's numbers |
| `.aria_orientation`, `.aria_level` | orientation, heading or tree level |
| `.aria_position_in_set`, `.aria_size_of_set` | "3 of 12", for virtualized lists that draw only some rows |
| `.aria_row_index`, `.aria_column_index`, `.aria_row_count`, `.aria_column_count` | table and grid geometry |
| `.aria_active_descendant()` | on the selected child of a focused container: reported as the focus |
| `.on_a11y_action(Action, …)` | a handler for one AccessKit action (`Increment`, `SetValue`, `Expand`, …) |
| `.a11y_synthetic_children(…)` | nodes that are no element: text runs, or anything set on the parent's raw `accesskit::Node` |

**Actions.** An element with an `on_click` advertises `Click`; one with a focus handle
advertises `Focus`. A request with no `on_a11y_action` handler falls back: `Click` is a left
press and release dispatched at the centre of the node's bounds, `Focus` focuses the handle,
`Blur` blurs. So a click from a screen reader goes where a mouse click there would: through
whatever is on top at that point.

**Focus.** The focused element is reported as the tree's focus if it has a node. If it has
none (no id, or an id and no role) gpui logs once and the screen reader is left on the window.
`Window::debug_a11y_tree_json` returns the last tree, with the source location of each node in
a debug build.

**The active descendant has to be under the focus.** `.aria_active_descendant()` on a row
replaces the reported focus with that row only while the focused element is one of the row's
ancestors in the tree (it has to have a node too). That fits a tree whose pane holds the
keyboard. It does not fit a list driven from a text field: the palette's rows, and the search
results' keyboard row, are beside the field that has the focus, not under it, and the claim is
dropped without a word. AccessKit itself has the other form, an `active_descendant` property on
the focused node, and its adapters follow it; but it takes the row's node id, and gpui keeps a
real element's node id to itself (`GlobalElementId::accesskit_node_id` is crate-private). Only
a synthetic child's id can be known, from `A11ySubtreeBuilder::synthetic_node_id`. In a debug
build two rows claiming it in one frame, or two elements with nodes tracking the focused
handle, panic (a release build logs and takes the last). An element with an id and no role may
track the handle a node inside it tracks: it has no node, so it claims nothing. That is why a
box around a field cannot simply be given a role.

**Three things the builders do not say.** AccessKit counts `position_in_set` from zero and its
adapters add one, so `.aria_position_in_set(…)` takes the zero-based index. Its adapters read a
set's size from the row's container (`size_of_set_from_container`), not from the row, whatever
`.aria_size_of_set(…)` on the row says. And its text interface (AT-SPI `Text`, UI Automation's
text pattern) exists only for a text input with `TextRun` children, which gpui makes for `Text`
elements and not for a `div` with a value: a hand-drawn field has to add them, and its selection,
on the raw node.

**What it does not have.** No builder for disabled, read-only, required, invalid, busy or a
live region; no labelled-by, described-by or controls relation; no tooltip. All of these exist
on `accesskit::Node`, and `.a11y_synthetic_children(|b| b.parent_node()…)` reaches the raw node,
which is the way to set them until gpui grows the builders; `set_modal` and `set_live` are set
that way here, and both reach AT-SPI. The kit's guide adds, and the source
agrees: an input's `SetValue` is not stopped by a read-only flag, and "tree properties alone do
not implement keyboard behavior": focus order, Tab, Enter and Space stay the element's job.
On Wayland the window's own position is unknown (the frame's extents read −1), so only
window-relative coordinates mean anything there.

## What reaches AT-SPI

Checked 2026-12-24 with `tools/atspi-probe/` (below): Scoria in a private headless sway with a
D-Bus session and an accessibility bus of its own, read with libatspi, the library Orca uses.

| gpui | AT-SPI |
| --- | --- |
| the app | `application` named `scoria` |
| the window | `frame` named by the window title, focusable |
| `Role::Toolbar` + `Orientation::Vertical` | `tool bar`, state `vertical` |
| `Role::Button` + label | `button` with that name; `enabled sensitive showing visible` |
| the same with `.aria_toggled(…)` | `toggle button`, with `pressed` while it is `Toggled::True` |
| `Role::CheckBox` + label + `.aria_toggled(…)` | `check box` with that name, `checkable`, and `checked` while it is ticked |
| `on_click` | the Action interface with one action, `click` |
| the element's bounds | Component extents, window-relative: the first ribbon button reads 7, 48, 28 × 24, where Obsidian's is at 7.5, 48 |
| `Role::TextInput`, `Role::SearchInput` + label + value | `entry` with that name; `editable single-line selectable-text`; the placeholder as the `placeholder-text` attribute while the field is empty |
| the same with `TextRun` children and a text selection on the raw node | the Text interface: the text, the caret offset and the selection, in characters; `SetCaretOffset` and `SetSelection` arrive as `Action::SetTextSelection` |
| the focused element, when it has a node | `focused` on it (and `focusable` from its focus handle) |
| `Role::Group` | `panel` |
| `Role::Tree`, `Role::TreeItem` + label | `tree`, `tree item` with that name |
| `.aria_selected(true)` | `selectable selected` |
| `.aria_description(…)` | the description |
| `.aria_position_in_set(n)` (zero-based) | the `posinset` attribute, n + 1 |
| `.aria_active_descendant()` under the focused element | `focused` on the row instead of on the pane |
| `Role::ListBox`, `Role::ListBoxOption` + label | `list box` (state `vertical`), `list item` with that name |
| `.aria_selected(false)` | `selectable` without `selected` |
| `.aria_size_of_set(n)` on the list box | the `setsize` attribute, n, on each of its options |
| `set_active_descendant(id)` on the focused field's raw node | `focused` on that row instead of on the field, which keeps `focusable` |
| `set_controls([id])` on a field's raw node | the relation `controller-for` from the field to the list |
| `Role::TabList`, `Role::Tab` + label | `page tab list` (state `horizontal`, though nothing said so), `page tab` with that name |
| `.aria_size_of_set(n)` on the tab list | `setsize` on each tab, and on every other node under the list: a tab's "Close" and the strip's "New tab" carry it too, with no `posinset` |
| `Role::Dialog` + label + description | `dialog` with that name and description |
| `set_modal()` on the dialog's raw node | the state `modal` |
| `Role::Alert` + label | `notification` with that name |
| `set_live(Live::Polite)` on its raw node | the event `object:announcement` with the node's name and `polite`, once when the node comes up and again whenever its name changes |
| `Role::Switch` + label + `.aria_toggled(…)` | `toggle button` with that name, `pressed` while it is on (and `read-only` where the node is disabled) |
| `Role::ComboBox` + label + `.aria_value(…)` | `combo box` with that name. **The value reaches nothing**: the adapter gives a string value to a label alone, so the option showing is told by a child (below) |
| `Role::MenuListOption` + label, selected, as a synthetic child of the combo box | `menu item` with that name, `selectable selected`: what a closed dropdown shows |
| `Role::Slider` + label + `.aria_numeric_value`, `_min_`, `_max_`, `_step` | `slider` with that name and the Value interface: the current value, the ends and the increment; `SetCurrentValue` arrives as `Action::SetValue` with a number. `Increment` and `Decrement` are advertised and no AT-SPI client can ask for either: the Action interface carries `click` alone |
| `Role::ColorWell` + label | `button` with that name |
| `Role::Heading` + label + `.aria_level(…)` | `heading` with that name; the level reaches nothing |
| `Role::List`, `Role::ListItem` + label | `list`, `list item` with that name, `posinset` and `setsize` as an option has them |
| `Role::TextInput` + label + `.aria_value(…)` on an element that is no field | `entry` with that name, `editable single-line selectable-text`, and **no text**: the Text interface needs text runs, which a field's closed face does not have |
| `.on_a11y_action(Action::Click, …)` | the `click` action, answered by the handler rather than by a press at the node's centre |
| `.aria_keyshortcuts(…)` on an option | **nothing**: the adapter gives an action no key binding |
| `set_disabled()` on a button's raw node | **nothing**: `accesskit_atspi_common` 0.19.1 says `enabled sensitive` of every node but a read-only or disabled field, so a disabled button reads as any other |
| `.aria_level(…)`, `.aria_expanded(…)`, `.aria_size_of_set(…)` on a row | **nothing.** `accesskit_atspi_common` 0.19.1 has no mapping for a level or for expanded and collapsed, and reads `setsize` from the container only |

`click` on "Open command palette", made through AT-SPI, opened the palette (the control socket's
`state.modal.kind` read `palette`). Turning `IsEnabled` off took Scoria off the bus and turning
it on brought it back with the same tree, without a restart.

So on Linux a screen reader is told a row's name, its position, whether it is the selected one
and that the keyboard is on it, and is not told how deep it is, whether a folder is open, or
how many rows its set has. The three are in the tree gpui builds (the control socket's
`a11y_tree` shows them). The Windows adapter maps the level and the expanded state
(`UIA_LevelPropertyId`, the ExpandCollapse pattern) and reads the size from the container as
this one does; the AT-SPI adapter of this AccessKit drops all three. Nothing in Scoria can add
them: AT-SPI's states and object attributes are the adapter's to write. It lifts with the gpui
pin.

**The window has to have the keyboard.** AccessKit tells a client that nothing is focused in a
window the compositor has not given the keyboard focus, and a headless sway's seat has no
keyboard, so every `focused` was missing until `session.sh` held a virtual one.

Not seen yet, because nothing in Scoria says them or nothing could be made to: a text field's
`SetValue` (the AT-SPI adapter has no EditableText, so nothing on Linux can ask for it, and the
field does not answer it).

## What Obsidian exposes

[[Specification#Observed accessibility tree, Obsidian 1.15.1]] has the record
(`tools/obsidian-probe/accessibility-ribbon.mjs`, Chromium's own tree over CDP). In short, much
less than "Chromium gives it for free" suggests:

- The shell has four real buttons, all in the view header. Every other control (the ribbon, the
  pane headers, the window buttons, the tabs' Close) is a `div` with an `aria-label`: a named
  `generic`, with no role, no state and no place in the tab order.
- There is no toolbar, tab list, tree, list box or dialog role anywhere. The command palette is
  a text box above a pile of text.
- The names are good, and they are the tooltips: one string per control, in `aria-label`.
- 1.16.2 made the two sidebar toggles real buttons in the tab order, named "Toggle left sidebar"
  and "Toggle right sidebar". Nothing else in the ribbon changed. On 1.15.1 they have no name in
  either state, though a hover raises "Collapse" or "Expand".
- The view header's four buttons are named Navigate back, Navigate forward (each `disabled`
  while it has nowhere to go), "Current view: editing Click to read Ctrl+Click to open to the
  right" (or "reading Click to edit") and More options; a note with a bookmark has a fifth,
  Bookmarked. The Files header's fold button is Expand all or Collapse all, and Auto-reveal
  current file turned on is a class (`tools/obsidian-probe/accessibility-shell-buttons.mjs`).
- A text field is the one thing with a real role: `textbox`, or `searchbox` for the panes'
  filters and the Search pane's field. None has a label; Chromium names each by its placeholder
  ("Select a command...", "Find or create a note...", "Search...").
- No tree is a tree (`tools/obsidian-probe/accessibility-trees.mjs`). A row of Files, Bookmarks,
  Outline or the search results is an unnamed `group` around its text, a tag's row is bare text,
  and open, marked and the keyboard's row are CSS classes (`is-collapsed`, `is-active`,
  `has-focus`) the tree knows nothing of. The keyboard never moves the document's focus onto a
  row: with a search result ringed, the focus is on `<body>`.
- A suggestion list is text: no list box, no option, no `aria-activedescendant`; the highlighted
  row is the `is-selected` class.
- A tab header is a `group` named by `aria-label`: the note's title in the main area, the pane's
  name ("Files", "Search", "Bookmarks") on a sidebar's icon. A main-area tab holds a named
  generic, "Close", or "Unpin" on a pinned tab ([[Specification#Observed tab header menu and pinned tabs, Obsidian 1.15.0]]),
  and "New tab" is a named generic beside the tabs. Nothing says which tab is the active one.
- No modal is a dialog. The palette is a `generic`, and so are Debug info, Manage workspace
  layouts, File recovery, Export to PDF, Frontmatter migration, the Note composer's picker and
  confirmation and Delete file, read on 2026-12-25: no `dialog`, no `aria-modal`, a title that
  is text tied to nothing, a close cross without a label. Their `<button>`s are buttons named
  by their text, a confirmation's "Don't ask again" is a named check box, and a setting row's
  toggle, dropdown or slider has a role and no name. The open-link question's tree has not
  been probed, nor a notice's; their names here are the titles Obsidian draws, which are
  recorded with each.
- Settings, read on 2026-12-25 ([[Specification#Settings]]): the modal is a `generic` and its
  section list is no tab list, each section a focusable `generic` with its text and the one
  showing marked by a class alone. A row's title and description are text tied to nothing: its
  toggle is a `checkbox`, its dropdown a `combobox` with its value, its slider a `slider` with
  its numbers, its number field a `spinbutton`, its colour a `ColorWell`, **each without a
  name**; a text field is named by its placeholder when it has one. `<button>`s are named by
  their text and the icons by an `aria-label` ("Restore default", "Options", "Customize this
  command", "Delete hotkey", "Add a command...", "Delete", "Drag to rearrange"), except the
  modal's close cross, a page's back chevron and the Spellcheck row's cog, which have none.

## What Scoria exposes

The rule: **Obsidian's names, the role the thing is, and Obsidian's keyboard.**

- *Names* are held to the observation, as every other string is. A control's accessible name is
  the `aria-label` Obsidian gives it. A control Obsidian gives no name stays without a node
  until a name has been observed for it; Scoria does not invent strings.
- *Roles* are not held to it. A named `generic` cannot be expressed in gpui's tree, and it is
  not what a screen reader user needs to hear. A thing that acts on a click is a button.
- *Keyboard* is held to it: an element Tab does not reach in Obsidian is not a tab stop in
  Scoria. The tree describes; it does not add focus stops.

`crates/scoria/src/a11y.rs` is where a surface says these things: the `Accessible` trait gives
any element with an id `.a11y_button(name)`, `.a11y_toggle_button(name, pressed)`,
`.a11y_toolbar(orientation)`, `.a11y_text_field(field, on_select)`, `.a11y_pane()`,
`.a11y_tree()`, `.a11y_tree_item(level, expanded, marked)`,
`.a11y_tree_row(name, set, keyboard)`, `.a11y_list_box(size)`,
`.a11y_option(name, set, selected)`, `.a11y_tab_list(size)`, `.a11y_tab(name, set, selected)`,
`.a11y_dialog(name, description)`, `.a11y_keyboard(here)`, `.a11y_notice(text)`,
`.a11y_disabled(disabled)`, `.a11y_checkbox(name, checked)`, and for a setting row
`.a11y_switch(name, description, on)`, `.a11y_combo_box(ComboBox)`,
`.a11y_slider(name, description, Slider, on_set)`,
`.a11y_field_face(name, description, value, placeholder)`,
`.a11y_color_well(name, description, value)`, `.a11y_row_button(label, row)`,
`.a11y_described(description)`, `.a11y_heading(name, level)`, `.a11y_list(size)`,
`.a11y_list_item(name, set)` and `.a11y_on_click(listener)`; `said` is what every one of them
passes a string through (a NUL is taken out: [[#Settings, 2026-12-25]] has why);
`set_positions` counts a flat list of rows into sets by their depths, `shown_position` a
sidebar's tab among the tabs its sidebar shows, `mode_switch_name` and `sidebar_toggle_name`
hold the two names that are not a label on the element, and `ListFocus` ties a field to the list its
arrows move through (below). Add the next role there, once, when a surface needs it.

| Surface | Tree | Beyond Obsidian |
| --- | --- | --- |
| The ribbon (`render_ribbon`, names from `ribbon::ITEMS`) | a vertical `tool bar` holding one `button` per button on the ribbon, named by its label, with `click` | the tool bar (Obsidian's container is ignored); the button role; "Start/stop recording" is a `toggle button`, pressed while a recording runs, where Obsidian shows `is-active` only as a class |
| The dock panes' header buttons (`tree::nav_button`, which Bookmarks, the linked views and the panes `workspace.rs` draws all share) | a `button` named by its label, with `click` | the button role |
| The Files pane's header (`FileExplorer::header_button`) | inside the pane's `group`, before the tree: `button`s New note, New folder, Change sort order and Expand all (Collapse all while a folder is open), and a `toggle button` Auto-reveal current file, `pressed` while it is on; `click` | the button role; `pressed`, where Obsidian has the `is-active` class |
| A note's view header (`Workspace::render_header`, every group's) | `button`s Navigate back, Navigate forward, the mode switch ("Current view: editing Click to read Ctrl+Click to open to the right", or "reading Click to edit" in the reading view) and More options, and Bookmarked before the mode switch on a note that has a bookmark; `click`. An arrow with nowhere to go is disabled on the raw node, which no AT-SPI client is told | nothing: these four are Obsidian's only real buttons. A base's header has More options alone |
| The sidebar toggles (`sidebar_toggle`) | a `toggle button` each, "Toggle left sidebar" and "Toggle right sidebar", `pressed` while its sidebar is open; `click` | the names, which are 1.16.2's (1.15.1 has none), the role and the state |
| "Clear search" in a pane's filter (`tree::filter_field`) | a `button` of that name after the field while the field holds text; `click` empties the field and leaves the focus in it | the button role |
| Every text field (`text_input.rs`: the palette's, the switcher's, the Search pane's, the panes' filters, the prompts', Settings' and the rest) | a text input, a search box where Obsidian's is `type="search"`, named by its placeholder and holding its text; the focus while it has the keyboard; the text, the caret and the selection through the platform's text interface, and a client can move both | nothing in role or name. The text runs and the selection are what Chromium gives an `<input>` for free |
| Files (`explorer.rs`) | the pane a `group` (it holds the keyboard, header and all), in it a `tree` of `tree item`s: name, level, `expanded` on a folder, `selected` on the open file, the extension tag as the description, position and set size among the rows of its folder; the ringed row is the focus while the pane has the keyboard; `click` | all of it but the names: Obsidian's rows are unnamed groups and its keyboard row is a class |
| Bookmarks (`bookmarks.rs`) | the same shape: `group`, `tree`, `tree item`s; a group has `expanded`, the active bookmark `selected` | the same |
| Tags, All properties, Outline (`tree::row`, three lines each in `workspace.rs`), the linked Outline | a `tree` that holds the keyboard itself, `tree item`s; a tag's and a property's count is the description; the heading the caret is under is `selected`; the ringed row is the focus | the same |
| The search results (`search.rs`) | a `tree`: a file's row at level 1 with `expanded` and its match count as the description, each match at level 2 named by its line; the field controls the tree, and the keyboard's row is the focus once Down has put the ring on one | the same |
| The command palette (`palette.rs`) | a `list box` of `list item`s (AccessKit's options) under the field: each named by the command's name, `selected` on the highlighted row and not on the others, its position and the size of the whole list, drawn or not; `click`; the field controls the list and the highlighted row is the focus | all of it but the names: Obsidian's list is text and its row a class |
| The quick switcher (`switcher.rs`) | the same; a row's second line (the path, what an alias stands for) is its description | the same |
| A chooser (`chooser.rs`: Insert template, Change theme, a plugin's suggest modal) | the same; the flair ("Active") is the description | the same |
| A group's tab strip (`render_tab_strip`, the main area's groups and a popout's) | a `page tab list` holding one `page tab` per tab: named by the title, `selected` on the group's active tab and not on the others, its position and the group's size, `click`, which makes it the active tab of the active group. In the active tab a `button` "Close", or "Unpin" on a pinned tab, with `click`; beside the tabs a `button` "New tab" | the roles and `selected`. Obsidian's tab is a named `group` and its three buttons named generics |
| A sidebar's tab icons (`dock_tab`, both sidebars) | a `page tab list` of `page tab`s named by the pane ("Files", "Outline"), `selected` on the one showing, its position among the tabs the sidebar shows, `click` | the same |
| A prompt (`prompt.rs`: rename, move, delete, every question asked through it) | a `dialog`, `modal`, named by its title, the lines under the title as its description; its buttons are `button`s named by their labels with `click`. With a field, the field has the focus inside the dialog; without one, the dialog itself has it | all of it but the names |
| The open-link question (`open_link.rs`) | a `dialog`, `modal`, named "Open external link?", the text and the address as its description; the control the keyboard's ring is on (Cancel on opening, then as Tab moves it) is the focus | the same |
| Settings as the vault window's modal (`settings.rs`) | a `dialog`, `modal`, named "Settings" as its own window is titled; it has the focus until a field of its takes it (in a window of its own it is a `panel` under the `frame` "Settings"). The section list is a `page tab list`, `vertical`, of `page tab`s named by their titles, the one showing `selected`, each with its place among them. A row's control is named by the row's title and described by the row's description: a toggle is a `toggle button` with `pressed` (a switch in gpui's tree); a dropdown a `combo box` whose child says the option showing, and its opened list a `list box` of options with the chosen one `selected`; a slider a `slider` with its value, ends and step, settable through the Value interface; a text or number field an `entry`, the closed face and the open input alike; the accent's swatch a `button`; a row's button a `button` named by its label and described by the row; a row that opens a page a `button` named by the row. Group titles are `heading`s. The Hotkeys rows are a `list` of `list item`s named by the command and described by its hotkeys ("Blank" with none, "Press hotkey..." while one is awaited), with `button`s "Delete hotkey", "Customize this command" and "Restore default"; the pinned commands are a `list` too, each with "Delete" and "Drag to rearrange", under the `heading` "Pinned commands" with "Add a command...". A plugin's own tab is made of the same controls. A control Scoria draws and does not act on yet is in the tree and disabled. See [[#Settings, 2026-12-25]] | all of it but `expanded` on a dropdown, a disabled control's state (a switch reads `read-only`, nothing else says it), a heading's level, and the text of a closed field |
| The palette, the switcher, a chooser | the box around the field and the list is a `dialog`, `modal`, without a name: they have no title | the role and the state |
| Debug info, Download attachments, Copy search results, Frontmatter migration, Export to PDF, Export as image (`debug_info.rs`, `download_modal.rs`, `copy_results.rs`, `migrate_modal.rs`, `export_modals.rs`) | a `dialog`, `modal`, named by its title, which has the focus; the migration's two paragraphs (or "Finished!") and an export's sentence ("Export “Alpha” to PDF with the settings below.") are its description; its buttons are `button`s named by their labels, with `click`. The setting rows of Copy search results, Export to PDF and Export as image are controls as Settings' are: a `toggle button` ("Show path", "Include file name as title", "Landscape", "Show logo", "Privacy mode"), a `combo box` ("Link style", "List prefix", "Page size", "Margin", "Viewport") with its `list box` when open, a `slider` ("Downscale percent", "Zoom"). **The text has no node** | the dialog; the buttons are Obsidian's; the rows' names are Scoria's (Obsidian's controls have none) |
| Manage workspace layouts, File recovery (`layouts.rs`, `recovery_modal.rs`) | the same, with the focus on the field inside the dialog; a layout's row has `button`s Load and Delete layout. File recovery is named by the file's name, which is the title it draws ("File recovery" before a file is chosen), and its "Show changes" is a `toggle button` of that name | the same |
| The Note composer's prompt (`composer_prompt.rs`) | the picker is a `dialog` without a name around its field, as the palette is; the confirmation is `dialog` "Merge file" with its question as the description, a `check box` "Don't ask again" (`checked` when ticked) and `button`s Merge and Cancel. The third stage, the links question, is a prompt | the dialog; the check box and the buttons are Obsidian's |
| A notice (`render_notices`) | a `notification` named by its text, a polite live region: `object:announcement` when it comes up; its button ("Undo") a `button` | all of it; Obsidian's notice has not been probed |
| The editor's suggestion popup, the slash commands' included (`suggest.rs`) | a `list box` of `list item`s with the name, `selected`, the position and the size, the detail at a row's right as the description, and `click`, which writes the row | the same. **The keyboard's row is not the focus**: the editor has no node, so there is no field to name the row (below) |

Two departures in the trees, both forced. A row's name is its text alone, so a tag's count is
the row's description here where Obsidian has it as a second piece of text. And the open file,
the active heading and the active bookmark are `selected`, which is the nearest thing a tree has
to Obsidian's `is-active` mark; a pane without the mark (Tags, the search results) says nothing
of selection.

**A list beside its field.** In all of these but the editor's popup the keyboard is in a text
field and the list is beside it, not under it, so gpui's active descendant (which needs the
focused element above the row) does not apply. AccessKit's own does: a node may name any other
node as its active descendant, and the adapters then report that node as the focus. It takes
the row's node id, which gpui has no accessor for. It can be worked out, though, without
copying anything private: a node's id is the hash of its element's id path,
`Window::with_global_id` builds the `GlobalElementId` of any id under the element being drawn,
and that type's `Hash` writes exactly the path's hash. So `ListFocus::probe`, an element of no
size drawn before the field, is told by which ids the list and the highlighted row are reached
from where it stands, works the two node ids out in prepaint, and the field, prepainted after
it, sets them on its raw node from the closure that already writes its text runs: the active
descendant, and `controls` for the list. This is the combobox pattern with the roles left as
they were: the field is still a text input (an `entry`), not a combo box, since Obsidian's is a
plain text box and nothing collapses. Rows stay real elements, so their bounds and their click
are gpui's. The two ways [[#What is next, in order]] had listed (synthetic rows, an accessor
upstream) were both left alone for this one.

What it costs: the surface repeats the ids on the way to a row (`palette-options`,
`palette-list`, `("palette-row", ix)`), and a change to one without the other loses the focus
silently, because AccessKit ignores an active descendant that is no node of the tree. A
controlled list that is no node it does not ignore (the consumer unwraps it), so a surface
names the list only in a frame that draws it. And it leans on how gpui 0.3.0 derives a node id;
a pin that changed that would show as the focus staying on the field in `dump --focused`.
`a11y.rs` has a test of the one fact it can hold without a window, that a `GlobalElementId`
hashes as a single `u64`.

Three things to know of the result. The focus is on a row whenever one is highlighted, which in
the palette and a chooser is from the moment they open, so the field itself is never announced
as the focus there (the switcher opens on its field while it has no rows, and the Search pane's
field keeps the focus until Down). The control socket's `a11y_tree` still shows the focus on the
field: gpui's dump records its own focus and its own active descendant, not the raw node's, so
for this relation `dump` is the only witness. And an option's hotkeys, told as its keyboard
shortcut, are in gpui's tree and reach nothing on Linux.

Not in the tree yet although they sit beside these: the vault profile's switcher, Help and
Settings (no names in Obsidian at all), the tab-list button at a strip's right end (no name in
Obsidian), the view header's graph button (Scoria's own, so there is no name to observe), a
modal's close cross (no label in Obsidian), a stacked group's spines and a linked tab's link
icon. An `active` header button ("Show search filter" while
the filter shows) does not say so: Obsidian does not either, and `nav_button` cannot tell a
toggle from a button yet.

`ribbon.rs` has two tests against the probe's JSON: the eleven labels are the eleven names in
Obsidian's tree, and Obsidian's buttons are named generics out of the tab order, so a re-run of
the probe on a later Obsidian that changes either fails a test rather than a reader's memory.
`a11y.rs` has two more against the second probe (and that Obsidian's suggestion lists have no
list box, option or `aria-activedescendant`, which is the departure the list boxes make): the placeholders the palette's, the switcher's
and the panes' fields are made with are the names in Obsidian's tree (which is how the switcher's
was found to end in an ellipsis character where Obsidian's ends in three full stops), and
Obsidian's trees and suggestion lists have no tree, list box or `aria-` attribute to follow.
Two more hold the third probe's JSON to the source: the view header's, the Files header's and
"Clear search"'s names are Obsidian's, the mode switch's two names are its two labels with the
line breaks as spaces, the arrows are `disabled` exactly while they have nowhere to go, and
1.15.1's toggles have no name while the names used are 1.16.2's labels; and no modal of
Obsidian's is a dialog, its title and its buttons' text being the strings Scoria's modal is
made with. Three more are the Settings step's: Obsidian's setting controls have a role and
no name, its section list no tab and no selected state, and Scoria's sections are called what
Obsidian's are (the fourth probe's JSON, so an Obsidian that names its controls fails here and
the departure can be looked at again); the icons' names are Obsidian's `aria-label`s and the
three without one have no node; and a slider's request lands on its grid and inside its ends.

## How to check

`tools/atspi-probe/` is the Scoria-side harness, the counterpart of `tools/obsidian-probe/`.

```
tools/atspi-probe/session.sh start      # a headless sway with a virtual keyboard, a session bus and a runtime directory of its own
tools/atspi-probe/session.sh on         # org.a11y.Status.IsEnabled = true, in that session only
tools/atspi-probe/session.sh run nix-shell --run "$CARGO_TARGET_DIR/debug/scoria <vault> --new-window --control <socket>"
tools/atspi-probe/session.sh dump       # the tree, as an outline; --json FILE, --click NAME
                                        # [--role ROLE] [--within ROLE[=NAME]], --focused,
                                        # --select NAME START END, --set-value NAME NUMBER,
                                        # --listen SECONDS
tools/atspi-probe/session.sh stop
```

The outline shows each object's states, its attributes (`posinset`, `setsize`, `placeholder-text`), its relations (`controller-for`) and,
where it has the Text interface, its text, caret and selection. `--focused` prints the one
object that says it has the focus, under the path to it; `--select` moves a field's selection
or caret the way a screen reader's review commands do; `--role` with `--click` takes the first
object of that name and role (a note's `page tab` rather than its row in Files, which comes
first); `--within` with either looks only under the first object of a role, or of a role and a
name (`dialog`, `frame=Settings`), which is how a section of Settings is told from the sidebar
tab of the same name behind it; `--set-value` sets a slider through the Value interface, and the
outline shows an object with that interface as `value=16 in 10..30 step 1`; `--listen` prints the announcements made while it waits, which is the only way to see
a live region work, since an announcement is an event and leaves nothing in the tree.

**The tree without a bus client.** The control socket's `a11y_tree` (`scoria_a11y_tree` over
MCP) returns the tree gpui last built for a window: nested, each node with its role, label,
value and states, `focus` the one node the platform is told has the focus, `outline` the same
as indented text, and `raw` gpui's own dump with the view and source line of each node in a
debug build. It is what gpui hands AccessKit, before any adapter, so it shows the level, the
expanded state and the set size AT-SPI never receives, and it is the quick check of a
surface's shape. It needs accessibility on all the same (gpui builds nothing otherwise) and
answers `active: false` with a null tree until it is. What reaches the platform is still
`dump`'s to say: the two differ, as the table above shows.

The session never touches the desktop: its own `XDG_RUNTIME_DIR` (so its own accessibility bus
socket), `DISPLAY` unset, `GSETTINGS_BACKEND=memory` (the bus launcher mirrors the flag into
GSettings), and the registry daemon started inside it rather than through systemd. The
desktop's `IsEnabled` read `false` before and after. `results/` holds the dumps of 2026-12-24. For the ribbon: before, an application and a frame;
after, the frame with a tool bar of eleven buttons and the four header buttons of the pane that
was showing. For the focus: the palette open with text typed, before (the frame and its
buttons, the focus nowhere) and after (an `entry` named "Select a command...", focused, with
its text and caret). For the trees: before, with the keyboard on a Files row (nothing but the
buttons), and three after: Files with a folder open and the keyboard on a row beside the
Outline; Bookmarks with the keyboard on a group beside Tags; the search results beside Tags.

What this proves is the tree. "A passing headless tree assertion cannot prove what a screen
reader announces", so Orca was run in the same session, once, with its speech off and its debug
log on (Orca 50.3; `session.sh run nix-shell -p orca --run 'orca --disable speech --debug-file
<log>'`; speech stays off because a synthesizer in a private session may still find the
machine's sound card). The log's `SPEECH OUTPUT` and `BRAILLE LINE` lines are what it would
have said and shown; `results/2026-12-24-orca.log` keeps them:

- Files given the keyboard, then Up, Up: the focus moves from the frame to `tree item 'Beta'`
  (the ringed row), then `'Alpha'`, then `'Basalt'`, and each is spoken by its name: "Beta.",
  "Alpha.", "Basalt.".
- The palette opening: "Select a command..." "entry.", and the braille line
  `Select a command...  $l`, then `Select a command... bo $l` once text is typed.
- Escape: "Alpha - v - Scoria" "frame", since the editor that takes the keyboard back has no
  node.

So the focus is followed and the names are read. What Orca does not say is as plain: no "tree
item", no level, no "collapsed", no "2 of 4". The level, the expanded state and the set size
are the ones the AT-SPI adapter drops (the table above); whether Orca would say the rest with
them is not known. The keys were pressed over the control socket, not through the seat, so Orca's own key echo and its
review commands were not exercised. This is a log, not a listening: nobody has heard it.
VoiceOver on the Mac and NVDA or Narrator on `w11` have not been run at all; AccessKit's
adapters are compiled in, and that is all that is known of either.

## What is next, in order

Done on 2026-12-24, second pass: a node for the focused text field (`text_input.rs`), and the
trees.

Done on 2026-12-25: **a list driven from a text field**, the first step of this list as it
stood. The command palette, the quick switcher, the choosers and the editor's suggestion popup
are list boxes of options, and the Search pane's field names the keyboard's row of its tree
([[#What Scoria exposes]], "A list beside its field", has how). Checked through AT-SPI in the
private session, a debug build on a throwaway vault, before and after
(`tools/atspi-probe/results/2026-12-25-lists-*.json`):

- Before: the palette open is `entry "Select a command..."` and nothing under or beside it;
  Down leaves the focus on the entry. The switcher and a chooser the same. The editor's popup
  is not in the tree at all.
- The palette: `list box [vertical]` of `list item`s, `posinset=3 setsize=60` on the third of
  sixty commands though fourteen are drawn; the entry reads `controller-for=(list box)` and has
  `focusable` without `focused`; `--focused` reads `list item "Command palette: Open command
  palette" [focused selectable selected]` on opening, `"Add alias"` and `"Add cursor above"`
  after Down and Down, `"Toggle bold"` (`posinset=1 setsize=3`) after typing `bold`, and the
  entry again once the text matches nothing and the list is gone.
- The switcher: the focus on the entry while there is no row, then `list item "Alpha"`, and
  `"Beta"` after Down. A chooser (Insert template): `"Daily"`, then `"Meeting"`; `click` on a
  row through AT-SPI returned true.
- The search results: the entry reads `controller-for=(tree)` and keeps the focus after a
  query; Down puts it on `tree item "Alpha"` (a file's row), Down again on `tree item "Alpha
  note about basalt."` (a match), and Up, Up gives it back to the entry.
- The editor's popup after `[[a`: a `list box` of six `list item`s, `selectable selected` on
  the highlighted one, moving with Down; the focus stays on the frame. `click` on `"Rocks/Scoria"`
  through AT-SPI wrote `[[Scoria]]`.

What could not be said, and why. The editor's popup has no focus to give: the keyboard is in
the editor, which has no node (step 4 below), so the platform is told the window; a client
hears the selection change at most. A field is not a combo box and says nothing of `expanded`
or of having a popup: gpui has builders for the role and for `expanded`, but a combo box that
is a text field as well is another role with other announcements, and it was left as the
`entry` already checked. An option's keyboard shortcut reaches no AT-SPI client. The set size
arrives only because a list box is one flat set (the adapter reads it from the container); a
tree's still does not. Not run: Orca's log for these surfaces, the slash commands' popup (the
same rows through the same code, the core plugin being off in the scratch vault), and anything
on macOS or Windows.

Done on 2026-12-25, second pass: **the tab headers, the modals and the notices**, which were
the first step's tab headers and the whole of the second. Checked through AT-SPI in the private
session, debug builds before and after on a throwaway vault, driven over the control socket
(`tools/atspi-probe/results/2026-12-25-tabs-*.json`, `-dialogs-*.json`, `-notices-*`):

- Before: no tab anywhere in the tree; with a confirmation, the open-link question or Settings
  up, the focus on the frame (the question's three controls were buttons already, with nothing
  around them); a notice drew and nothing was said (`--listen`: 0 announcements).
- The tabs: three `page tab list`s, the left sidebar's (`"Files" [selectable selected]
  posinset=1 setsize=3`), the group's (`"Alpha"`, `"Beta"`, `"Basalt" [selectable selected]
  posinset=3 setsize=3` with `button "Unpin"` inside, the tab being pinned) and the right
  sidebar's (five). `click` through AT-SPI on `page tab "Beta"` made Beta the active tab (the
  control socket's `state.tabs` and `file` agree), `click` on its `"Close"` closed it, on
  `"Unpin"` unpinned Basalt (the button then reads `"Close"`), on `"Outline"` and `"Bookmarks"`
  switched the two sidebars, and on `"New tab"` opened one.
- A confirmation (Delete): `dialog "Delete \"Beta.md\"?" description="It will be moved to the
  system trash." [active focusable focused modal]` holding `button "Cancel"` and `button
  "Delete"`; `click` on Cancel closed it and the file stayed.
- A prompt with a field (Move file): `dialog "Move file to..." description="Beta.md" [active
  modal]`, the focus on `entry "Type a folder"` inside it, and still there after typing.
- The open-link question: `dialog "Open external link?"` with the text and the address as its
  description, the focus on `button "Cancel"`; Tab, Tab, Tab moved it to `toggle button "Always
  open mailto:// links"`, `button "Open Link"` and back to Cancel.
- Settings: `dialog "Settings" [active focusable focused modal]`.
- The palette and the switcher: `dialog [active modal]` around the `entry` and the `list box`;
  the highlighted row is still the focus and still moves with Down, so `ListFocus` works from
  inside a dialog.
- A notice: `notification "Copied to your clipboard"`, and `--listen` printed
  `object:announcement polite from notification "Copied to your clipboard"` once.
- Orca 50.3, speech off, its log in `results/2026-12-25-dialogs-orca.log`: "Delete "Beta.md"?"
  "dialog It will be moved to the system trash."; "Move file to..." "dialog Beta.md" "Type a
  folder" "entry."; "Open external link?" "dialog This link will open…" "Cancel" "button.",
  then "Always open mailto:// links" "toggle button not pressed." and "Open Link" "button." as
  Tab moves; "Settings" "dialog"; for the palette "dialog" "List with 14 items" and the row;
  and for the notice "Copied to your clipboard", with the focus left where it was.

**Behind a modal** the rest of the window stays in the tree, as it stays on screen and as
Obsidian's stays in Chromium's; `modal` on the dialog is what tells a client not to go there.
Nothing is hidden or disabled: gpui has no way to say either. A client that clicks behind it all
the same gets what the mouse gets, since a click is a press at the node's centre: `click` on the
ribbon's "Open graph view" with the palette up closed the palette and opened no graph.

What could not be said, and what was left:

- **A modal with a field has its dialog a step outside its box.** The prompt's box tracks its
  field's focus handle, and two nodes tracking the focused handle is a panic, so with a field
  the dialog is an element around the box and without one it is the box.
- **An inactive tab has no "Close".** Its cross is drawn only under the pointer, and a client's
  click on a button that is not drawn lands on the tab under it (seen: it activated the tab). So
  the button is a node only in the active tab and in a pinned one, where it is always drawn.
- **Pinned is not a state.** Neither ARIA, AccessKit nor AT-SPI has one; a pinned tab is known
  by its "Unpin", as it is in Obsidian.
- **`setsize` spills.** The adapter reads it from the nearest ancestor that has one, so the
  buttons in a strip say `setsize=3` with no position.
- **Settings says `click`**, because its panel has a click listener and gpui advertises one for
  every such node; and nothing inside it has a node.
- **A notice is announced once.** A repeated notice is renewed in place under the same id and
  with the same text, so nothing changes and nothing is said the second time. An alert's
  politeness is told only through the announcement: the node itself carries no `live` attribute
  on AT-SPI.
- **A tab is never the focus.** The keyboard does not go to a tab header in Obsidian or here,
  so a screen reader reaches the tabs by its own review commands or not at all, and Orca's log
  has no line for them.
- A prompt's own suggestion list and its dropdown have no nodes.
- Not run: a popout window's strip (the same code), a stacked group, and anything on macOS or
  Windows.

### The remaining modals and the shell's buttons, 2026-12-25

The third pass of 2026-12-25 took what was left of the first step and of the second: **the
nine titled modals** that were still without a dialog, and **the Files pane's header, a note's
view header, the sidebar toggles and "Clear search"**. Obsidian was probed first
(`tools/obsidian-probe/accessibility-shell-buttons.mjs`, 1.15.1 at both ends of the run,
[[Specification#The view header, the sidebar toggles, the Files header and the titled modals]]),
since the view header's name in the reading view, the fold button's second name, the toggles on
1.15.1 and every modal's tree were unread. Then checked through AT-SPI in the private session,
debug builds before and after on a throwaway vault, driven over the control socket
(`tools/atspi-probe/results/2026-12-25-shell-*.json`, `-modals-before-*.json`,
`-modals-after-*.json`):

- Before: the Files pane is its `tree` alone, the view header and the two toggles are not in
  the tree, and with each of the nine modals up there is no `dialog`: the focus is on the frame
  for the seven that hold the keyboard on their box, and on the bare `entry` for Manage workspace
  layouts, File recovery and the Note composer's picker.
- The shell: `toggle button "Toggle left sidebar" [pressed]`; in the Files pane's `panel`,
  `button "New note"`, `"New folder"`, `"Change sort order"`, `toggle button "Auto-reveal current
  file"`, `button "Expand all"`; after the group's tabs `toggle button "Toggle right sidebar"
  [pressed]`; then `button "Navigate back"`, `"Navigate forward"`, `"Current view: editing Click
  to read Ctrl+Click to open to the right"`, `"More options"`. With Beta (which has a bookmark)
  in the reading view, a folder open, auto-reveal on and the right sidebar collapsed
  (`-shell-after-states.json`): `button "Bookmarked"`, `"Current view: reading Click to edit
  Ctrl+Click to open to the right"`, `"Collapse all"`, `toggle button "Auto-reveal current file"
  [pressed]`, and `"Toggle right sidebar"` without `pressed`. With two groups side by side each
  has its own four.
- A client's `click` on each did what the mouse does, by the control socket's `state`: the mode
  switch went to `reading` and back to `live`; Navigate back and Navigate forward moved between
  Alpha and Beta; Bookmarked opened `dialog "Edit bookmark"`; More options opened the view's
  menu; each toggle collapsed its sidebar and brought it back; Expand all and Collapse all
  opened and closed the folders and swapped names; Auto-reveal went on and off; Change sort
  order opened its menu (a pick in it then changed the order); New note made `Untitled.md` and
  New folder `Untitled/`; and "Clear search" emptied the Outline's filter and left the focus in
  it.
- The dialogs, each `[active modal]`: `"Debug info"` with `button`s Copy to clipboard, Sandbox
  vault, Done; `"Frontmatter migration"` with its two paragraphs as the description and Cancel,
  Start conversion, then `description="Finished!"` with Go back, Done; `"Export to PDF"`
  `description="Export “Alpha” to PDF with the settings below."` with Export to PDF, Cancel;
  `"Export as image"` with its sentence and Save; `"Download attachments"` with Cancel,
  Download; `"Copy search results"` with Copy results, Done; all six `focusable focused`.
  `"Manage workspace layouts"` and `"Alpha"` (File recovery on that note) hold their `entry`,
  which has the focus, with Save (and Load, Delete layout once a layout is saved) and Copy,
  Restore. The composer's picker is a `dialog` around `entry "Select file to merge into..."`,
  and its confirmation `dialog "Merge file" description="Are you sure you want to merge “Alpha”
  into “Beta”? “Alpha” will be deleted."` with `check box "Don't ask again" [checkable]`, Merge
  and Cancel.
- Clicked through AT-SPI in them: "Don't ask again" (then `[checkable checked]`, and
  `dont_ask` true in `state`; again, false), the confirmation's Cancel; Copy to clipboard and
  Done; Start conversion (four files processed) and Done; Save twice, Delete layout (one layout
  left in `workspaces.json`) and Load; File recovery's Copy; Export to PDF's Cancel; Download
  attachments' Cancel; Copy results (the notice) and Done; Export as image's Save, which got as
  far as the file dialog the session does not have.
- No panic in the debug build with any of the eleven states up.

What could not be said, and what was left:

- **Disabled reaches no one here.** Navigate back with nowhere to go is `disabled` in
  Obsidian's tree. `.a11y_disabled(…)` sets it on the raw node, as `set_modal` is set, but the
  AT-SPI adapter gives `enabled sensitive` to every button whatever the node says, and gpui's
  own dump does not show the raw node: it is written and has been seen by nothing. A click on
  the arrow does nothing, as the mouse's does.
- **The toggles' names are 1.16.2's.** The rule is Obsidian's `aria-label` on the pinned
  version, and 1.15.1's is empty; its hover says "Collapse" or "Expand", the same for either
  side. A button with no name is no use, so the later labels were taken early
  (`sidebar_toggle_name`), and a test holds them to the 1.16.2 probe.
- **A toggle says `pressed`, not `expanded`.** Open and collapsed is an expanded state by
  rights, but the AT-SPI adapter drops `expanded` (above) and passes `pressed`, so the sidebar
  toggles are toggle buttons, pressed while the sidebar shows. Obsidian says neither.
- **A menu button does not say it has a menu.** More options and Change sort order are plain
  buttons, as Obsidian's are, and the menus they open have no nodes.
- **The mode switch's name is one line.** Obsidian's label is three; Chromium's tree joins them
  with spaces, and so does the name here. "Ctrl+Click" is what Linux reads; the Mac's label has
  not been observed.
- **File recovery is named by the file.** Its title, the name of the file, is drawn here and is
  in Obsidian's DOM at zero size; before a file is chosen the name is "File recovery".
- **Two of the three boxes with a field needed no wrapper.** The layouts modal and File
  recovery track no focus handle on their box (the field alone does), so the box is the dialog
  and the field inside it has the focus, with nothing claiming it twice. The composer's picker
  is the same; its confirmation tracks its own handle and is the focus itself.
- **Inside the modals only the buttons and one check box have nodes.** The text (Debug info's,
  the copied results, File recovery's versions and diff, the migration's counters), the
  thumbnails of Download attachments, and every setting row's toggle, dropdown and slider have
  none: in Obsidian those controls have a role and no name, and they are the Settings step's.
  The composer's rows are no list box yet, so its picker says the field and nothing of the row.
- **The view header's graph button has no node**: Obsidian's header has no such button, so
  there is no name to give it.
- **Two groups' headers are told apart by order alone.** With two tab groups side by side the
  tree has two of each header button, all children of the frame: each four follow their own
  group's `page tab list` and have their own bounds, but nothing around a group says which is
  whose. A `group` around each tab group is the way, and was left.
- **A dialog and its button may share a name.** `dialog "Export to PDF"` holds `button "Export
  to PDF"`, as Obsidian's title and button do; `dump --click "Export to PDF"` takes the dialog,
  which has no action, so the button needs `--role button`.
- Not run: Orca's log for these, and anything on macOS or Windows.

A second pass the same day, reviewing the first, in a debug build with a popout window and with
two tab groups: each of the nine opened by its command and from the palette, Tab, Shift+Tab and
text sent to each, one opened over another and the palette, the switcher, a prompt and Settings
opened over them, each closed with Escape: no panic, and the keyboard back in the editor. Clicked through
AT-SPI and then with the mouse, to the same end on disk and in `state`: the confirmation's Merge
and the links question's "Just once" (the note merged, the link rewritten), the migration's Go
back, Restore (the snapshot's bytes back in the file), Download (a note with an image on a local
HTTP server: the file fetched, the embed rewritten), Sandbox vault (a new vault in the temporary
folder, opened), and Export to PDF's confirm as far as the file dialog the session does not
have. A click on Navigate back with nowhere to go changed nothing but the focus, which leaves the
editor as it does under the mouse. The mode switch's name followed the mode after Ctrl+E, the
command, a click in the other group and in a popout; the toggles lost `pressed` after the
commands and in a window started with both sidebars collapsed, where no button of a collapsed
sidebar is in the tree (a sidebar cannot be dragged shut here: the drag stops at 150 px).

**The mode switch's icon was the wrong way round**, which the probe showed on the way:
Obsidian's button draws the mode a click goes to, `lucide-book-open` while editing and
`lucide-edit-3` (Lucide's `pen-line`) while reading, and Scoria drew a pencil while editing and
the book while reading. `mode_switch_icon` in `workspace.rs` now has Obsidian's two, with a test
against the probe's JSON. Screenshots of the debug builds before and after the pass, at 1600 by
1000 with a note editing and reading, differ in those 16 by 16 pixels and nowhere else, so the
roles moved nothing.

### Settings, 2026-12-25

The second step of the order: what is inside Settings, and the setting rows the nine titled
modals had been left without. Obsidian's tree was probed first
(`tools/obsidian-probe/accessibility-settings.mjs`, [[Specification#Settings]]).

**The one departure from the names rule.** Obsidian gives a setting's toggle, dropdown, slider,
number field and colour a role and no name; the title beside each is text tied to nothing. A
control without a name is the rule's case for no node at all, and a Settings of nodeless
controls is no Settings. So here, and only here, the name is not an observed `aria-label`: it
is the row's own title, the string Obsidian draws beside the control, and the row's
description is the control's description. Nothing is invented; a string that was on screen is
tied to the control it was written for. The icons keep the rule: they take Obsidian's
`aria-label`s, and the three it gives none (the modal's close cross, a page's back chevron, the
Spellcheck row's cog) have no node. `a11y.rs` holds the probe's JSON to both halves.

What the surfaces say is in the table of [[#What Scoria exposes]]. How it is made:

- **A toggle is a switch**, not a check box: it is drawn as one and AccessKit has the role,
  which AT-SPI is told as a toggle button with `pressed`. Obsidian's is a check box by its
  markup.
- **A dropdown's value is a child.** AT-SPI is given a string value for a label and for nothing
  else, so a combo box named "Default editing mode" said nothing of "Live Preview". The combo
  box has one synthetic child, a selected option named by the value, which is also the shape
  Chromium gives a `<select>` (its options are under it whether it is open or not).
- **The opened list is not under its combo box.** The list is drawn deferred, over the rows
  below it, and gpui builds a deferred element's node under the window: the `list box` is a
  sibling of the dialog, after it, with its options `selected` and counted. Nothing ties the
  two (`controls` needs the list's node id, which [[#What Scoria exposes|`ListFocus`]] works out
  for a field and a setting row does not yet), and `expanded` reaches no AT-SPI client.
- **A slider answers `SetValue`.** `slider_request` in `a11y.rs` turns what a client asks
  (a number, or a step up or down) into a value on the slider's own grid and inside its ends,
  or into nothing when it would change nothing, and the row sets it as a click on the track's
  cell does. The track's node is the track: the cells stay as they were.
- **A text field has two elements and one name.** Scoria draws a field's value as plain text
  until a click puts the real input in its place. The closed face is a text input named by the
  row; the input that replaces it takes the same name and description
  (`TextInput::set_a11y_label`) in place of its placeholder, so the object a client clicked and
  the object that then has the focus are called the same. Only one of the two is ever drawn, so
  nothing tracks the field's focus handle twice.
- **A click is answered where the control is.** gpui answers a client's `click` with a press at
  the node's centre, and a section is longer than its window: "Slash commands", below the fold
  of Core plugins, took the click and did nothing. `a11y_on_click` registers one closure for the
  mouse's click and for the client's, so a control scrolled out of sight acts. The rows of the
  section list, the toggles, dropdowns, fields, buttons and the hotkey and plugin rows use it;
  the modals' rows, which do not scroll, keep gpui's.
- **A control that does nothing is still there.** A row Scoria draws for Obsidian's sake and
  does not act on (General's "Check for updates", "Language", the vault's name and folder) has
  its node, with no `click` and disabled. AT-SPI says the second of a switch alone
  (`read-only`).
- **Plugin text is the host's text.** A plugin's tab is drawn from rows the host has already
  held to its limits (lengths, no control characters, a text area's line breaks shown as a
  mark), and a control's name, description and value are those same strings: what is read out
  is what is drawn, and nothing reaches the tree that did not pass the host.

Checked in debug builds of the commit before and of this one, in a private session, on a vault
of four notes with a theme, a snippet and two pinned commands:

- Before: `dialog "Settings"` with a child only on Hotkeys (its filter field) and nothing else
  in any section. After: every section's controls, as above. Dumps of each section, of a
  dropdown open, of a plugin's tab, of Settings in a window of its own and of the four modals
  are in `tools/atspi-probe/results/2026-12-25-settings-*.json`.
- Every section opened through AT-SPI as the modal and as its own window, Tab pressed
  thirty-six times and Shift+Tab four in each (the modal only: the control socket's keys go to
  a vault window), every text field opened and left, the first three dropdowns of each opened
  and shut: no panic, and nothing written to the vault.
- One control of each kind operated through AT-SPI on one vault and with the mouse on another,
  `state` read after each of twenty-one steps: a toggle on and off, a dropdown opened and an
  option taken, Font size and Indent visual width set, Zoom level set and restored, a field
  opened, typed into and entered, two core plugins toggled below the fold, a hotkey added and
  a pinned command deleted. The same `state` at every step, and `app.json`,
  `core-plugins.json`, `hotkeys.json`, `templates.json` and `command-palette.json` byte for
  byte the same. A plugin's tab the same way (toggle, slider, dropdown, field, button), with
  its `data.json` read after each step; and the rows of Export to PDF, Export as image, Copy
  search results and File recovery against `state`.
- Screenshots of the two builds at 1600 by 1000, of seventeen sections, of a dropdown open and
  of three modals: every file the same, byte for byte. The roles moved nothing.

What the trees showed that is not as one would guess:

- **Tab goes nowhere in Settings.** The dialog keeps the focus through every Tab, in both
  builds (the control socket reports the key unhandled): Settings has no ring among its controls except the pinned commands'. In Obsidian Tab
  stops on the section showing, then on each row and its controls. A screen reader's own
  navigation reaches everything and `click` works it, but the keyboard alone does not, which
  is a gap in Settings and not in its tree.
- **A closed field does not say its text on Linux.** The face is an `entry` with its name, its
  description and its placeholder, and no Text interface: the value is in gpui's tree and no
  further. Opened, the field reads its text as every field does.
- **One difference between the two ways was seen, in Export as image, and it was the slider.**
  A second click on its open "Viewport" leaves the list open, by the mouse and through AT-SPI
  alike (the press outside shuts it and the click opens it again). The next step set "Zoom":
  the mouse's press on the track is a press outside the list and shut it, a client's
  `SetValue` is no press and left it up, so one Escape closed the modal after the mouse and
  only the list after the client. A slider's request now shuts an open list before it sets
  the value, in the two export modals, in Settings and in a plugin's tab. Settings' own
  dropdowns shut on the second click either way.
- **A plugin's row can be named twice over by its plugin**: a row that is a button alone has
  the label for a title, and the button then has a name and no description.
- **The plugin list's toggle is named by what the row draws**, "Test Guest v0.0.0", the version
  being part of the title there.
- Not run: Orca's log, and anything on macOS or Windows.

**Reviewed the same day**, in debug builds through AT-SPI, with Settings as the modal and in a
window of its own. What was found and changed:

- **Two rows of one title were one node, and a debug build panicked.** A row's element id was
  made of its title, and gpui refuses two nodes under one id (`Duplicate a11y node id`: a panic
  in a debug build, the second control missing from the tree in a release one). Two installed
  plugins of one name and version did it on opening Community plugins, and two headings a
  plugin gives one name would in its tab. A repeat of a title now has the number of the repeat
  in its id (`rows_called_the_same`). A community plugin whose id is a section's or a core
  plugin's (`general`) did the same to the section list; its tab's id is now its
  own.
- **A NUL in any name took Scoria off the accessibility bus.** A name goes to AT-SPI as a D-Bus
  string, which cannot hold a NUL, and the bus drops the application that sends one: the window
  is gone from the tree until a restart. `"name": "A\u0000B"` in an installed plugin's
  `manifest.json` did it on opening Community plugins; so did a heading `# a\0b` in the
  Outline, which is older than this step. `a11y::said` takes the NUL out of every name,
  description, value and placeholder the trait passes on (a text field's becomes a space, to
  keep its offsets). A line break, a bell, a direction override, a non-character and a name of
  10,000 characters all went through whole, and are told as they are drawn.
- **The pages a row opens** were walked: CSS snippets, the three fonts, Excluded files and the
  ribbon's configuration. Every row's button was "Delete" and nothing said of what; each is
  now described by its row (the font, the rule, the ribbon button's label). A button deleted
  from the ribbon went to "Other ribbon items" as a row without a node, so a client could not
  put it back: that row is a `button` named by its label now. The ribbon's "Drag to rearrange
  (not in Scoria yet)" is disabled. Still without nodes: a font's suggestions, the Add
  exclusion form's suggestions and its field's name, and the colour picker's square and bar
  (its field is an `entry` named by its placeholder, "#rrggbb").
- **What held.** Every section and page opened, every toggle clicked on and off, every
  dropdown opened (an option taken by a client's click in five of them), every field opened and typed in, a
  hotkey recorded, deleted and restored, a pinned command added from the suggester, deleted
  and dragged, each slider set through the Value interface to a number above its top, below
  its bottom, between two steps, infinite and `NaN`: no panic and nothing off the grid.
  Sixteen sequences that depend on what a press does besides the click (a list open and a
  click on another control, on a tab, on the same dropdown, on the chosen option; a field open
  and a click on another field or a tab; a hotkey awaited and a click on a tab, a filter or
  another row) ended in the same state by the mouse and by a client. A right click, a middle
  click, a click with Ctrl or Shift, a double click, a press dragged off before the release
  and a release after a press elsewhere did the same, in eighteen cases over a toggle, a dropdown, a tab,
  a hotkey's and a pinned command's buttons, the accent's swatch and a row that opens a page,
  in the build before this step and in this one. A click on the object of a row the Hotkeys filter has taken away
  does nothing: the object has no action left. A control that is drawn and dead has none.
- **The tree costs nothing that could be measured.** Release builds, Hotkeys (210 rows),
  Community plugins with 150 installed and Editor, sixty scroll steps each with a frame forced
  after every one, accessibility off and on: 22 to 31 ms a step either way (a software
  renderer in a headless session), the two inside each other's spread. Eleven screenshots of
  the release builds of `main` and of this step (ten sections and a plugin's tab) are the same
  files byte for byte.
- **A dropdown in Settings has no keyboard**: Down and Enter with its list open are not
  handled (the file suggester's are). It is the same gap as Tab's, and older than this step.
  Both closed the next day: [[#Settings keyboard, 2026-12-26]].
- **An installed plugin's row is told as it is drawn**, and it is drawn as its manifest has
  it: a direction override in a manifest's name reaches the list of plugins, on screen and in
  the tree, though the plugin's own tab and its rows are escaped (`open_link::shown`). The
  list is escaped too since [[#Settings keyboard, 2026-12-26]].

### Settings keyboard, 2026-12-26

**Tab moves through Settings**, in the vault window's modal and in a window of its own. The
order is Obsidian 1.15.1's ([[Specification#Settings]]: Tab stops once in the section list,
on the section showing, then on each row's controls in document order): the section showing,
a page's back chevron, then every control Scoria acts on, left to right in its row and row by
row (a folder, cog or Options icon before the control, "Restore default" before a slider or
the accent's swatch). Shift+Tab goes back; both go round from the last stop to the first, the
keyboard staying in the dialog. A control drawn and not acted on, a disabled one and a
heading are not stops. The ring is 2 px of `--background-modifier-border-focus` along the
control's edge, and the list scrolls to the control it lands on. A click takes the ring away.

The keys, where the Specification is silent a desktop's: on the section list Up and Down show
the section above or below, Home and End the first and the last (a tab list's keys); Space
flips a toggle (a check box's key; Enter does not); Enter and Space press a button, an icon
and a row that opens a page; Enter opens a text field, Enter in it writes and Escape abandons,
and Tab out of it writes and moves on, as a click away does; a slider takes Left and Down for a
step down, Right and Up for a step up, Home and End for its ends; Enter, Space or Alt+Down open
a dropdown on the option it shows, Up, Down, Home and End move among its options, Enter,
Space or Alt+Up choose, and Escape shuts the list and leaves the keyboard on the dropdown; the
same three open a file suggester, whose own box then has the keyboard. The Hotkeys tab's stops
are its filter (which has the keyboard), its four chips and each row's "Delete hotkey",
"Restore default" and "Customize this command"; Enter on the last waits for the chord as a
click does, the row saying "Press hotkey..." and "Escape cancels" (Scoria's words, also its
description: every other key is recorded, Tab and Space included). The Command palette tab
keeps Obsidian's own keys ([[#Settings, 2026-12-25]]).

**A held key acts once**, unless it only moves: Tab, the section list's arrows, an open list's
and a slider's repeat; Enter, Space and Alt with an arrow do not (a held Space flipped a toggle
37 times in two seconds, and a held Enter on "Delete hotkey" deleted it, then began a capture
and recorded Enter). A held key never begins or feeds a capture. **A stop that is no longer
shown acts on nothing**: a Hotkeys row the filter takes away (by a chip, or once its last
hotkey is deleted under "Assigned") leaves the ring on the filter, a deleted pinned row on the
"+", a row an option hides on the section list, and the ring is always drawn where the
keyboard is.

**The focus follows the ring.** The control the ring is on is the active descendant of the
panel (`a11y_keyboard`), so a screen reader is told it as the focus with the name and the
state it already had: checked through AT-SPI (`dump.py --focused`), the section list's
`page tab "Appearance" [focused selected]`, then `combo box "Base color scheme"` with its
description, then the swatch's `button "Accent color"`. With a dropdown's list open the combo
box keeps the focus: the list is drawn deferred, a sibling of the dialog in the tree, where an
option's claim is dropped (the dialog was told as the focus when an option claimed it), so the
option the keyboard is on is not said yet.

**gpui makes a key a click.** The release of Enter or Space over a focused element with a
click listener is a click (`ClickEvent::Keyboard`), and the panel's own listener reads a click
as one away from what is open: the list Enter opened shut again as the key came up. The panel
now ignores the keyboard's clicks. The control socket's `keys` sends no release, so only real
key presses showed it.

**Not stops yet**: the CSS snippets page's search box and its two buttons, the font, Excluded
files, dictionary and ribbon pages' own controls (only the back chevron and the section list
are reached there), the Spellcheck languages' pills and "+", a file suggester's clear button,
and the modal's close cross.

**The Community plugins list's text is escaped.** A manifest's name, version, author and
description were drawn whole: a direction override turned `evil‮txt.exe v1.0 By Mallory` into
"evilMallory yB 0.1v exe.txt", a line break split the title, forty combining marks were drawn
over the row above, and a name of thousands of characters pushed the toggle off the row. Each
now goes through `open_link::shown_label_start` (the name and the author at most 64
characters, the version 32, the description 600, cut between grapheme clusters), and a title
wider than the column wraps. That is `shown_start` but for the joiners writing and emoji need,
kept where they join something: a zero-width non-joiner or joiner (Persian, a Hindi conjunct,
an emoji family), a variation selector (`❤️`), a subdivision flag's tags. When a field runs
right to left each field of the title is wrapped in a first-strong isolate, so an Arabic name
and its author keep their places. The text was never read as markup, a link, an icon or a
path: it is drawn as text.

### The order from here

1. **A stacked group's spines** as tabs, which is what was left of this step.
2. **The Settings window**: done 2026-12-25, see [[#Settings, 2026-12-25]], and its keyboard
   2026-12-26, see [[#Settings keyboard, 2026-12-26]]. Left of it: a dropdown's list is not
   tied to its combo box, so the option the keyboard is on is not said; the pages a row opens
   (CSS snippets, a font, Excluded files, the ribbon) have their buttons named and described
   and no Tab stops, and their suggestion lists are no list boxes.
3. **The reading view**: headings with levels, lists, links, tables, from `scoria-markdown`'s
   tree, never a second parser. Text has to be given ids to exist at all.
4. **The editor**, the hardest: a multi-line text input with the text, the caret and the
   selection as synthetic text runs, live while typing. `editor.rs` and `scoria-text` own this.
   The text field showed what it costs: one run per line fragment of at most 255 characters
   (AccessKit indexes a run's characters with a byte), each with its characters' byte lengths
   and its word starts, the selection as a run and a character index, and `SetTextSelection`
   mapped back. For a note that is every visible line each frame, so it has to be built only
   while `Window::is_a11y_active`.
   Its node is also what the suggestion popup waits for: the editor is above the popup, so
   gpui's own `.aria_active_descendant()` on the highlighted row is then enough, with no
   `ListFocus`.
5. Canvas, graph, Bases and PDF last, each needing a design of its own.

Smaller things the trees left: the inline rename fields of Files and Bookmarks
(`inline_field.rs`) are not `TextInput`s and have no node; a row's `click` is its only action,
so a client cannot expand a folder except by clicking it (`Expand` and `Collapse` through
`on_a11y_action` are the way); and the set size of a nested row reaches no adapter until
AccessKit reads it from the row.

For each: probe Obsidian's tree for the surface first (the window outline in the 2026-12-24
results already covers the shell), write what was read into [[Specification]], take the names,
read the shape with `a11y_tree`, and dump the AT-SPI tree before and after.
A pass with Orca's log, as above, is cheap enough to make for each.

See also [[GPUI Kit]] for why the kit's components stay out, [[Development#Accessibility, the ribbon first, 2026-12-24]] and [[Development#Accessibility, the focus and the trees, 2026-12-24]] for the day's two logs, and [[Plugin SDK]]
for the other large piece of work after phase 4.
