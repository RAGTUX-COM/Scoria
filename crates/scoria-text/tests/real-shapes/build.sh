#!/usr/bin/env bash
# Writes the notes of this folder byte for byte.
#
# They are the shapes real editors leave behind and Obsidian's own writer
# never does: Windows Notepad's "UTF-8 with BOM" (a mark, CRLF, and no ending
# after the line the caret was left on), an editor on Windows that writes CRLF
# without a mark, a Unix file with a block pasted in from a CRLF one, a CRLF
# file a script appended LF lines to, terminal output pasted with its carriage
# returns, and a classic Mac file that has no `\n` at all. `Hub.md` and
# `Sub/Deep.md` link to a note that exists, to the same note by another case,
# and to notes and attachments that are not there.
#
# Every byte is spelled here so a diff of this script is a diff of the bytes:
# `\357\273\277` is the byte order mark, `\r\n` a CRLF ending, `\r` alone a
# lone carriage return. The notes are committed (`.gitattributes` marks the
# folder `-text`, so no checkout converts an ending) and
# `tests/writer_roundtrip.rs` holds each one's length and checksum, so a note
# changed without this script, or a checkout that did convert it, fails there.
# Run it from anywhere; it writes beside itself.
set -euo pipefail
cd "$(dirname "$0")"
mkdir -p Sub

BOM='\357\273\277'

# Windows Notepad, saved as "UTF-8 with BOM": the mark, CRLF throughout, and
# nothing after the last line. The table's last row is ragged, as typed.
{
  printf "$BOM"
  printf '# Shopping list\r\n'
  printf '\r\n'
  printf 'Typed in Notepad, for [[Target]] and [[Missing note]].\r\n'
  printf '\r\n'
  printf -- '- [ ] milk\r\n'
  printf -- '- [x] bread\r\n'
  printf -- '- [ ] caf\303\251 cr\303\250me\r\n'
  printf '\r\n'
  printf '| Item  | Price |\r\n'
  printf '| ----- | ----- |\r\n'
  printf '| milk  | 1.20  |\r\n'
  printf '| bread | 2 |\r\n'
  printf '\r\n'
  printf 'The caret was left here'
} > 'Notepad.md'

# The same editor, a note that opens with YAML: the mark sits before the
# opening `---`, and every line of the block ends CRLF.
{
  printf "$BOM"
  printf -- '---\r\n'
  printf 'title: From Notepad\r\n'
  printf 'tags:\r\n'
  printf '  - windows\r\n'
  printf '  - bom\r\n'
  printf 'done: false\r\n'
  printf 'related: "[[Target]]"\r\n'
  printf 'missing: "[[Missing note]]"\r\n'
  printf -- '---\r\n'
  printf '# From Notepad\r\n'
  printf '\r\n'
  printf -- '- [ ] a task under a block with a mark\r\n'
  printf '\r\n'
  printf 'Body with [[target]].\r\n'
} > 'Notepad frontmatter.md'

# A mark before a block in a Unix file: an editor told to "save with BOM" on
# Linux or macOS, or PowerShell's `Out-File -Encoding utf8` through WSL.
{
  printf "$BOM"
  printf -- '---\n'
  printf 'title: Marked on Unix\n'
  printf 'aliases: [Marked]\n'
  printf -- '---\n'
  printf '# Marked on Unix\n'
  printf '\n'
  printf -- '- [ ] one task\n'
} > 'Bom before frontmatter.md'

# An editor on Windows that writes no mark: CRLF inside the block, in a
# table, in a fenced block and in a callout. The fence holds what looks like
# a task, a table row and a link, none of which is one.
{
  printf -- '---\r\n'
  printf 'title: Crlf blocks\r\n'
  printf 'status: draft\r\n'
  printf 'list: [a, b]\r\n'
  printf -- '---\r\n'
  printf '# Crlf blocks\r\n'
  printf '\r\n'
  printf '| Name | Value |\r\n'
  printf '| :--- | ----: |\r\n'
  printf '| one  |     1 |\r\n'
  printf '| two  |     2 |\r\n'
  printf '\r\n'
  printf '```sh\r\n'
  printf -- '- [ ] not a task\r\n'
  printf '| not | a table |\r\n'
  printf 'echo "[[Target]]"\r\n'
  printf '```\r\n'
  printf '\r\n'
  printf '> [!note] A callout\r\n'
  printf '> with [[Target|a link]] in it\r\n'
  printf '> - [ ] and a task\r\n'
  printf '>\r\n'
  printf '> | in | callout |\r\n'
  printf '> | -- | ------- |\r\n'
  printf '> | a  | b       |\r\n'
  printf '\r\n'
  printf -- '- [ ] a task after the callout\r\n'
} > 'Crlf blocks.md'

# A Unix note with a block pasted in from a CRLF file: the endings change in
# the middle, twice, with a task, a table and a fence on the CRLF side.
{
  printf -- '---\n'
  printf 'title: Pasted\n'
  printf 'source: clipboard\r\n'
  printf -- '---\n'
  printf '# Pasted\n'
  printf '\n'
  printf 'Written on Linux.\n'
  printf -- '- [ ] a unix task\n'
  printf '\n'
  printf 'Pasted from a Windows file:\r\n'
  printf -- '- [ ] a windows task\r\n'
  printf '\r\n'
  printf '| k | v |\r\n'
  printf '| - | - |\n'
  printf '| a | b |\r\n'
  printf '\r\n'
  printf '```\r\n'
  printf 'in a fence\n'
  printf '```\r\n'
  printf '\n'
  printf 'And [[Target]] again on Linux, then [[Missing note]].\n'
  printf 'More Unix lines.\n'
  printf 'And more.\n'
  printf 'And the last.\n'
} > 'Mixed pasted.md'

# A CRLF note a script appended to with `echo >>`: mostly CRLF, the tail LF.
{
  printf -- '---\r\n'
  printf 'title: Appended\r\n'
  printf -- '---\r\n'
  printf '# Log\r\n'
  printf '\r\n'
  printf -- '- [x] written on Windows\r\n'
  printf -- '- [ ] also on Windows, see [[TARGET#Section]]\r\n'
  printf '\r\n'
  printf '> [!todo]\r\n'
  printf '> - [ ] inside a callout\r\n'
  printf '\r\n'
  printf -- '- [ ] appended by a script\n'
  printf -- '- [ ] and again\n'
} > 'Mixed appended.md'

# No ending after the last line, where the last line is a task, a table row,
# and a fence's closing line.
{
  printf '# Unended task\n'
  printf '\n'
  printf -- '- [x] done\n'
  printf -- '- [ ] the last line is a task'
} > 'Unended task.md'
{
  printf '# Unended table\r\n'
  printf '\r\n'
  printf '| a   | b   |\r\n'
  printf '| --- | --- |\r\n'
  printf '| one | two |'
} > 'Unended table.md'
{
  printf '# Unended fence\n'
  printf '\n'
  printf '```\n'
  printf '[[Target]]\n'
  printf '```'
} > 'Unended fence.md'

# Terminal output pasted with its carriage returns: a lone `\r` in a
# paragraph and in a fence, in a Unix file and in a CRLF one.
{
  printf -- '---\n'
  printf 'title: Terminal\n'
  printf -- '---\n'
  printf 'Fetching 10%%\rFetching 100%%\n'
  printf '\n'
  printf '```\n'
  printf 'Compiling 1/2\rCompiling 2/2\n'
  printf '```\n'
  printf '\n'
  printf -- '- [ ] a task after the output\n'
  printf '\n'
  printf '| a | b |\n'
  printf '| - | - |\n'
  printf '| 1 | 2 |\n'
} > 'Lone cr.md'
{
  printf '# Terminal on Windows\r\n'
  printf '\r\n'
  printf '```\r\n'
  printf 'Compiling 1/2\rCompiling 2/2\r\n'
  printf '```\r\n'
  printf '\r\n'
  printf -- '- [ ] a task after the output\r\n'
} > 'Lone cr crlf.md'

# A classic Mac file: carriage returns for endings and not one `\n`.
{
  printf '# Classic Mac\r'
  printf '\r'
  printf -- '- [ ] never a line of its own\r'
  printf 'See [[Target]].\r'
} > 'Classic Mac.md'

# The notes with links. `Target.md` exists; `target`, `TARGET` and
# `target.md` are that file by another case; everything named Missing, the
# image and the folder are not there.
{
  printf '# Target\n'
  printf '\n'
  printf '## Section\n'
  printf '\n'
  printf 'Linked from [[Hub]].\n'
} > 'Target.md'
{
  printf "$BOM"
  printf -- '---\r\n'
  printf 'up: "[[Target]]"\r\n'
  printf 'lower: "[[target]]"\r\n'
  printf 'gone: "[[Missing note]]"\r\n'
  printf 'list:\r\n'
  printf '  - "[[TARGET#Section|shouted]]"\r\n'
  printf '  - "[[Missing note|alias]]"\r\n'
  printf -- '---\r\n'
  printf '# Hub\r\n'
  printf '\r\n'
  printf '[[Target]] [[target]] [[TARGET#Section]] [[tArGeT|odd case]]\r\n'
  printf '[[Missing note]] [[Missing note#Heading|alias]] [[missing note]] [[Folder/Missing]]\r\n'
  printf '![[missing.png]] ![[Target]] ![[target#Section]] ![[Target.png]]\r\n'
  printf '[t](Target.md) [l](target.md) [u](TARGET.md#Section) [m](Missing%%20note.md) [f](<Folder/Missing note.md>)\r\n'
  printf '\r\n'
  printf '| link | where |\r\n'
  printf '| ---- | ----- |\r\n'
  printf '| [[target\\|piped]] | [[Missing note\\|gone]] |\r\n'
  printf '\r\n'
  printf '> [!info] [[target]] in a callout title\r\n'
  printf '> and [[Missing note]] in its body\r\n'
  printf '\r\n'
  printf '```\r\n'
  printf '[[Target]] in a fence is no link\r\n'
  printf '```\r\n'
  printf '\r\n'
  printf -- '- [ ] a task that links [[target]]\r\n'
  printf 'no ending after [[Target]]'
} > 'Hub.md'
{
  printf '# Deep\n'
  printf 'Up one folder: [[Target]], [[target]], [t](../Target.md), [l](../target.md).\r\n'
  printf 'Missing: [[Missing note]], [m](../Missing%%20note.md), [[../Nowhere]].\n'
  printf 'A neighbour that is not there: [[Sub/Gone]].\n'
} > 'Sub/Deep.md'
