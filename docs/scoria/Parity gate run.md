---
tags:
  - scoria/dev
created: 2026-11-16
---
# Parity gate run

The gate for [[Development#Parity (phase 4)]] is **a vault's core plugins behave as Obsidian's
do.** Every row of that section's table is done, so the gate is all that is left to close
phase 4. This note sets out how it is run: what counts as evidence, which vault and plugins it
covers, a sheet for each day, and the log. It follows [[Writer gate run]], and everything that
held there still holds here.

## What the gate claims, and what it does not

The Writer gate was about bytes, and a diff could settle it. This gate is about behavior, so
it needs two kinds of evidence at once:

1. **Bytes, as before.** Every file either app writes during the run is held to the Writer
   gate's rule: nothing moves that nobody touched. `tools/writer-gate/gate.sh` is reused
   unchanged (`jig gate-check`, `jig gate-baseline`), and its baselines carry on from
   `snapshot-2026-11-09g`.
2. **Behavior, side by side.** Each day does the same gestures in both apps on the same
   notes, and writes down every difference a person would notice: a row, a count, an order,
   a label, a missing control, a key that does nothing. The comparison is with your own eyes,
   because no harness can read both apps' views.

Each difference is sorted into one of four kinds, and the verdict depends on the kind:

| Kind | Meaning | Effect on the verdict |
| --- | --- | --- |
| **fixed** | a fault found by the day and fixed with it, with a test | passes |
| **listed** | already in the site's `differences.md`, and it doesn't get in the way of daily use of this vault | passes |
| **accepted** | new, and too small to be worth fixing now: added to `differences.md` the same day | passes, but only if you agree it is small |
| **blocking** | it changes what the vault means, loses work, or stops a plugin's job being done | fails the day until it is fixed |

The gate passes when every enabled core plugin has had its day, no difference is left
**blocking**, and the byte diff from the first snapshot to the last has an author for every
line.

What it does not claim: that Scoria is pixel-identical; anything about plugins this vault
leaves off; anything gpui blocks (window zoom, always-on-top on Wayland, the X11 un-maximize
position bug). Those stay in `differences.md` under their own rows.

## The vault, and the plugins it turns on

The deciding vault is the gate vault again (`$SCORIA_GATE_VAULT`, never named here). After the
Writer gate it holds sixteen notes in the root, `Archive/`, `Daily/` and `Templates/`, two
canvases, a little front matter, `types.json`, `bookmarks.json`, `hotkeys.json`, and the
Templates and Daily notes settings. `core-plugins.json` turns on these 19, and they are the
gate's scope:

| Plugin | Day |
| --- | --- |
| Files (`file-explorer`), Quick switcher, Command palette, Bookmarks | 1 |
| Search (`global-search`) | 1 |
| Backlinks, Outgoing links, Outline, Tags (`tag-pane`), Page preview | 2 |
| Graph | 2 |
| Properties, Word count, the status bar (`editor-status`) | 3 |
| File recovery | 3 |
| Daily notes, Templates, Note composer | 4 |
| Canvas | 5 |
| Bases | 6 |
| Settings, Appearance and Hotkeys (the app around the plugins) | 7 |

`sync` is on too, and it is out of scope: Sync is Obsidian's service, not a format ([[#Traps]]).
The vault turns off Footnotes, Slash commands, the Unique note creator, Random note, Slides,
the Audio recorder, Workspaces, Publish and the Web viewer, so this gate says nothing about
them. Each of those has a probe of its own on record in [[Development]].

## How a day runs

```
jig gate-check         # the harness, then what has moved since the last baseline
#   the Scoria half: the day's gestures, noting what Scoria shows
#   the Obsidian half: the same gestures by hand, noting every difference
jig gate-check         # the bytes, attributed as on the Writer gate
jig gate-baseline      # the day's snapshot
```

The Scoria half can be driven over the control socket in a headless sway (as the Writer gate's
days 4 to 7 were), or by hand. **The Obsidian half is always done by hand**, from a numbered
list with 1-based line numbers, and you say "done" when it is finished. A day's notes go under
its heading below. Each difference gets one line with its kind, and a fix links to its
Development section. When both apps are open on the vault at once, close one before the other
writes, because neither app watches the other's in-memory state.

Build the app from HEAD before each day. A stale release binary wastes the day, as it nearly
did on the Writer gate's day 1.

## The sheet

**Day 1 — finding things.** Files: expand and collapse, the six sort orders, New note and New
folder from the header and from a folder's menu, inline rename, drag a note into a folder and
back, and the file menu's rows on a note, a folder and a canvas. Quick switcher: a partial name,
an alias, an unresolved name with Enter (to create it) and Shift+Enter, a path with a
`/`. Command palette: the first ten rows with an empty query, a fuzzy query, a pinned command.
Bookmarks: open each item, drag to reorder, make a group. Search: a word, a phrase, `path:`,
`file:`, `tag:`, `line:(a b)`, `section:`, a regex, case on and off, collapse and the sort menu,
the result menus on a file row and a match line, and Excluded files with `Archive/` added and
taken out again. Bytes to expect: `bookmarks.json`, `app.json`.

**Day 2 — links.** For a note with the most inbound links: the Backlinks pane (linked and
unlinked, collapse, sort, filter, Link on an unlinked mention), backlinks in the document,
Outgoing links (with unresolved targets), Outline (click, drag a heading, collapse), and Tags
(counts, nested tags, sort). Page preview: hover a link in reading view, Live Preview and
Source mode (with the modifier key set as the vault has it), a heading link, a block link, and
a preview from each pane's rows. Graph: the global graph with each filter, groups, forces and
the Depth of the local graph, with `graph.json` before and after. Bytes to expect: the note
Link writes into, `graph.json`.

**Day 3 — the note's own data.** Properties: add one of each type, change a type (it writes
`types.json`), rename a key, delete one, the All properties pane with its counts and sort, and
the File properties pane in reading view. Word count and the status bar: the words and
characters of the same note, of a selection, of a note with code, a table and a link, and of
CJK text if any is typed. Compare the numbers exactly. File recovery: the two apps keep
separate stores ([[#Traps]]), so compare only the tab, the snapshot list and Show changes on a
note edited in that app, plus the Settings rows.

**Day 4 — making notes.** Daily notes: open today's from the ribbon, with and without the
template, then previous and next. Templates: insert one with `{{date}}`, `{{time}}` and
`{{title}}`, from a template folder with a sub-folder. Note composer: merge one note into
another (Enter, then Shift+Enter on a second pair), extract a selection, and extract a heading,
each under the vault's link format. Compare the bytes of every note involved and of every note
that linked to the source. These are the sharpest bytes of the phase, because they rewrite
links across the vault.

**Day 5 — canvas.** Both canvases, with what the Writer gate left open: copy and paste of a
card (at a desk with a clipboard), card links and file cards, `![[x.canvas]]` embedded in a
note, Export as image, and the Canvas settings (snapping, wheel behavior, the Mod-drag,
card labels, new-file location) each changed in Obsidian and then tried in Scoria. Bytes:
both `.canvas` files and `canvas.json`.

**Day 6 — Bases.** The vault has no `.base` yet, so make one in each app over the notes with
front matter: a table filtered by folder, a formula, a sort, a group, a summary. Then cards,
list and kanban; edit a cell (which writes a note's front matter), a range paste and its Ctrl+Z,
and an embedded `![[x.base]]` in a note. Open each app's `.base` in the other app. Bytes: both
`.base` files and every note a cell edit touched.

**Day 7 — the app around the plugins, and the verdict.** Settings: one row of each kind on
every enabled plugin's tab; Appearance: the theme mode, the font size with the commands, a
snippet toggled; Hotkeys: bind one in each app and check the other reads it. Then `gate.sh
check --from-first`, the verdict below, and the log row.

## Traps

All the [[Writer gate run#Traps]] still apply (never `--stress` or `--synthetic` here,
`workspace.json` is excluded from the diffs, Obsidian rewrites three config files at launch,
and `.claude/` in the vault is Claude Code's). New ones for this gate:

- **`sync` is on in `core-plugins.json`.** If Obsidian Sync is actually connected to this vault,
  a third writer is on the folder. Check Obsidian's Sync tab on day 1, and if Sync is
  connected, pause it for the run.
- **File recovery has two stores.** Scoria keeps snapshots under its own configuration
  folder, and Obsidian keeps them in its IndexedDB. Neither can see the other's snapshots, so
  the day compares behavior, not contents. That difference is listed, not blocking.
- **Bases enabled, no `.base`.** Day 6 adds two files the vault did not have. They are a
  person's edits like any other, and they stay unless you want them gone.
- **`baseFontSize` is 19 in this vault.** Counts that depend on line wrapping (the status bar
  does not, but positions in the outline and the page preview's size do) will differ from a
  default vault's.
- **Settings is a popout window in Obsidian 1.15.** A rect measured in the main window is not
  where its rows are ([[Development#Excluded files, 2026-11-16]]).

## Day 1, 2026-11-27 and 28 — Files, Quick switcher, Command palette, Bookmarks, Search

**Morning check.** Release build of HEAD `2ccda1f`, harness 16/16, no file moved since
`snapshot-2026-11-09g`. **The Scoria half** was driven over the control socket in a headless sway
(2026-11-27, 23:17–23:45); its follow-up checks ran on a copy of the vault as it stood after the
Obsidian half, with the fixed build. **The Obsidian half** was done by hand on 2026-11-28,
12:15–14:28, with notes and screenshots left in the vault.

The kinds were agreed on 2026-11-28. Every **accepted** row is in the site's
`differences.md` under *Panes and plugins*.

| # | Difference | Kind |
| --- | --- | --- |
| D1 | New note (header and folder menu) opens a Rename modal; Obsidian focuses the inline title | accepted |
| D2 | Renaming, moving or deleting an empty folder left the Files row on its old name until the next structural change | **fixed** (`ea98c81`, test `an_empty_folder_renamed_moved_or_trashed_is_a_structural_change`) |
| D3 | The view header's breadcrumb draws the folder part higher than the note name | accepted |
| D4 | New note from a folder's menu replaces the current tab; the header's New note opens a new tab | matched, no difference: probed on day 2 ([[Specification#Which tab a new note opens in]]) |
| D5 | The status bar keeps "*path* changed" after a file operation; Obsidian shows no such text | accepted |
| D6 | Shift+Enter in the quick switcher put a newline in the query and created nothing | **fixed** (`ea98c81`, tests `shift_enter_creates_the_query_as_typed`, `typed_line_breaks_never_enter_a_single_line_field`) |
| D7 | Settings > General names Obsidian 1.14.4 | accepted |
| D8 | Settings > Command palette cannot add, remove or reorder a pin; Scoria reads pins (checked: Obsidian's pin is Scoria's first row) | accepted; **built** 2026-12-25 ([[Specification#Observed pinned commands in Settings, Obsidian 1.15.1]]) |
| D9 | Search counts: Obsidian counts every highlighted occurrence (`line:(react next)` 2, Scoria 1; `section:(supabase postgres)` 9 against 5; `/PZ\d\d/` 50 against 27; `Pipeline` with case 11 against 10), and Scoria's `path:` says "0 results" over 2 files | **fixed**: probed (`tools/obsidian-probe/search-counts.mjs`, [[Specification#Search result counts]]) and built: every occurrence counts, a name hit in the total only, a `path:` hit in the total and beside the file with the whole path for title; tests `search_counts_every_occurrence_as_obsidian_does`, `path_hits_are_their_own_kind`, `touching_hits_are_one`. Not read back on the gate vault |
| D10 | The quick switcher lists bookmarks in Obsidian (`Tech Stack#^055971`, with the bookmark icon); Scoria lists files and aliases only | **fixed**: probed (`tools/obsidian-probe/switcher-keys.mjs`, [[Specification#Observed the quick switcher's keys, rows and bookmarks, Obsidian 1.15.1]]) and built: every bookmark but a group and a graph is a row, its title (behind its group's) over its path, query or address, with the bookmark, search or globe icon, ranked with the files and never in the empty query's list; Enter opens a block bookmark at its block, a folder in Files, a search in Search, a URL outside (tests `bookmarks_are_rows_with_their_title_over_their_target`, `bookmarks_rank_with_the_files_and_are_not_recent`). Left: graph bookmarks (not probed), modifiers on a folder, search or URL bookmark |
| D11 | The quick switcher has no Ctrl+Enter (new tab) or Ctrl+Alt+Enter (to the right), and no footer naming the keys | **fixed**: probed (same script, `s04`–`s06`): Ctrl+Enter a new tab after the active one, Ctrl+Alt+Enter a group to the right, Ctrl+Alt+Shift+Enter a popout window, Shift+Enter and Ctrl+Shift+Enter create the query here or in a new tab, Alt changes nothing; Ctrl or middle click a new tab, Ctrl+Alt+click to the right, no click creates the query; the footer `ctrl ↵ to open in new tab`, `ctrl alt ↵ to open to the right`, `shift ↵ to create`. Built the same (tests `every_enter_on_every_row`, `clicks_with_modifiers`, `the_footer_names_the_three_keys`, `every_enter_binding_parses`). Left: the macOS footer's words (not probed); a block bookmark opened in a popout lands at the top |
| D12 | The switcher's rows are drawn differently: Obsidian prefixes the folder (`Archive/Gate D1 …`) where Scoria puts it on the right, an alias row is the alias over its note's name with a ↪ (Scoria: "alias of …"), and a create row is the query with "Enter to create" (Scoria: "No matching files. Enter to create.") | **fixed**: probed (same script, `s01`–`s03`): a note is its path without `.md` with the folder in front, any other file keeps its extension and has no icon, an alias is the alias over its note's path with `lucide-forward`, a link target no file has carries `lucide-file-plus`, the create row is the query with `Enter to create` and comes only when nothing matches, the empty query with nothing recent reads `No recent files found. Type to search...`, the placeholder `Find or create a note...`. Built the same, and the `.md` left out of what a file row matches (tests `a_file_row_is_its_path_with_the_name_lit`, `a_query_nothing_matches_is_the_create_row`). Left: the empty query's order is Obsidian's (files in the order they were last left) only when the active file was left just before the last one (`recent_files`, `the_empty_query_starts_with_the_file_left_last`) |
| D13 | Shift+Enter in the switcher on a name that exists: Scoria said "File already exists". A probe (`tools/obsidian-probe/switcher-create.mjs`) found Obsidian **opens the note** and creates nothing, for `Alpha`, `alpha`, `Sub/Alpha`, `Tech` and `Two 2`, the root `Alpha.md` over `Sub/Alpha.md`. The `… switched 2.md` and `Untitled.md` of the hand run did not come back under the probe, so they came from some other gesture | **fixed** (test `a_switcher_create_on_an_existing_name_opens_that_note`) |
| D14 | Search does not look inside canvases: Obsidian lists both `.canvas` files for `pipeline` (8 files, 14 results; Scoria 6 files, 13) and for `/PZ\d\d/` | **fixed**: probed (`tools/obsidian-probe/canvas-search.mjs`, [[Specification#Search over canvases]]) and built the same way, card by card, with tests `a_canvas_is_searched_card_by_card_as_obsidian_does` and `a_canvas_name_counts_once_and_an_empty_canvas_still_has_a_name`; `pipeline` then read 14 results in 8 files in Scoria too |
| D15 | With a note open, the palette lists Canvas: Convert to file… and Canvas: Jump to group, which Obsidian shows only on a canvas | accepted |
| D16 | `tgl rd` ranks Toggle numbered list and Toggle light/dark mode the other way round | listed (equal scores, as under Slash commands) |

**Matched.** Folders first under every sort; New folder's inline rename; the file menus on a
note, a folder and a canvas; drag into a folder and back; the switcher's ranking of `tech`, Enter
on an unresolved name creating it in the root and opening it in the current tab, Shift+Enter with
a match creating the query, and a query with a `/` creating the missing folder; the empty
palette as pins, then this session's recent commands, then A to Z, with hotkeys on the right;
bookmarks opening in the current tab, the heading bookmark landing on `## Databases` (line 38),
a group written as `type`, `ctime`, `items`, `title` and appended last, and an item dragged into
a group shown nested in Scoria; search's per-file counts for a word and a phrase, the
collapse switch and sort menu, both result menus' rows; Excluded files hiding `Archive/` and
`"userIgnoreFilters": null` once the rule is deleted, written alike by both apps.

**Bytes.** Every change since `snapshot-2026-11-09g` is a gesture of the day:

- **Scoria, 2026-11-27:** `Gate D1 Scoria renamed.md`, `Gate D1 Scoria switched.md`,
  `Archive/Gate D1 Scoria archived.md` (all empty), the empty folders `Gate D1 Scoria folder/`
  and its `Sub/`, the `Gate D1 group` in `bookmarks.json`, and `app.json`'s
  `"userIgnoreFilters": null`.
- **Obsidian, 2026-11-28:** `parity_gate_day_1_ob_new_note.md`,
  `parity_gate_day_1_ob_new_folder/` with `Gate D1 Obsidian archived.md` and `sub/`,
  `note_to_drag.md`, `Gate D1 Obsidian switched.md` and `… switched 2.md`, `Tech.md`,
  `Untitled.md`, `d1_path_containing_forward_slash/note.md`, `command-palette.json`
  (`app:toggle-right-sidebar` pinned), the bookmarks reordered and `Gate D1 Obsidian group`
  holding Report Engine, `app.json` rewritten to the same bytes after the exclusion was taken
  out, and `appearance.json` and `core-plugins.json` rewritten byte-identical.
- **You:** the three `d1_obsidian_*.md` notes and fourteen screenshots (two of them byte-identical copies
  of another).
- **A driving slip, reverted:** on 2026-11-27 the driver's select-all and typing landed in the
  editor and overwrote `Report Engine.md`; it was restored from `snapshot-2026-11-09g` and
  `cmp` found it byte-identical. Not a fault of either app.

No byte moved that nobody touched.

## Day 2, 2026-12-07 — Backlinks, Outgoing links, Outline, Tags, Page preview, Graph

**Morning check.** Release build of HEAD `db3ba49` with one uncommitted change in the tree (the
Bookmarks pane's click focus, `bookmarks.rs`), harness 16/16. One file had moved since
`snapshot-2026-11-28`: `appearance.json` gained `"showRibbon": true`. Its timestamp
(2026-11-28 15:37:12) is the same second as `app.json` and `core-plugins.json`, both rewritten
byte-identical, which is Obsidian's launch signature ([[Writer gate run#Traps]]), and Obsidian
adding that key on a relaunch with nobody asking is already on record
([[Specification#Where the text size is kept]]). So it was
Obsidian, started once more after the day 1 snapshot was taken. Not a fault of Scoria's.

**The Scoria half** was driven over the control socket in a headless sway, 13:50–14:40; its
follow-up checks ran on a copy of the vault as it stood after the Obsidian half, with the fixed
build. **The Obsidian half** was done by hand, 14:10–14:56, from a list of 25 items, with
screenshots kept outside the vault.

What Scoria showed in its half, on `Data Architecture` unless another note is named:

- **Backlinks pane.** 12 linked mentions in 8 files and 2 unlinked (the alias `lake` in
  `d1_obsidian_quick_switcher_notes` line 3 and in `PLMCRZY` line 15). Collapse results and Show
  more context both toggle. The sort menu has six rows and each order was read back. The filter
  `lake` left 3 files. **Link** on the `PLMCRZY` mention wrote `[[Data Architecture|lake]]` over
  the word and nothing else, and the pane went to 13 linked, 1 unlinked. A click on a file row's
  name opens that note in the current tab.
- **Backlinks in document.** The block under the note has the pane's sections and counts.
- **Outgoing links.** `Legacy Projects`: 5 links, `Day 2 Scratch` shown as not created, no
  unlinked mentions. `PLMCRZY`: 9 links and 1 unlinked. `d1_obsidian_quick_switcher_notes`: 3
  links and 20 unlinked.
- **Outline**, on `Business Model`: 7 headings, a click puts the cursor on the heading's line and
  scrolls to it, the top heading folds.
- **Tags.** One tag, `day4`, count 3. The vault had no nested tag, so the Obsidian half added two.
- **Page preview**, on `Daily/2026.11.09`: in reading view a hover is enough, and the block link
  on line 8 previews the heading the block id sits under, the heading link on line 10 its section.
  Live Preview and Source mode need Ctrl held. Ctrl+hover on a row of Files, Backlinks, Outgoing
  links, Outline and Bookmarks previews too.
- **Graph.** 31 nodes and 50 links. Tags on: 32. Attachments on: 47. Existing files only: 30.
  Orphans off: 13. Search `path:Daily`: 2. A colour group `path:Daily` painted both daily notes
  once Enter was pressed. Link distance was dragged to 378 and back to 250. The local graph had
  9 nodes at depth 1, 12 at depth 2 and 13 at depth 3.

What Obsidian showed is in [[Specification#Observed on the Parity gate's day 2, Obsidian 1.15]].
The kinds were agreed on 2026-12-07: you chose to have D17 and D20 built rather than accepted.
Nine faults were Scoria's and are fixed (`309b096`).

| # | Difference | Kind |
| --- | --- | --- |
| D17 | The Outline had no drag: in Obsidian a heading dragged in the Outline moves its section (`## Memorial` went above `## User Features`) | **fixed**, built to `tools/obsidian-probe/outline-drag.mjs` ([[Specification#The Outline's heading drag]]; tests `a_dragged_heading_moves_its_section_as_obsidian_does`, `a_drop_is_before_a_row_on_its_top_half_and_under_an_open_parent_always`, `a_move_carries_the_headings_indices_with_it`, `the_changed_span_is_the_lines_a_move_touches`); on a copy, `## Memorial` dragged to the end and back under `## User Features` |
| D18 | With a match card open, the Backlinks pane's search field was 40 px wide and hid what was typed; the filter itself worked | **fixed**: the pane now uses the other panes' field (`tree::filter_field`), whose wrappers stretch it; it also gains the magnifier and Clear search. No unit test, a layout fault: checked on screen before and after |
| D19 | Two links to the note on one line were two rows, the line repeated; Obsidian has one row counted 2 | **fixed** (tests `two_links_on_one_line_are_one_row_counted_twice`, `a_backlink_match_names_the_property_it_was_written_in`) |
| D20 | In Live Preview `![[PLMCRZY Mindmap.canvas]]` with text on the next line of the same paragraph was drawn as a link; Obsidian draws the minimap there, as both reading views do | **fixed**: an embed with a source line to itself is a widget (test `an_embed_on_its_own_line_of_a_paragraph_is_a_widget`); read back on the daily note |
| D21 | A graph group's query took effect on Enter; Obsidian paints as it is typed | **fixed** (test `a_group_query_is_taken_as_it_is_typed`) |
| D22 | With a linked local graph's tab active the Outline said "No headings found." and the status bar "0 properties 0 words 0 characters"; Obsidian's go on describing the note | **fixed** (test `a_linked_local_graph_stands_for_its_links_note`); read back: 10 headings, "14 backlinks · 477 words, 3304 characters" |
| D23 | The Backlinks filter kept only the matching rows of a file; Obsidian keeps the file whole (`lake`: "Linked mentions 9" in 4 files, every row of each) | **fixed** (test `the_filter_keeps_every_row_of_a_file_it_lets_through`); read back: 9 in the same 4 files |
| D24 | The graph left canvases out unless Attachments was on; Obsidian always draws them (33 nodes counted off its screenshot against 31, local depth 3: 16 against 14) | **fixed** (test `a_canvas_is_a_node_without_attachments_and_an_image_is_not`); read back: 35 with the day's two new notes, local 16, `path:Daily` still 2 |
| D25 | A nested tag's graph node was labelled `#gate/d2/a`; Obsidian's is `a` | **fixed** (test `a_nested_tag_node_is_named_by_its_last_part`) |
| D26 | The status bar: Obsidian names "2 properties" and counts 431 words, 3,241 characters on `Data Architecture`; Scoria has no properties item and counts 477 and 3304 | carried to day 3, whose plugins these are |
| D4 | (day 1) New note from a folder's menu replaces the current tab, the header's button opens a new one | **matched**, no difference: the hand run remembered the current tab for both, so `tools/obsidian-probe/new-note-tab.mjs` read it on 1.15.1: the header's button opens a new tab and a folder's menu the current one, as Scoria does ([[Specification#Which tab a new note opens in]]) |
| — | Outgoing links: items 9 and 10 of the Obsidian half were read off the backlinks block (the screenshot is "Linked mentions 4", and `Day 2 Scratch`, which the graph shows `Legacy Projects` linking to, is not in it) | **carried to day 3** by your choice: Obsidian's Outgoing links pane is read first thing that day |

**Matched.** Backlinks: the sections and counts (14 linked, none unlinked, once both mentions
were linked, one by each app), Collapse results, Show more context, the six sort orders and the
order by modified time, what Link writes (`[[Data Architecture|lake]]`, by both apps), a file
row's click; the backlinks block under the note. Outline: the headings, the jump, the fold. Tags:
`day4` 3, and the nested `gate` 2 › `d2` 2 › `a` 1, `b` 1. Page preview: no modifier in reading
view, the block link previewing its heading and the heading link its section, Ctrl in the
editing modes, and rows of the side panes, Bookmarks included. Graph: Existing files only taking
out `Day 2 Scratch`, Orphans off, `path:Daily` leaving 2, the group's colour, and `graph.json`
written alike. Tags on adds 3 nodes in both now; Attachments adds the 14 images.

**Bytes.** Every change since `snapshot-2026-11-28` has an author:

- **Obsidian, before the day:** `appearance.json`'s `"showRibbon": true` (the morning check).
- **Scoria, 2026-12-07:** `PLMCRZY.md` line 15, `lake` linked; `graph.json`'s first colour group.
  The Outline drag that did nothing left `Business Model.md` byte-identical.
- **Obsidian, 2026-12-07:** `d1_obsidian_quick_switcher_notes.md` line 3, `lake` linked;
  `Business Model.md`, `## Memorial` and its paragraph moved above `## User Features` by the Outline
  drag, no other byte; `graph.json`'s second group, `"path:Archive  "` as typed, and
  `collapse-forces` back to `true`; `parity_gate_day_1_ob_new_folder/Untitled.md` and
  `Untitled 1.md`, both empty, from the two New notes.
- **You:** `note_to_drag.md`, a newline, a blank line and `#gate/d2/a`, `#gate/d2/b`.

No byte moved that nobody touched. `app.json` and `core-plugins.json` are byte-identical to the
snapshot. The day's snapshot is `snapshot-2026-12-07`.

## Day 3, 2026-12-07 — Properties, Word count, the status bar, File recovery

**Morning check.** Release build of HEAD `e802ec8` (day 2's fixes, committed as `309b096`, and
its record), 817 app tests, harness 16/16, no file moved since `snapshot-2026-12-07`.

**The Scoria half** was driven over the control socket in a headless sway, 17:22–17:28, after a
rehearsal on a copy; its follow-up checks ran on copies of the vault with the fixed build.
**The Obsidian half** was done by hand, 18:15–18:47, from a list of 21 items, with screenshots
kept outside the vault. Each app made a note of its own, `Gate D3 Scoria` and `Gate D3 Obsidian`,
so the two could be compared byte for byte.

What Scoria showed in its half, on `Gate D3 Scoria`:

- **Properties.** One of each type added, with `tags` and `aliases`; a second list item; Number
  changed to Text (`d3number: "42"`); `d3text` renamed in place; `d3check` removed. `types.json`
  gained `d3list`, `d3number`, `d3check`, `d3date` and `d3datetime`.
- **All properties.** `aliases` 2, then the keys of the note at 1 by name, then the keys no note
  has at 0. **File properties** in reading view listed the seven rows, editable.
- **The status bar.** 69 words and 411 characters for the whole file, properties included, the
  same with a line selected, and no properties item.
- **File recovery.** Snapshots at 5:22 PM (0 B) and 5:28 PM (476 B), Copy and Restore, Show
  changes; the Settings tab's four rows.

What Obsidian showed is in [[Specification#Observed on the Parity gate's day 3, Obsidian 1.15]].
The kinds were agreed on 2026-12-07: you chose to have D29 to D32 built rather than accepted.

| # | Difference | Kind |
| --- | --- | --- |
| D26 | (day 2) The status bar counted the whole file split at spaces and named no properties: 477 words and 3304 characters on `Data Architecture` against Obsidian's 431 and 3,241 and "2 properties" | **fixed**, built to `tools/obsidian-probe/word-count.mjs` ([[Specification#The status bar's counts]]; tests in `scoria_text::count` and `the_status_bar_names_properties_and_writes_counts_as_obsidian_does`). The hand run then read the same numbers in both apps on seven notes and a selection (`Gate D3 Scoria` 56 words, 294 characters, 7 properties; a line selected 6 and 40) |
| D27 | Enter after a property's name returned to the note; Obsidian goes on to the value, for a new row and for a rename | **fixed** (test `enter_goes_on_to_the_value_from_a_rows_name`) |
| D28 | Outgoing links: 19 unlinked mentions on `d1_obsidian_quick_switcher_notes` against Obsidian's 22, because "Tech Stack" was a mention of `Tech Stack` alone | **fixed**, read by `tools/obsidian-probe/outgoing-rows.mjs` ([[Specification#Unlinked mentions: a name inside a longer name]]; test `a_name_inside_a_longer_name_is_a_mention_of_its_own`); read back: 22 |
| D29 | The type icon opened the six types, in another order; Obsidian's menu is Property type (Automatic and six, by name), Cut, Copy, Paste, Remove | **fixed**, built to `tools/obsidian-probe/property-menu.mjs` ([[Specification#The type icon's menu]]; test `the_menu_copies_an_entry_and_pastes_it_at_the_end`). What is left is accepted: the menu opens under the row, and Paste takes only Scoria's own copy. Paste was not read back in the app, the headless session having no clipboard |
| D30 | A Checkbox property with no value read "Empty" and opened a text field; Obsidian draws a box with a dash that one click checks | **fixed**; read back: one click wrote `d3check: true` |
| D31 | A time typed to the minute was written `2026-12-07T15:30`; Obsidian writes `2026-12-07T15:30:00` | **fixed** (test `parse_as_reads_what_a_field_commits`); read back |
| D32 | The block drew T, # and a tick for the types where Obsidian draws its icons | **fixed**: the block uses the icons the All properties pane had |
| D33 | Found building D29: a key taken out of `types.json` stayed in the file, because the write merged into what was there. Rename everywhere and Delete property had the same fault | **fixed** (test `a_type_taken_out_of_types_json_leaves_the_file`); read back: Automatic took `d3number` out |
| D34 | After Enter in a value Obsidian leaves the row focused; Scoria returns to the note | accepted |
| D35 | Obsidian lists the values other notes give a key under a text value; Scoria does not | accepted |
| D36 | Obsidian edits a date through a calendar and shows it in the system's format; Scoria takes ISO text | accepted |
| D37 | Show changes folds the unchanged lines in Obsidian; Scoria shows the whole snapshot with the changed lines marked | **fixed**: probed (`tools/obsidian-probe/recovery-diff.mjs`, [[Specification#File recovery's Show changes folds]]) and built: three lines of context, a fold from six lines at an end and eleven between changes, `N lines folded` opened by a click, and a snapshot compared with the one before it, which the probe found Obsidian does (Scoria compared with the file); tests `show_changes_folds_unchanged_lines_as_obsidian_does`, `an_unfolded_run_is_shown_whole`, `a_snapshot_is_compared_with_the_one_before_it`. Left: Obsidian's character-level rows for a line changed at its end, put in or taken out |
| — | The block's keys, values and Add property are not edited in reading view | listed (*Editing properties in reading view*) |
| — | (day 2) Obsidian's Outgoing links pane | **read**: `Legacy Projects` and `PLMCRZY` agree with Scoria, and the third note's count is D28 |

**Matched.** The bytes of a property of each type, a second list item, a rename in place, a
removal, and Number to Text; `types.json`, which Obsidian rewrote byte-identical to Scoria's; the
All properties pane's order and counts; File properties editable in reading view; the snapshot
rows' date and size, Copy and Restore; the Settings rows of File recovery.

**Not read.** The All properties sort menu, and whether Ctrl+A selects a property's name
([[Specification#Not settled: day 3]]).

**Bytes.** Every change since `snapshot-2026-12-07` has an author:

- **Scoria, 2026-12-07:** `Gate D3 Scoria.md`; the five `d3` keys in `types.json`.
- **Obsidian, 2026-12-07:** `Gate D3 Obsidian.md`; `types.json` (18:30), `app.json`,
  `appearance.json` and `core-plugins.json` (18:15, its launch) rewritten byte-identical.
- **You:** nothing in the vault.

No byte moved that nobody touched. The day's snapshot is `snapshot-2026-12-07b`.

## Day 4, 2026-12-10 — Daily notes, Templates, Note composer

**Morning check.** Release build of HEAD `aff91b8` (day 3's fixes, committed as `30dcd25`, and
its record), 820 app tests, harness 16/16, no file moved since `snapshot-2026-12-07b`.

**The Scoria half** was driven over the control socket on the desktop, 20:33–20:34, after a
rehearsal on a copy. It wrote the day's fixtures first, twice over: seven notes `D4 S …` for
itself and the same seven as `D4 O …` for Obsidian, alike but for the letter, and
`Templates/Sub/Day 4 Sub Template.md`. **The Obsidian half** was done by hand, 20:41–21:05,
from a list of 12 items, with four screenshots kept outside the vault.

What Scoria showed in its half:

- **Daily notes.** Today's note from the template, `# 2026.12.10` and
  `Created 2026-12-10 at 20:33:45 from the template.`; previous to `2026.11.09`, to `2026.11.08`,
  then "No previous daily note", and next back the same way to "No next daily note". With the
  template cleared in Settings, an empty note. Each of the two was deleted again, and the
  template picked again.
- **Templates.** The picker listed `Day 4 Sub Template`, `Day 4 Template`; the first, inserted on
  an empty line, wrote `Sub template: D4 S Template target on 2026-12-10 at 20:34:13, year 2026,
  hour 20.`
- **Note composer.** `Merge A` into `Merge B` with Enter: the confirmation, "This will affect 8
  links in 3 files", Just once, "Updated 8 links in 3 files.", the front matter joined and the tab
  on the target. `Merge C` into `Merge D` with Shift+Enter: the source on top, 2 links in 2 files.
  The selection extracted to `D4 S Picked` (23 bytes, no newline) and the heading to
  `S Moved Heading`, each leaving its wikilink.

What Obsidian showed is in [[Specification#Observed on the Parity gate's day 4, Obsidian 1.15]].
The kinds were agreed on 2026-12-10: D38 to D40 fixed, D41 and D42 accepted. The fixes were built
to `tools/obsidian-probe/gate-day4.mjs`, run on Obsidian 1.15.1 the same evening, which also read
what the hand run had not (previous and next) and found D43.

| # | Difference | Kind |
| --- | --- | --- |
| D38 | A daily note's `{{time}}`: Scoria wrote `20:33:45`, the Templates plugin's `timeFormat`; Obsidian wrote `20:41`, the default `HH:mm` | **fixed**: a daily note takes the default date and time formats, as the probe's `s02` did ([[Specification#A daily note's template takes the default formats]]; test `a_daily_note_expands_its_template_with_the_default_formats`); read back: `at 21:23` |
| D39 | Insert template's rows: Scoria `Day 4 Sub Template`, `Day 4 Template`; Obsidian `Day 4 Template`, `Sub/Day 4 Sub Template` | **fixed** ([[Specification#Insert template names a template by its path under the folder]]; test `insert_template_lists_paths_under_the_folder_ignoring_case`); read back on a copy of the vault |
| D40 | Extract this heading: Obsidian rewrote the third note's two links into the section (`[[D4 O Extract#O Moved Heading]]` to `[[O Moved Heading#O Moved Heading]]`, "Updated 2 links in 1 file"); Scoria left them, and they no longer resolved | **fixed**, for both extractions: the Update links question, the other notes' links, the source's own and the ones inside the text ([[Specification#An extraction takes the links into what it moves]]; tests in `scoria_cache::links` and `extract_heading_takes_the_links_into_its_section_along`); read back on a copy: the question, Just once, "Updated 2 links in 1 file.", and the linker's bytes Obsidian's |
| D41 | A merge's target that links to the source: Obsidian wrote the new link at the old offset and damaged the line, in both merges (`Beta body,[[D4 O Merge B]] O Merge A]].`); Scoria rewrote the link in place | accepted, Obsidian's fault ([[Specification#A merge writes the target's own link to the source at its old offset]]) |
| D42 | A deleted note with `trashOption` unset: Obsidian uses the trash of the vault's file system, Scoria the home trash | accepted |
| D43 | Found by the probe: past the first or last daily note Obsidian says "There's no daily note before this one." or "…after this one.", and off a daily note the two commands do nothing; Scoria said "No previous daily note" and "No next daily note", and stepped from today off a daily note | **fixed** ([[Specification#Open previous and next daily note]]); read back |
| — | Open previous and Open next daily note | not run by hand, **read** by the probe's `s03`: the steps agree with Scoria's, a future note included, and the notices are D43 |
| — | (day 3) Ctrl+A in a property's name, and the All properties sort menu | **read**: Ctrl+A selects the name; the menu's four rows and its checked row are Scoria's |

**Matched.** The daily note's name, folder, heading and date, the current tab, and the empty note
without a template; what clearing and picking the template writes to `daily-notes.json`
(Obsidian rewrote it byte-identical to Scoria's); the inserted template, but for its second of
the clock; the merge confirmation, the Update links prompt and both counts; the joined front
matter and the third note's seven rewritten links; `D4 O Extract.md`, `D4 O Picked.md` and
`O Moved Heading.md`, byte-identical to Scoria's once `O` is read for `S`.

**Bytes.** Every change since `snapshot-2026-12-07b` has an author:

- **Scoria, 2026-12-10:** the fourteen fixture notes and `Templates/Sub/Day 4 Sub Template.md`;
  `D4 S Template target.md`, `D4 S Merge B.md`, `D4 S Merge D.md`, `D4 S Extract.md`,
  `D4 S Linker.md`, and the new `D4 S Picked.md` and `S Moved Heading.md`; `D4 S Merge A.md` and
  `D4 S Merge C.md` to the trash; `daily-notes.json`, whose `template` was
  `Templates/Day 4 Template` and is `Templates/Day 4 Template.md` since the picker wrote it.
- **Obsidian, 2026-12-10:** the same six `D4 O` notes and `O Moved Heading.md`, with
  `D4 O Merge A.md` and `D4 O Merge C.md` to the trash; `Daily/2026.12.10.md`, empty, made
  without the template; `daily-notes.json` (20:49) rewritten byte-identical; `Untitled.canvas`,
  `{}`, a new canvas made at 20:46 that was not on the list.
- **You:** nothing in the vault.

No byte moved that nobody touched. `D4 O Merge B.md` and `D4 O Merge D.md` hold the lines D41
damaged; they are Obsidian's own edit and stay as evidence. The day's snapshot is
`snapshot-2026-12-10`.

## Day 5, 2026-12-10 — Canvas

**Morning check.** Release build of HEAD `e02e799` (day 4's fixes, committed as `5d26dec`),
harness 16/16, no file moved since `snapshot-2026-12-10`.

**The Scoria half** was driven over the control socket on the desktop, 21:52–21:53, after a
rehearsal on a copy, with Scoria running under X11: under Wayland a copy made by a synthetic key
never reaches the clipboard. **The Obsidian half** was done by hand, 21:55–22:13, from a list of
9 items, with five screenshots and the exported PNG kept outside the vault. The settings Obsidian
changed were then tried in Scoria on a copy of the vault carrying Obsidian's `canvas.json`.

What Scoria showed in its half:

- **Copy and paste.** `PLMCRZY Mindmap`'s centre card copied to the clipboard as JSON Canvas text
  and pasted at (20, 20), selected, with a new id.
- **A card with links.** In `Data Pipeline Mindmap` a double-click made a 250 by 60 text card;
  a plain click on its `[[Tech Stack]]` did nothing and Ctrl+click opened the note in the same tab.
- **A file card.** *Add note from vault* from the background menu made a 400 by 400 card of
  `Tech Stack.md` in the middle of the view.
- **Embeds.** `D5 Canvas embed.md`, written for the day, shows each canvas as its name and a minimap.
- **Export as image.** The dialog with its defaults, estimate `2,250px x 1,410px`.

What Obsidian showed is in [[Specification#Observed on the Parity gate's day 5, Obsidian 1.15]].
The kinds were agreed on 2026-12-10: all five fixed. They were built to
`tools/obsidian-probe/gate-day5.mjs`, run on Obsidian 1.15.1 the same night, which corrected the
hand run's reading of the paste, bounded the link rule, and found D49.

| # | Difference | Kind |
| --- | --- | --- |
| D44 | A paste: Scoria put the card 20 right and 20 down of the one copied; Obsidian puts the pasted cards in the middle of the view, wherever the pointer is | **fixed** ([[Specification#A paste lands in the middle of the view]]; test `a_paste_is_centred_on_the_point_whatever_was_copied`); read back: a card 280 by 100 at (-15, -125) with the view on (125, -75) |
| D45 | A click on a small card at the opening zoom, and a press on a connector dot without a drag: Obsidian selects the card and creates nothing; Scoria made a new card and an edge to it | **fixed**: a connection released where it began selects the card, and the dot's reach shrinks with the zoom as Obsidian's dot does ([[Specification#A connector dot, pressed and not dragged]]); read back: the click selects `pdfs`, the press on a dot selects the card, a drag out still makes one |
| D46 | A link in a card: Obsidian follows it once the card is selected, in the current tab on a click and a new tab on Ctrl+click; Scoria followed it only on Ctrl+click, selected or not, in the current tab | **fixed** ([[Specification#A link in a card is followed only once the card is selected]]); read back, all four cases |
| D47 | *Add note from vault*: Obsidian puts the card's corner where the menu was opened and writes it first in `nodes`, under the others; Scoria centred it in the view and wrote it last | **fixed**, and *Add card* takes the menu's point too ([[Specification#Where a new card goes, and where in the array]]; test `a_card_sent_to_the_back_is_first_in_the_array`); read back: (-690, 808) for a menu at (-689.6, 808.2), index 0 of 23 |
| D48 | Export as image on a display scaled 1.5: Obsidian's estimate and PNG are in device pixels (`3,375px x 2,115px`, the file 3375 by 2235 with the logo); Scoria's estimate was `2,250px x 1,410px` | **fixed** ([[Specification#Export as image is in device pixels]]; test `the_image_is_in_device_pixels`); read back: `3,375px x 2,115px` |
| D49 | Found by the probe: a connector dragged out and dropped on empty background raises a menu, *Add card* and *Add note from vault*, in Obsidian; Scoria made a text card at once | **fixed**, built to the probe's `s06` ([[Specification#A connector dot, pressed and not dragged]]; test `a_connected_card_faces_the_drop_point`); read back: Escape and a click away make nothing, *Add card* a card at (1100, 270) for a drop at (1100, 300), *Add note from vault* a file card at (1100, 100), first in `nodes` |
| D50 | Ctrl+D on a canvas: nothing in Obsidian (the probe, and checked by hand on 2026-12-10); Scoria duplicated the selection | **fixed**: the binding and its action are gone, and the specification's line that said it duplicates is corrected |
| — | The key order of the two cards Scoria made (`id`, `x`, `y`, `width`, `height`, `type`, …), which Obsidian's next save of the canvas wrote as `id`, `type`, `file` or `text`, `x`, … | no difference: Obsidian wrote its own new file card in the first order too, and the rewrite on a later save is the rule the Writer gate's day 5 settled |

**Matched.** The copied card's bytes; the pasted card selected; a double-clicked card's size and
a file card's; the embeds in reading view; the export dialog's rows and defaults; and all five
settings Obsidian changed (the wheel zooming, Ctrl+drag making a card, no card names, no grid,
a new canvas beside the open note), with `canvas.json` left byte-identical.

**Not read.** A Ctrl wheel under the zoom setting, Scoria's Live Preview of the embeds, and
Scoria's exported PNG ([[Specification#Not settled: day 5]]).

**Bytes.** Every change since `snapshot-2026-12-10` has an author:

- **Scoria, 2026-12-10:** `PLMCRZY Mindmap.canvas`, the pasted card `d7f24f6f03b14624`;
  `Data Pipeline Mindmap.canvas`, the file card `4aa1ab9d2972a68c` and the text card
  `d3d628394e41fe80`; `D5 Canvas embed.md`, new.
- **Obsidian, 2026-12-10:** `PLMCRZY Mindmap.canvas`, the pasted card `46a9a808e7f6d381`;
  `Data Pipeline Mindmap.canvas`, the file card `251a6cdd1dd28b7f`, the text card
  `108c398789490cfd` and the key order of Scoria's two; `canvas.json`, new, the five settings;
  `app.json`, `appearance.json` and `core-plugins.json` (21:55, its launch) rewritten byte-identical.
- **You:** nothing in the vault.

No byte moved that nobody touched. The day's snapshot is `snapshot-2026-12-10b`.

**After the day's snapshot.** At 22:36 Obsidian was opened once more, to check Ctrl+D, and at
22:37 `PLMCRZY Mindmap.canvas` lost the two pasted cards, `d7f24f6f03b14624` and
`46a9a808e7f6d381`, and nothing else: the file is the 29 cards and 30 edges it had before the
day. **You**, in Obsidian, by hand. `app.json`, `appearance.json` and `core-plugins.json` were
rewritten byte-identical by that launch. The snapshot after it is `snapshot-2026-12-10c`.

## Day 6, 2026-12-10 — Bases

**Morning check.** Release build of HEAD `6c50707` (day 5's fixes, `09f8af1` and `bf7eddb`),
harness 16/16, no file moved since `snapshot-2026-12-10c`.

**The Scoria half** was a script driven over the control socket, on the desktop under X11,
23:16, proven twice on a copy first: every step checks the app's state or the bytes on disk and
stops at the first that is not as expected. It wrote the day's fixtures, six notes
`D6/Item 1.md` to `Item 6.md` with `state`, `score`, `due`, `done`, `owner` and a tag, items 1
to 3 for Scoria's edits and 4 to 6 for Obsidian's. **The Obsidian half** was done by hand,
23:23–23:42, from a list of 8 items, with three screenshots kept outside the vault. Obsidian's
base was then opened in Scoria on a copy of the vault.

What Scoria showed in its half:

- **`D6 Scoria.base`**, made by `bases:new-file` and renamed, then through the toolbar: the
  filter `file.inFolder("D6")` (typed in the row's advanced mode), the five property columns, a
  formula `score * 2` shown as `double`, a sort by `score` descending, a group by `state`, a
  Sum on `score`, and views Cards, List and Kanban.
- **A cell edit.** `score` of `Item 1` from 3 to 11: the note changed in that value only.
- **A range paste.** The `due` cells of `Item 3` and `Item 6` copied onto those of `Item 2` and
  `Item 5` wrote both notes, and one Ctrl+Z put both back byte-identical.
- **The embed.** `D6 Base embed.md` draws both bases as live tables with their toolbars.

What Obsidian showed is in [[Specification#Observed on the Parity gate's day 6, Obsidian 1.15]].
The kinds were agreed on 2026-12-10: D51 to D54 fixed, D55 accepted. The fixes were built to
`tools/obsidian-probe/gate-day6.mjs`, run on Obsidian 1.15.1 that night.

| # | Difference | Kind |
| --- | --- | --- |
| D51 | A formula's name: Obsidian 1.15 names the formula (`formulas: double: score * 2`, `formula.double`); Scoria wrote `Untitled` and a `displayName`, as 1.14.5 did | **fixed** ([[Specification#A formula is named, not given a display name]]; tests in `scoria_bases::layout`); read back: the day's script, run again from scratch, writes `formulas:\n  double: score * 2` and `- formula.double` |
| D52 | The simple filter row for `file`: Obsidian offers *links to*, *in folder*, *has tag*, *has property* and their negatives; Scoria offered the text operators and wrote `file == ""` | **fixed**: the bare `file` is the file before it is anyone's note property ([[Specification#The file property's filter row]]); read back: picking `file` gives *links to* |
| D53 | A grouped table's headings: Obsidian writes the property's name and the value (`state` **blocked**) with a fold chevron and puts the notes with no value last, as **None**; Scoria wrote the value and a count and put them first, as `Empty` | **fixed**, with the fold ([[Specification#A grouped table's groups, headings and folds]]; tests in `scoria-bases/tests/table.rs`); read back in a screenshot |
| D54 | A summary on a grouped table: Obsidian adds a row at the foot for the whole table and writes `Empty` where there is nothing to sum; Scoria had neither, and its Average, Unique and rounding differed | **fixed** ([[Specification#Summaries]]; tests in `scoria_bases::summary` with the probe's tables); read back: `Sum 10`, `16`, `14` and a foot `Sum 40` on a fresh copy |
| D55 | A date cell: Obsidian draws a calendar icon and the system's format (`12/13/2026`); Scoria the ISO text | accepted, as D36 is for the Properties block |
| — | Ctrl+Z after the paste, by hand in Obsidian | did nothing, and the two notes kept the pasted dates; the 2026-11-16 probe undid a paste in one step with the keys on the table, so this is taken as focus elsewhere, not a difference |

**Matched.** The two `.base` files key for key, the formula's name apart; `D6 Scoria.base` in
Obsidian (six results, three groups, `double`, the four views) and `D6 Obsidian.base` in Scoria
(79 rows, the seven columns, no error); the bytes a cell edit leaves in a note; a two-cell paste
writing two notes.

**Not read.** Scoria's **New**, the Cards, List and Kanban views on screen
([[Specification#Not settled: day 6]]).

**Bytes.** Every change since `snapshot-2026-12-10c` has an author:

- **Scoria, 2026-12-10:** `D6/Item 1.md` to `Item 6.md`, new; `Item 1`'s `score: 11`;
  `D6 Scoria.base` and `D6 Base embed.md`, new. Its paste into `Item 2` and `Item 5` was undone
  to the bytes they had.
- **Obsidian, 2026-12-10:** `D6 Obsidian.base`, new; `D6/Item 4.md`, `score: 14`; `D6/Item 2.md`
  and `Item 5.md`, the pasted `due` dates, not undone; `Untitled 1.md` and `Untitled 2.md`, two
  presses of the base's **New** that were not on the list; `app.json`, `appearance.json` and
  `core-plugins.json` (23:23, its launch) rewritten byte-identical.
- **You:** nothing in the vault.

No byte moved that nobody touched. The day's snapshot is `snapshot-2026-12-10d`.

## Day 7, 2026-12-11 — Settings, Appearance, Hotkeys

**Morning check.** Release build of HEAD `fbe920f` (day 6's fixes, `a75ff63`), harness 16/16, no
file moved since `snapshot-2026-12-10d`.

**The Scoria half** was a script driven over the control socket, on the desktop under X11,
09:20, proven forward and back on a copy first: every step checks the row's state in Settings
and the file's bytes and stops at the first that is not as expected. It left its changes in
place. **The Obsidian half** was done by hand, 10:29–10:48, from a list of 16 items: read each
row Scoria changed, then put it back, with fourteen screenshots kept outside the vault. So the
settings end the day where they began, and each file Obsidian wrote is compared with what
Scoria's own way back wrote on the copy.

What Scoria did in its half:

- **One row of each kind on the plugins' tabs.** Toggles: Quick switcher's *Show existing only*,
  Backlinks' *Show backlinks at the bottom of notes*, Canvas's *Snap to grid* and Page preview's
  *Reading view* on, Note composer's *Confirm file merge* off. Text: Daily notes' *New file
  location* to `Daily/D7`, Templates' *Time format* to `HH:mm`, File recovery's *Snapshot
  interval* to `10`. A dropdown: Note composer's *Text after extraction* to **Embed new file**.
  Command palette's tab lists the vault's one pinned command and changes nothing (listed).
- **Appearance.** *Base color scheme* from Adapt to system to **Light** (`"theme":
  "moonstone"`); the day's snippet `gate-d7.css` written and turned on (`enabledCssSnippets`);
  *Increase font size* twice and *Decrease font size* once took the Font size row 19, 20, 21, 20
  and wrote nothing.
- **Hotkeys.** The vault's own Alt + T on *Change theme...* read as assigned by me; Alt + L bound
  to *Graph view: Open local graph*.

What Obsidian showed is in [[Specification#Observed on the Parity gate's day 7, Obsidian 1.15]].
The kinds were agreed on 2026-12-11. The fixes were built to
`tools/obsidian-probe/gate-day7.mjs`, run on Obsidian 1.15.1 on a copy of the vault the same
day.

| # | Difference | Kind |
| --- | --- | --- |
| D56 | The snippet, a rule on `.theme-dark, .theme-light`: Obsidian turned the text red in both themes; Scoria read one part of the selector list, so nothing changed in the light theme | **fixed** ([[Specification#A selector list declares through every part]]; test `a_selector_list_declares_through_every_part`); read back: red text on the copy under Light |
| D57 | `switcher.json`: Scoria wrote the one key changed into a vault that had none, and Obsidian reads a file as it stands, so *Show attachments* showed off there, a setting nobody touched | **fixed**: a missing file is Obsidian's three keys and the first change writes them all; a key a file lacks reads as off ([[Specification#`switcher.json` is read as it stands, and first written whole]]; tests in `scoria::switcher`, `scoria::settings`, `scoria-formats`); read back on a fresh copy (three keys) and on the vault, where the fixed Scoria turned *Show attachments* on again at 11:08 with the bytes Obsidian writes for that click |
| D58 | A canvas that links to a note: Obsidian counts its file cards and its text cards' links among the note's backlinks (status bar `4 backlinks` on `Infrastructure`), lists the canvas in the Backlinks pane and joins it in the graph; Scoria indexed notes only and read 3. Seen in a screenshot's status bar, outside the day's list | **fixed** ([[Specification#A canvas is a source of links]]; tests `a_canvas_is_a_source_of_links`, `a_canvas_is_listed_among_the_linked_mentions_and_counted_in_the_status_bar`); read back on a copy: 4 on `Infrastructure`, 7 on `Tech Stack`, the canvas listed with its two lines and no count under *Linked mentions 2* |
| D59 | Quick switcher's tab: Obsidian lists *Show all file types* only while Files and links' own toggle is on; Scoria listed it always | **fixed** (test `the_switcher_lists_all_file_types_only_when_the_vault_shows_them`); read back: two rows on the vault |
| D60 | Daily notes: Obsidian shows *Custom format* whenever the tab opens, a preset included, until a preset is picked; Scoria only for a custom format | accepted |
| D61 | Canvas: the Zoom threshold row prints `100%` and has a Restore default; Scoria prints `0` | accepted |
| D62 | The navigation lists the plugins' tabs by name, and the Hotkeys chips read All, Assigned, Assigned by me, Unassigned; Scoria had the 1.14.5 tab order and the last two chips swapped | **fixed** (test `the_plugin_tabs_are_listed_by_name_and_the_chips_in_obsidians_order`) |
| D63 | Obsidian's Settings has a *Search settings* box, a *Keychain* tab, a *Manage* button on Themes and a *Filter* box on Page preview | accepted |
| — | Command palette: Obsidian's tab adds, deletes and reorders pins | listed; **built** 2026-12-25 ([[Specification#Observed pinned commands in Settings, Obsidian 1.15.1]]) |

**Matched.** Every row Scoria changed read as changed in Obsidian, and the nine files Obsidian
wrote putting them back are byte for byte what Scoria's own way back wrote on the copy (what
the one-key `switcher.json` among them means to Obsidian is D57); the font size
by its commands, 19 to 20 in both with nothing written; Alt + L in Obsidian (the local graph
opened beside the note) and Obsidian's Alt + O on *Outline: Show outline* in Scoria.

**Not read.** The Sync tab (out of scope), the tabs of Options beyond Appearance and Hotkeys,
and what is listed in [[Specification#Not settled: day 7]].

**Bytes.** Every change since `snapshot-2026-12-10d` has an author:

- **Scoria, 2026-12-11:** `.obsidian/snippets/gate-d7.css`, new (the script's fixture);
  `backlink.json`, `file-recovery.json`, `note-composer.json`, `page-preview.json` and
  `switcher.json`, new; `hotkeys.json`, `graph:open-local`; at 11:08, `showAttachments: true`
  in `switcher.json`. Its changes to `appearance.json`, `canvas.json`, `daily-notes.json` and
  `templates.json` were put back by Obsidian.
- **Obsidian, 2026-12-11:** every row put back, which leaves `"theme": "system"` and
  `"enabledCssSnippets": []` in `appearance.json` where there was no key, and `canvas.json`,
  `daily-notes.json` and `templates.json` byte for byte as they were; `hotkeys.json`,
  `outline:open`; `app.json` and `core-plugins.json` rewritten byte-identical.
- **You:** nothing in the vault.

No byte moved that nobody touched. The day's snapshot is `snapshot-2026-12-11`.

## The verdict

**Passed, 2026-12-11.**

- **Every enabled core plugin has had its day.** The 19 of the table above, on days 1 to 6, and
  the app around them on day 7. `sync` stayed out of scope.
- **No difference is left blocking.** The seven days found 63 differences, D1 to D63. Each is
  fixed with a test, listed, accepted into the site's `differences.md`, or closed as matched;
  the kinds were agreed day by day. The last day's five fixes (D56 to D59, D62) were read back
  in the app.
- **The byte diff from the first snapshot to the last has an author for every line.**
  `gate.sh check --from-first` on 2026-12-11 compares the vault with `snapshot-2026-10-18`.
  What it lists is the sum of the days: each day's check attributed everything since the
  baseline before it, in [[Writer gate run]]'s log up to `snapshot-2026-11-09g` and in the log
  below from there, and every morning check found no file moved since the last baseline. No
  line of it is outside a day.

What the verdict does not cover is what the gate never claimed ([[#What the gate claims, and
what it does not]]), and what each day left unread: the *Not read* line of each day above and the *Not settled* lists
in [[Specification]]'s gate sections.

## The log

| Day | Date | Scoria half | Obsidian half | Differences (kind) | Bytes moved, and their authors | Verdict |
| --- | --- | --- | --- | --- | --- | --- |
| 0 | — | — | — | — | baseline carried on from `snapshot-2026-11-09g` | — |
| 1 | 2026-11-27/28 | socket, headless sway | by hand | D1–D16: 4 fixed (D2, D6, D13, D14), 1 listed, 10 accepted, D4 matched (settled on day 2); see [[#Day 1, 2026-11-27 and 28 — Files, Quick switcher, Command palette, Bookmarks, Search]] | all gestures of the day (Scoria, Obsidian, you); none unattributed; baseline `snapshot-2026-11-28` | passed |
| 2 | 2026-12-07 | socket, headless sway | by hand | D17–D26: 9 fixed (D17–D25), D26 carried to day 3, D4 of day 1 closed as matched; Obsidian's Outgoing links pane not read, carried to day 3; see [[#Day 2, 2026-12-07 — Backlinks, Outgoing links, Outline, Tags, Page preview, Graph]] | all gestures of the day (Scoria, Obsidian, you) and Obsidian's `showRibbon` from before it; none unattributed; baseline `snapshot-2026-12-07` | passed, bar Outgoing links |
| 3 | 2026-12-07 | socket, headless sway | by hand | D26–D37: 8 fixed (D26–D33), 4 accepted (D34–D37), 1 listed; day 2's Outgoing links read; see [[#Day 3, 2026-12-07 — Properties, Word count, the status bar, File recovery]] | all gestures of the day (Scoria, Obsidian); none unattributed; baseline `snapshot-2026-12-07b` | passed |
| 4 | 2026-12-10 | socket, on the desktop | by hand | D38–D43: 4 fixed (D38–D40, D43), 2 accepted (D41, D42); previous and next daily note read by a probe; day 3's two unread items read; see [[#Day 4, 2026-12-10 — Daily notes, Templates, Note composer]] | all gestures of the day (Scoria, Obsidian); none unattributed; baseline `snapshot-2026-12-10` | passed |
| 5 | 2026-12-10 | socket, on the desktop under X11 | by hand | D44–D50: all 7 fixed (D49 and D50 found by the probe); the five Canvas settings read by Scoria; see [[#Day 5, 2026-12-10 — Canvas]] | all gestures of the day (Scoria, Obsidian); none unattributed; baseline `snapshot-2026-12-10c`, after your removal of the two pasted cards | passed |
| 6 | 2026-12-10 | a script over the socket, on the desktop under X11 | by hand | D51–D55: 4 fixed (D51–D54), 1 accepted (D55); each base opened in the other app; see [[#Day 6, 2026-12-10 — Bases]] | all gestures of the day (Scoria, Obsidian); none unattributed; baseline `snapshot-2026-12-10d` | passed |
| 7 | 2026-12-11 | a script over the socket, on the desktop under X11 | by hand | D56–D63: 5 fixed (D56–D59, D62), 3 accepted (D60, D61, D63), 1 listed; hotkeys read both ways; see [[#Day 7, 2026-12-11 — Settings, Appearance, Hotkeys]] | all gestures of the day (Scoria, Obsidian); none unattributed; baseline `snapshot-2026-12-11`; `--from-first` is the sum of the days | passed, and the gate with it |
