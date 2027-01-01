import XCTest
@testable import ScoriaMobile

final class ScoriaBridgeTests: XCTestCase {
    private func makeTempVault() throws -> URL {
        let root = FileManager.default.temporaryDirectory
            .appendingPathComponent("scoria-ios-test-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        let obsidian = root.appendingPathComponent(".obsidian", isDirectory: true)
        let notes = root.appendingPathComponent("Notes/Geology", isDirectory: true)
        try FileManager.default.createDirectory(at: obsidian, withIntermediateDirectories: true)
        try FileManager.default.createDirectory(at: notes, withIntermediateDirectories: true)

        try "{}".write(
            to: obsidian.appendingPathComponent("app.json"),
            atomically: true,
            encoding: .utf8
        )
        try """
        ---
        title: Home Index
        tags: [geology]
        ---
        # Index

        See [[Basalt#Composition|basalt composition]] and ![[Basalt]].
        """.write(
            to: root.appendingPathComponent("Index.md"),
            atomically: true,
            encoding: .utf8
        )
        try "# Basalt\n\n## Composition\n\nVolcanic rock.\n".write(
            to: notes.appendingPathComponent("Basalt.md"),
            atomically: true,
            encoding: .utf8
        )
        try "{\"nodes\":[],\"edges\":[]}".write(
            to: root.appendingPathComponent("Map.canvas"),
            atomically: true,
            encoding: .utf8
        )
        return root
    }

    func testOpensVaultReadsNotePropertiesEmbedsAndLinksThroughRustFFI() throws {
        let root = try makeTempVault()
        defer { try? FileManager.default.removeItem(at: root) }

        XCTAssertFalse(ScoriaBridge.version.isEmpty)

        let session = try ScoriaVaultSession(rootPath: root.path)
        let info = try session.info()
        XCTAssertEqual(info.configDir, ".obsidian")
        XCTAssertEqual(info.noteCount, 2)
        XCTAssertEqual(info.fileCount, 3)

        let listing = try session.listFiles()
        XCTAssertEqual(listing.folders, ["Notes", "Notes/Geology"])
        XCTAssertEqual(listing.files.map(\.path), ["Index.md", "Map.canvas", "Notes/Geology/Basalt.md"])

        let tree = VaultTreeBuilder.build(from: listing)
        XCTAssertEqual(tree.count, 3)

        let indexNote = try session.readNote(at: "Index.md")
        XCTAssertEqual(indexNote.properties.map(\.key), ["title", "tags"])
        XCTAssertEqual(indexNote.properties.first?.values, ["Home Index"])
        XCTAssertEqual(indexNote.embeds.first?.resolvedPath, "Notes/Geology/Basalt.md")
        XCTAssertEqual(
            session.resolveLink("Basalt#Composition", from: "Index.md"),
            "Notes/Geology/Basalt.md"
        )

        let basaltNote = try session.readNote(at: "Notes/Geology/Basalt.md")
        XCTAssertEqual(basaltNote.headings.map(\.heading), ["Basalt", "Composition"])
        XCTAssertEqual(basaltNote.backlinks.count, 2)

        let wrapped = MarkdownDocumentHTML.wrap(note: indexNote, info: info, assetScheme: "scoria-vault")
        XCTAssertTrue(wrapped.contains("Properties (2)"))
        XCTAssertTrue(wrapped.contains("internal-embed"))
    }

    func testEditorPreservesCrlfAndBomAcrossToolbarEditsAndUndoRedo() throws {
        let root = try makeTempVault()
        defer { try? FileManager.default.removeItem(at: root) }

        let crlfURL = root.appendingPathComponent("Notes/CRLF.md")
        let original = "\u{feff}---\r\ntitle: Field\r\nunknown_key: keep-me\r\n---\r\nHello world\r\n"
        try original.write(to: crlfURL, atomically: true, encoding: .utf8)

        let session = try ScoriaVaultSession(rootPath: root.path)
        let opened = try session.openEditor(at: "Notes/CRLF.md")
        XCTAssertTrue(opened.crlf)
        XCTAssertTrue(opened.bom)
        XCTAssertFalse(opened.dirty)

        let ns = opened.text as NSString
        let range = ns.range(of: "world")
        let bold = try session.editorAction(
            "bold",
            selStartUtf16: range.location,
            selEndUtf16: range.location + range.length
        )
        XCTAssertTrue(bold.text.contains("Hello **world**"))
        XCTAssertTrue(bold.canUndo)
        XCTAssertTrue(bold.dirty)

        let saved = try session.saveEditor()
        XCTAssertTrue(saved.content.contains("\u{feff}---\r\n"))
        XCTAssertTrue(saved.content.contains("Hello **world**\r\n"))
        XCTAssertTrue(saved.content.contains("unknown_key: keep-me"))

        let undone = try session.editorAction("undo", selStartUtf16: 0, selEndUtf16: 0)
        XCTAssertTrue(undone.text.contains("Hello world"))
        XCTAssertTrue(undone.canRedo)

        _ = try session.saveEditor()
        let onDiskBytes = try Data(contentsOf: crlfURL)
        XCTAssertEqual(onDiskBytes, Data(original.utf8))
        session.closeEditor()
    }

    func testSearchQuickSwitcherCommandPaletteAndCreateNoteThroughRustFFI() throws {
        let root = try makeTempVault()
        defer { try? FileManager.default.removeItem(at: root) }

        try """
        {"graph": false, "outline": true}
        """.write(
            to: root.appendingPathComponent(".obsidian/core-plugins.json"),
            atomically: true,
            encoding: .utf8
        )
        try """
        {"pinned": ["markdown:toggle-preview"]}
        """.write(
            to: root.appendingPathComponent(".obsidian/command-palette.json"),
            atomically: true,
            encoding: .utf8
        )

        let session = try ScoriaVaultSession(rootPath: root.path)

        let searchHits = try session.search("tag:#geology")
        XCTAssertEqual(searchHits.first?.path, "Index.md")

        let quickHits = try session.quickSwitch("bslt")
        XCTAssertEqual(quickHits.first?.path, "Notes/Geology/Basalt.md")

        let commands = try session.commands("")
        XCTAssertEqual(commands.first?.id, "markdown:toggle-preview")
        XCTAssertTrue(commands.first?.pinned ?? false)
        XCTAssertFalse(commands.contains { $0.id == "graph:open" })

        try session.createNote(at: "Notes/Andesite.md", content: "# Andesite\n\nIntermediate lava.\n")
        let createdHits = try session.quickSwitch("andes")
        XCTAssertEqual(createdHits.first?.path, "Notes/Andesite.md")
    }

    func testSettingsUpdatePreservesKeysAndBuildsThemeCssThroughRustFFI() throws {
        let root = try makeTempVault()
        defer { try? FileManager.default.removeItem(at: root) }

        let appearanceURL = root.appendingPathComponent(".obsidian/appearance.json")
        try """
        {"theme":"obsidian","unknownKey":"keep"}
        """.write(to: appearanceURL, atomically: true, encoding: .utf8)

        let session = try ScoriaVaultSession(rootPath: root.path)
        let initial = try session.settings()
        XCTAssertEqual(initial.theme, "obsidian")

        let updated = try session.updateSettings(
            SettingsPatch(
                theme: "moonstone",
                accentColor: "#ca2b27",
                baseFontSize: 19,
                showInlineTitle: false,
                propertiesInDocument: "source"
            )
        )
        XCTAssertEqual(updated.theme, "moonstone")
        XCTAssertEqual(updated.accentColor, "#ca2b27")
        XCTAssertEqual(updated.baseFontSize, 19)
        XCTAssertFalse(updated.showInlineTitle)
        XCTAssertEqual(updated.propertiesInDocument, "source")

        let rawAppearance = try String(contentsOf: appearanceURL, encoding: .utf8)
        XCTAssertTrue(rawAppearance.contains("unknownKey"))

        let css = try session.themeCss()
        XCTAssertTrue(css.contains("--interactive-accent: #ca2b27;"))
        XCTAssertTrue(css.contains("--font-text-size: 19px;"))

        let note = try session.readNote(at: "Index.md")
        let info = try session.info()
        let wrapped = MarkdownDocumentHTML.wrap(
            note: note,
            info: info,
            settings: updated,
            themeCss: css,
            assetScheme: "scoria-vault"
        )
        XCTAssertFalse(wrapped.contains("<div class=\"inline-title\">"))
        XCTAssertTrue(wrapped.contains("frontmatter-source"))
        XCTAssertTrue(wrapped.contains("theme-light"))
    }

    func testMissingVaultSurfacesRustErrorMessage() {
        let missing = FileManager.default.temporaryDirectory
            .appendingPathComponent("scoria-missing-\(UUID().uuidString)")
        XCTAssertThrowsError(try ScoriaVaultSession(rootPath: missing.path)) { error in
            XCTAssertFalse(error.localizedDescription.isEmpty)
        }
    }

    @MainActor
    func testVaultNameSanitizationAndLanguagePersistence() {
        XCTAssertEqual(VaultStore.sanitizeVaultName("  Field Notes  "), "Field Notes")
        XCTAssertNil(VaultStore.sanitizeVaultName("   "))
        XCTAssertNil(VaultStore.sanitizeVaultName(".."))
        XCTAssertNil(VaultStore.sanitizeVaultName("bad/name"))
        XCTAssertNil(VaultStore.sanitizeVaultName("bad\\name"))

        let suite = "cc.scoria.test.\(UUID().uuidString)"
        let defaults = UserDefaults(suiteName: suite)!
        defer { defaults.removePersistentDomain(forName: suite) }

        let store = VaultStore(defaults: defaults)
        XCTAssertEqual(store.selectedLanguage, .en)
        store.setLanguage(.ja)
        XCTAssertEqual(store.selectedLanguage, .ja)

        let reloaded = VaultStore(defaults: defaults)
        XCTAssertEqual(reloaded.selectedLanguage, .ja)
        XCTAssertEqual(VaultLocationSource.allCases, [.onThisDevice, .githubRepo, .other])
    }
}
