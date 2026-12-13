---
title: What Scoria is
description: Scoria is a free desktop app that opens Obsidian vaults as they are — what that means in practice, what it is not, and who it is for.
---

# What Scoria is

Scoria is a free desktop app for Linux, Windows and macOS. It opens a folder of Markdown notes
and lets you read, search, link and edit them.

**It opens an Obsidian vault as it stands.** It uses the same folder, links, canvases, bases
and keyboard shortcuts, and reads the settings in the vault's `.obsidian` folder. There is no
import, export or conversion, and no second copy of your notes in a database. Not everything
Obsidian does is there; [what differs from Obsidian](/docs/reference/differences/) lists the
gaps.

## The promise, stated precisely

You are relying on three rules:

1. **Your vault folder holds your notes.** Scoria finds links, tags and backlinks by reading
   your files. It keeps no database your notes depend on. If you delete Scoria, your notes
   stay where they are.

2. **It does not write a file it has no change for.** Opening a vault, reading notes and
   looking through Settings change no notes. When you quit, Scoria can save your tabs and panes
   in `.obsidian/workspace.json` if their layout changed.

3. **When it does write, it aims to change only what you changed.** An edit keeps the note's
   line endings. A rename changes the links to the note and leaves the rest of each linking
   note alone. Saving a setting keeps the settings Scoria does not recognize.

Scoria keeps a few things of its own in your user configuration folder, outside the vault: the
list of vaults you have opened, recovery copies of notes, which headings are folded, and the
window's zoom. [Open a vault](/docs/open-a-vault/#what-scoria-writes) has the full list.

## What it is not

- **It is not Obsidian, and it is not affiliated with Obsidian.** It is an independent
  app that reads the same files. Obsidian is a trademark of Dynalist Inc.
- **It is not a copy of Obsidian's program.** No code, CSS or icons come from Obsidian. Its
  behavior was written down from watching Obsidian and reading its public documentation, and
  Scoria was written from that description.
- **It does not run Obsidian's community plugins.** They depend on parts of Obsidian that
  Scoria does not have, and running them is not planned. A plugin system of Scoria's own is
  planned instead.
- **It is not a sync service.** There is no Scoria account and no Scoria server. Use git,
  Syncthing, a file-sync service, or Obsidian Sync with Obsidian running; Scoria needs only
  the files.
- **It is not entirely offline.** If a note shows an image from the web, Scoria downloads it
  when it draws the note, so the site hosting the image sees the request. *Download
  attachments for current file* also downloads web images, when you run it.
- **It is not finished.** See [what differs from Obsidian](/docs/reference/differences/).

## Why it exists

An Obsidian vault is plain files in a plain folder that other programs can read. Scoria
exists so there is more than one app for the whole vault, including its links, canvases and
bases. A program can stop being maintained, change its terms, or not be the one you want.

It is also a native app, with no web browser built in. The
[performance page](/docs/reference/performance/) has measurements from one powerful Linux
computer, and explains what they do and do not show.

## Who it is for, today

At version 0.8.1:

- **Good fit now:** reading and searching a vault you keep in Obsidian, or helping to test a
  second app for it.
- **Workable with care:** editing notes, with a backup. You can edit formatted notes (Live
  Preview) or plain Markdown (Source mode), find and replace, work in tables and properties,
  and rename notes with their links updated. The test of editing beside Obsidian passed on
  9 November 2026, but it covered one vault for one week.
- **Not yet:** anyone who depends on community plugins, video that plays inside a note, the
  Web viewer, math that only Obsidian's MathJax understands, or highlighting for code
  languages outside the 85 Scoria supports.

A second test, comparing Obsidian's core plugins side by side on a real vault, passed on
11 December 2026. It also covered one vault, over seven days.

## How it is made

Scoria is written in Rust. Its interface uses [GPUI](https://gpui.rs), the toolkit behind the
Zed editor. The source is public under the MIT license. [How Scoria
works](/docs/reference/architecture/) has the technical details.

## Where to go next

- [Install and run](/docs/install/) — download Scoria and start it.
- [Open a vault](/docs/open-a-vault/) — what happens the first time.
- [Coming from Obsidian](/docs/from-obsidian/) — what carries over, and how to try it safely.
- [Obsidian compatibility](/docs/reference/compatibility/) — the technical details and test results.
