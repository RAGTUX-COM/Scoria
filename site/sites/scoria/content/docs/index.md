---
title: Manual contents
description: The Scoria manual — installing it, opening a vault, the panes and views, every piece of Markdown syntax it understands, the search grammar, the settings it reads, and reference material on Obsidian compatibility.
---

# The Scoria manual

Scoria is a desktop app for reading and writing the notes in an
[Obsidian](https://obsidian.md) vault. You choose the folder your notes are already in, and
Scoria opens it with the settings Obsidian keeps there. Nothing is imported and nothing is
moved, and you can go on using Obsidian on the same folder.

New here? Read the four *Getting started* pages in order. If you use Obsidian, [Coming from
Obsidian](/docs/from-obsidian/) says what carries over and what is missing.

This manual covers the current release, 0.8.1. Where something is not implemented, the manual
says so, and [what differs from Obsidian](/docs/reference/differences/) lists it all in one
place.

> **Note** Scoria is an independent implementation and is not affiliated with Obsidian.
> Obsidian is a trademark of Dynalist Inc.

> **Warning** Keep a backup of any vault you open in Scoria. Version 0.8.1 is a young
> program. Its editing was tested in a week of use beside Obsidian that ended on
> 9 November 2026, and nothing changed except what a person edited or a rewrite the test
> accounted for. That was one vault and one week, so it does not prove yours is safe. See
> [what differs from Obsidian](/docs/reference/differences/) for the current gaps.

## Getting started

| Page | What it covers |
|---|---|
| [What Scoria is](/docs/what-scoria-is/) | What it is, what it is not, and who it is for |
| [Install and run](/docs/install/) | Downloading it, the first start on each system, building it, the command line |
| [Open a vault](/docs/open-a-vault/) | Choosing your folder, what Scoria reads, what it writes |
| [Coming from Obsidian](/docs/from-obsidian/) | What carries over, what to expect, how to try it safely |

## Using Scoria

| Page | What it covers |
|---|---|
| [The window](/docs/app/window/) | The three panes, tabs, popout windows, history, what is where |
| [The Files view](/docs/app/files/) | The file tree, the header's sort orders, the keyboard, bookmarks |
| [Reading view](/docs/app/reading-view/) | How a finished note is displayed, and what is not drawn yet |
| [Editing a note](/docs/app/editing/) | Live Preview and Source mode, smart lists, auto-pairing, saving, undo |
| [Find and replace](/docs/app/find/) | The in-note search panel, regex, multiple cursors |
| [Backlinks and the side panes](/docs/app/panes/) | Backlinks, unlinked mentions, Outgoing links, Tags, All properties, Outline |
| [Search](/docs/app/search/) | Searching the whole vault, reading the results, explain |
| [Switcher and palette](/docs/app/switcher/) | The quick switcher and the command palette |
| [The graph view](/docs/app/graph/) | The global and local graph, filters, color groups, forces |
| [Managing notes](/docs/app/manage/) | New, rename, move, copy, delete — and the link rewriting |

## Writing notes

Scoria understands Obsidian Flavored Markdown: CommonMark, the GitHub extensions Obsidian
uses, and Obsidian's own syntax. These pages are the syntax reference.

| Page | What it covers |
|---|---|
| [Basic formatting](/docs/format/basic/) | Headings, emphasis, lists, quotes, rules, line breaks |
| [Internal links](/docs/format/links/) | `[[Wikilinks]]`, Markdown links, headings, blocks, aliases |
| [Embedding files](/docs/format/embeds/) | `![[Embeds]]` of notes, sections, blocks and images |
| [Callouts](/docs/format/callouts/) | `> [!note]`, the built-in types, folding |
| [Properties and tags](/docs/format/properties/) | YAML frontmatter, the properties editor, `#tags`, aliases |
| [Block ids and footnotes](/docs/format/blocks/) | `^block-ids`, footnote definitions, inline footnotes |
| [Tables, code and math](/docs/format/code-math/) | Tables and table editing, fenced code, `$math$`, `%%comments%%` |

## Settings

| Page | What it covers |
|---|---|
| [Settings](/docs/settings/) | The tabs Scoria shows, where each value comes from, which controls write |
| [Hotkeys](/docs/hotkeys/) | How `hotkeys.json` is applied, rebinding, unbinding |
| [Scoria plugins](/docs/plugins/) | The experimental plugins of Scoria's own: installing one, what it may do, building one |

## Reference

| Page | What it covers |
|---|---|
| [Search syntax](/docs/reference/search-syntax/) | Every operator in the query grammar |
| [Commands and hotkeys](/docs/reference/commands/) | The command ids, their names, and the default bindings |
| [Obsidian compatibility](/docs/reference/compatibility/) | The four levels of compatibility, and the test results |
| [What differs from Obsidian](/docs/reference/differences/) | What is missing, and what is different on purpose |
| [Vault files and formats](/docs/reference/formats/) | `.obsidian/`, Canvas, Bases, what Scoria reads and writes |
| [How Scoria works](/docs/reference/architecture/) | The crates, the one-parser rule, the cache, the renderer |
| [Performance](/docs/reference/performance/) | Measured indexing and editor numbers, and what costs time |
| [Troubleshooting](/docs/reference/troubleshooting/) | The failures people actually hit |
| [Glossary](/docs/reference/glossary/) | The vocabulary this manual uses |

## Conventions in this manual

Command ids are written as `editor:toggle-source`, because that is the string your
`hotkeys.json` uses and the thing you can search for in the command palette. Keys are
written as Obsidian labels them — `Ctrl + Shift + F` — and on macOS, Ctrl means Cmd unless
a page says otherwise. Settings are named as the Settings window names them. The name beside
one in code, like `alwaysUpdateLinks`, is what it is called in the vault's `.obsidian`
folder; you only need it if you edit those files by hand.

Where a feature is unfinished, the manual says **not yet** and, where it is useful, why.
