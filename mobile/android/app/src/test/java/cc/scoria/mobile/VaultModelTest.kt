package cc.scoria.mobile

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class VaultModelTest {
    @Test
    fun decodesVaultInfoAndListingFromRustJson() {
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
    }
}
