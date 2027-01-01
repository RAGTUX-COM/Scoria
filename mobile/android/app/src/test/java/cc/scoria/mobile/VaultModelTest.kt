package cc.scoria.mobile

import java.io.File
import java.nio.file.Files
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class VaultModelTest {
    @Test
    fun decodesVaultInfoListingAndNoteView() {
        val infoJson = """
            {
              "name": "DemoVault",
              "root": "/tmp/DemoVault",
              "config_dir": ".obsidian",
              "file_count": 3,
              "folder_count": 2,
              "note_count": 2,
              "theme": null,
              "css_theme": null,
              "accent_color": null,
              "readable_line_length": true,
              "strict_line_breaks": false
            }
        """.trimIndent()

        val info = ScoriaJson.codec.decodeFromString<VaultInfo>(infoJson)
        assertEquals("DemoVault", info.name)
        assertEquals(".obsidian", info.configDir)
        assertEquals(2, info.noteCount)
        assertTrue(info.readableLineLength)

        val listingJson = """
            {
              "folders": ["Notes", "Notes/Geology"],
              "files": [
                {"path": "Index.md", "kind": "markdown", "size": 24, "mtime_ms": 100},
                {"path": "Map.canvas", "kind": "canvas", "size": 16, "mtime_ms": 100},
                {"path": "Notes/Geology/Basalt.md", "kind": "markdown", "size": 32, "mtime_ms": 100}
              ]
            }
        """.trimIndent()

        val listing = ScoriaJson.codec.decodeFromString<VaultListing>(listingJson)
        val tree = VaultTreeBuilder.build(listing)

        assertEquals(3, tree.size)
        val notesFolder = tree.first() as VaultTreeNode.FolderNode
        assertEquals("Notes", notesFolder.name)
        assertEquals(1, notesFolder.totalFiles)

        val noteJson = """
            {
              "path": "Index.md",
              "content": "---\ntitle: Home\n---\n# Index\n\nSee [[Basalt]]",
              "html": "<h1 data-heading=\"Index\">Index</h1><p>See <a class=\"internal-link\" data-href=\"Basalt\" href=\"Basalt\">Basalt</a></p>",
              "words": 3,
              "chars": 14,
              "tags": ["#guide"],
              "properties": [
                {"key": "title", "value_type": "text", "values": ["Home"]}
              ],
              "headings": [
                {"level": 1, "heading": "Index", "line": 3}
              ],
              "links": [
                {"link": "Basalt", "display_text": null, "resolved_path": "Notes/Geology/Basalt.md", "line": 5}
              ],
              "embeds": [
                {"target": "Basalt", "display_text": null, "resolved_path": "Notes/Geology/Basalt.md", "kind": "markdown", "line": 6, "embedded_html": "<p>Embedded</p>"}
              ],
              "backlinks": []
            }
        """.trimIndent()

        val note = ScoriaJson.codec.decodeFromString<NoteView>(noteJson)
        assertEquals("Index.md", note.path)
        assertEquals("Home", note.properties.first().values.first())
        assertEquals("Notes/Geology/Basalt.md", note.embeds.first().resolvedPath)

        val html = MarkdownHtmlBuilder.wrap(note, info)
        assertTrue(html.contains("Properties (1)"))
        assertTrue(html.contains("internal-embed"))

        val editorJson = """
            {
              "path": "Index.md",
              "text": "# Index\n\nHello **world**",
              "sel_start_utf16": 15,
              "sel_end_utf16": 24,
              "can_undo": true,
              "can_redo": false,
              "dirty": true,
              "crlf": true,
              "bom": true,
              "words": 3,
              "chars": 24
            }
        """.trimIndent()
        val editorState = ScoriaJson.codec.decodeFromString<EditorState>(editorJson)
        assertEquals("Index.md", editorState.path)
        assertTrue(editorState.canUndo)
        assertTrue(editorState.crlf)
        assertTrue(editorState.bom)
        assertTrue(editorState.dirty)

        val searchJson = """
            [{"path": "Index.md", "match_count": 1, "lines": [{"offset": 12, "snippet": "See [[Basalt]]", "ranges": [[4, 14]]}]}]
        """.trimIndent()
        val searchHits = ScoriaJson.codec.decodeFromString<List<SearchHit>>(searchJson)
        assertEquals("Index.md", searchHits.first().path)

        val commandJson = """
            [{"id": "editor:toggle-bold", "name": "Toggle bold", "icon": "lucide-bold", "hotkey": "Ctrl+B", "pinned": true, "executable_on_mobile": true, "score": 1.0}]
        """.trimIndent()
        val commands = ScoriaJson.codec.decodeFromString<List<CommandItem>>(commandJson)
        assertEquals("editor:toggle-bold", commands.first().id)
        assertTrue(commands.first().pinned)

        val settingsJson = """
            {
              "theme": "obsidian",
              "css_theme": "Sienna",
              "available_themes": ["Sienna"],
              "accent_color": "#ca2b27",
              "base_font_size": 18,
              "enabled_css_snippets": ["compact"],
              "available_snippets": ["compact"],
              "readable_line_length": true,
              "strict_line_breaks": false,
              "show_inline_title": false,
              "properties_in_document": "source",
              "use_tab": true,
              "tab_size": 4,
              "smart_indent_list": true,
              "default_view_mode": "preview"
            }
        """.trimIndent()
        val settings = ScoriaJson.codec.decodeFromString<MobileSettings>(settingsJson)
        assertEquals("obsidian", settings.theme)
        assertEquals("#ca2b27", settings.accentColor)
        assertEquals(18, settings.baseFontSize)

        val themedHtml = MarkdownHtmlBuilder.wrap(
            note = note,
            info = info,
            settings = settings,
            themeCss = ":root { --interactive-accent: #ca2b27; }",
        )
        assertTrue(themedHtml.contains("theme-dark"))
        assertTrue(themedHtml.contains("--interactive-accent: #ca2b27;"))

        assertEquals(AppLanguage.EN, AppLanguage.fromCode(null))
        assertEquals(AppLanguage.EN, AppLanguage.fromCode("unknown"))
        assertEquals(AppLanguage.JA, AppLanguage.fromCode("ja"))
        assertEquals(
            listOf(
                VaultLocationSource.ON_THIS_DEVICE,
                VaultLocationSource.GITHUB_REPO,
                VaultLocationSource.OTHER,
            ),
            VaultLocationSource.entries,
        )

        val tempRoot = Files.createTempDirectory("scoria-android-vaults").toFile()
        try {
            val alphaObsidian = File(tempRoot, "Alpha/.obsidian").apply { mkdirs() }
            alphaObsidian.setLastModified(1_000L)
            File(tempRoot, "Alpha").setLastModified(1_000L)
            val betaObsidian = File(tempRoot, "Beta/.obsidian").apply { mkdirs() }
            betaObsidian.setLastModified(2_000L)
            File(tempRoot, "Beta").setLastModified(2_000L)
            assertEquals("Beta", VaultViewModel.findMostRecentInAppVault(tempRoot)?.name)
        } finally {
            tempRoot.deleteRecursively()
        }
    }
}
