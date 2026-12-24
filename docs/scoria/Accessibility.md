---
tags:
  - scoria/dev
  - scoria/design
created: 2026-11-15
---
# Accessibility

Until 2026-12-24 Scoria told assistive technology one thing: that it has a window, and the
window's title. Now the ribbon and the dock panes' header buttons are in the tree, with roles,
names and a click a screen reader can make. Everything else is still silent: no note, no file
row, no tab, no modal. This is a parity gap, and still a large one; but the platform is in place
and the first surface went through it end to end, so the rest is work of a known shape. This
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

**What it does not have.** No builder for disabled, read-only, required, invalid, busy or a
live region; no labelled-by, described-by or controls relation; no tooltip. All of these exist
on `accesskit::Node`, and `.a11y_synthetic_children(|b| b.parent_node()…)` reaches the raw node,
which is the way to set them until gpui grows the builders. The kit's guide adds, and the source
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
| the same with `.aria_toggled(…)` | `toggle button` |
| `on_click` | the Action interface with one action, `click` |
| the element's bounds | Component extents, window-relative: the first ribbon button reads 7, 48, 28 × 24, where Obsidian's is at 7.5, 48 |

`click` on "Open command palette", made through AT-SPI, opened the palette (the control socket's
`state.modal.kind` read `palette`). Turning `IsEnabled` off took Scoria off the bus and turning
it on brought it back with the same tree, without a restart.

Not seen yet, because nothing in Scoria says them: `pressed` on the toggle button (it needs a
recording running, which opens the microphone), `selected`, `expanded`, a focused node, values,
text. With the palette open the tree's focus stayed on the window: the palette's input has no
node.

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
  and "Toggle right sidebar". Nothing else in the ribbon changed.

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
any element with an id `.a11y_button(name)`, `.a11y_toggle_button(name, pressed)` and
`.a11y_toolbar(orientation)`. Add the next role there, once, when a surface needs it.

| Surface | Tree | Beyond Obsidian |
| --- | --- | --- |
| The ribbon (`render_ribbon`, names from `ribbon::ITEMS`) | a vertical `tool bar` holding one `button` per button on the ribbon, named by its label, with `click` | the tool bar (Obsidian's container is ignored); the button role; "Start/stop recording" is a `toggle button`, pressed while a recording runs, where Obsidian shows `is-active` only as a class |
| The dock panes' header buttons (`tree::nav_button`, which Bookmarks, the linked views and the panes `workspace.rs` draws all share) | a `button` named by its label, with `click` | the button role |

Not in the tree yet although they sit beside these: the sidebar toggles (no name on 1.15.1; the
1.16.2 names are recorded for when the pin moves), the vault profile's switcher, Help and
Settings (no names in Obsidian at all), the Files pane's header and the tab headers (both drawn
in `workspace.rs`, see the order below). An `active` header button ("Show search filter" while
the filter shows) does not say so: Obsidian does not either, and `nav_button` cannot tell a
toggle from a button yet.

`ribbon.rs` has two tests against the probe's JSON: the eleven labels are the eleven names in
Obsidian's tree, and Obsidian's buttons are named generics out of the tab order, so a re-run of
the probe on a later Obsidian that changes either fails a test rather than a reader's memory.

## How to check

`tools/atspi-probe/` is the Scoria-side harness, the counterpart of `tools/obsidian-probe/`.

```
tools/atspi-probe/session.sh start      # a headless sway, a session bus and a runtime directory of its own
tools/atspi-probe/session.sh on         # org.a11y.Status.IsEnabled = true, in that session only
tools/atspi-probe/session.sh run nix-shell --run "$CARGO_TARGET_DIR/debug/scoria <vault> --new-window --control <socket>"
tools/atspi-probe/session.sh dump       # the tree, as an outline; --json FILE, --click NAME
tools/atspi-probe/session.sh stop
```

The session never touches the desktop: its own `XDG_RUNTIME_DIR` (so its own accessibility bus
socket), `DISPLAY` unset, `GSETTINGS_BACKEND=memory` (the bus launcher mirrors the flag into
GSettings), and the registry daemon started inside it rather than through systemd. The
desktop's `IsEnabled` read `false` before and after. `results/` holds the two dumps of
2026-12-24: before, an application and a frame; after, the frame with a tool bar of eleven
buttons and the four header buttons of the pane that was showing.

What this proves is the tree. "A passing headless tree assertion cannot prove what a screen
reader announces": Orca in a real session is still to be listened to, and so are VoiceOver on
the Mac and NVDA or Narrator on `w11`. Neither of those two platforms has been run with a
client at all; AccessKit's adapters are compiled in, and that is all that is known.

## What is next, in order

1. **The tab headers, the Files pane's header and the sidebar toggles** (`workspace.rs`, left
   alone on 2026-12-24 because other branches were in that file). Obsidian's tab headers are
   `group`s named by the title, with a named Close; a tab list of tabs with `selected` is the
   honest shape. The Files header's five names are already recorded.
2. **The focused thing has a node.** Today the focus is nearly always on an element without
   one, so a screen reader sits on the window whatever the keyboard does. `text_input.rs`
   first (a text field with its value and placeholder), since the palette, the switcher, search
   and every prompt use it.
3. **The trees**: Files, Bookmarks, Outline, Tags, Search results (`tree.rs` and the panes): a
   tree with levels, `expanded` and `selected`, the focused row as the active descendant, and
   position-in-set for the virtualized ones.
4. **The command palette, quick switcher and suggestion popups**: a list box, the selected row
   as the active descendant of the input.
5. **Modals and notices**: a dialog with a name; a notice needs a live region, which means the
   raw node through `a11y_synthetic_children`.
6. **The Settings window**: form controls against `settings.rs`'s rows; toggles are the first
   real use of `pressed`.
7. **The reading view**: headings with levels, lists, links, tables, from `scoria-markdown`'s
   tree, never a second parser. Text has to be given ids to exist at all.
8. **The editor**, the hardest: a text role with the text, the caret and the selection as
   synthetic text runs, live while typing. `editor.rs` and `scoria-text` own this. Plan it only
   after 2 has shown what a text field costs.
9. Canvas, graph, Bases and PDF last, each needing a design of its own.

For each: probe Obsidian's tree for the surface first (the window outline in the 2026-12-24
results already covers the shell), write what was read into [[Specification]], take the names,
and dump the AT-SPI tree before and after. Two things would make the loop faster and are not
built: a control-socket method returning `Window::debug_a11y_tree_json`, so a test can read the
tree without a bus, and a pass with Orca.

See also [[GPUI Kit]] for why the kit's components stay out, [[Development#Accessibility, the ribbon first, 2026-12-24]] for the day's log, and [[Plugin SDK]]
for the other large piece of work after phase 4.
