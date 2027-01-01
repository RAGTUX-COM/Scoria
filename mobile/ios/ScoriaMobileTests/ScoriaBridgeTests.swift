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
        XCTAssertFalse(wrapped.contains("<div class=\"inline-title\">Index</div>"))

        let insetWrapped = MarkdownDocumentHTML.wrap(
            note: basaltNote,
            info: info,
            assetScheme: "scoria-vault",
            topSafeInset: 59,
            bottomSafeInset: 34
        )
        XCTAssertTrue(insetWrapped.contains("max(117px,"))
        XCTAssertTrue(insetWrapped.contains("max(122px,"))
        XCTAssertTrue(insetWrapped.contains("scoria-nav://edit?hint="))

        let caretInHeading = VaultStore.resolvedCaretUTF16(
            in: "# Welcome\n\nHello Scoria\n",
            hint: "Welcome",
            fallbackOffset: 0,
            placeAtEnd: true
        )
        XCTAssertEqual(caretInHeading, 9)

        let caretAtEnd = VaultStore.resolvedCaretUTF16(
            in: "# Welcome\n\nHello Scoria\n",
            hint: nil,
            fallbackOffset: 0,
            placeAtEnd: true
        )
        XCTAssertEqual(caretAtEnd, 24)

        let doc = "# Welcome\n\n*italic* and $x+y$\n\n$$\na^2 + b^2\n$$\n"
        // Caret on line 2 (*italic* and $x+y$): `# ` on line 1 is hidden, line 2 delimiters visible, $$ block hidden.
        let line2Plan = LivePreviewFormatter.buildPlan(text: doc, selectionStart: 12, selectionEnd: 12)
        XCTAssertTrue(line2Plan.styles.contains(where: { $0.range == NSRange(location: 0, length: 2) && $0.kind == .syntaxHidden }))
        XCTAssertTrue(line2Plan.styles.contains(where: { $0.range == NSRange(location: 11, length: 1) && $0.kind == .syntaxVisible }))
        XCTAssertTrue(line2Plan.styles.contains(where: { $0.range == NSRange(location: 31, length: 2) && $0.kind == .syntaxHidden }))

        // Caret inside heading line 1: `# ` reveals; caret inside $$ formula block: both `$$` fences reveal.
        let headingActive = LivePreviewFormatter.buildPlan(text: doc, selectionStart: 4, selectionEnd: 4)
        XCTAssertTrue(headingActive.styles.contains(where: { $0.range == NSRange(location: 0, length: 2) && $0.kind == .syntaxVisible }))

        let mathActive = LivePreviewFormatter.buildPlan(text: doc, selectionStart: 36, selectionEnd: 36)
        XCTAssertTrue(mathActive.styles.contains(where: { $0.range == NSRange(location: 31, length: 2) && $0.kind == .syntaxVisible }))
        XCTAssertTrue(mathActive.styles.contains(where: { $0.range == NSRange(location: 44, length: 2) && $0.kind == .syntaxVisible }))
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

        try "{}".write(
            to: root.appendingPathComponent(".obsidian/command-palette.json"),
            atomically: true,
            encoding: .utf8
        )
        let unpinnedSession = try ScoriaVaultSession(rootPath: root.path)
        let unpinnedCommands = try unpinnedSession.commands("")
        XCTAssertEqual(unpinnedCommands.first?.name, "Add alias")
        XCTAssertGreaterThan(unpinnedCommands.count, 80)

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

        let store = VaultStore(defaults: defaults, inAppVaultsRoot: nil, autoOpenLastVault: false)
        XCTAssertEqual(store.selectedLanguage, .en)
        store.setLanguage(.ja)
        XCTAssertEqual(store.selectedLanguage, .ja)

        let reloaded = VaultStore(defaults: defaults, inAppVaultsRoot: nil, autoOpenLastVault: false)
        XCTAssertEqual(reloaded.selectedLanguage, .ja)
        XCTAssertEqual(VaultLocationSource.allCases, [.onThisDevice, .githubRepo, .other])
    }

    @MainActor
    func testAutoRestoresLastUsedOrMostRecentInAppVault() async throws {
        let suite = "cc.scoria.test.startup.\(UUID().uuidString)"
        let defaults = UserDefaults(suiteName: suite)!
        let root = FileManager.default.temporaryDirectory
            .appendingPathComponent("scoria-inapp-vaults-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        defer {
            defaults.removePersistentDomain(forName: suite)
            try? FileManager.default.removeItem(at: root)
        }

        let first = root.appendingPathComponent("Alpha", isDirectory: true)
        let firstConfig = first.appendingPathComponent(".obsidian", isDirectory: true)
        try FileManager.default.createDirectory(at: firstConfig, withIntermediateDirectories: true)
        try FileManager.default.setAttributes(
            [.modificationDate: Date(timeIntervalSince1970: 1_000)],
            ofItemAtPath: firstConfig.path
        )

        let second = root.appendingPathComponent("Beta", isDirectory: true)
        let secondConfig = second.appendingPathComponent(".obsidian", isDirectory: true)
        try FileManager.default.createDirectory(at: secondConfig, withIntermediateDirectories: true)
        try FileManager.default.setAttributes(
            [.modificationDate: Date(timeIntervalSince1970: 2_000)],
            ofItemAtPath: secondConfig.path
        )

        // Without saved defaults, picks most recently created/modified in-app vault ("Beta").
        let freshStore = VaultStore(defaults: defaults, inAppVaultsRoot: root, autoOpenLastVault: false)
        XCTAssertEqual(freshStore.preferredStartupVaultURL()?.standardizedFileURL, second.standardizedFileURL)
        XCTAssertEqual(freshStore.recentVaultName, "Beta")

        // When user switches to "Alpha", last-used tracking opens "Alpha" on next launch.
        freshStore.openVault(at: first, saveBookmark: true)
        for _ in 0..<50 where freshStore.sessionInfo == nil || freshStore.isLoading {
            try await Task.sleep(nanoseconds: 20_000_000)
        }
        XCTAssertEqual(freshStore.sessionInfo?.name, "Alpha")

        let reopenedStore = VaultStore(defaults: defaults, inAppVaultsRoot: root, autoOpenLastVault: true)
        XCTAssertEqual(reopenedStore.preferredStartupVaultURL()?.standardizedFileURL, first.standardizedFileURL)
        for _ in 0..<50 where reopenedStore.sessionInfo == nil || reopenedStore.isLoading {
            try await Task.sleep(nanoseconds: 20_000_000)
        }
        XCTAssertEqual(reopenedStore.sessionInfo?.name, "Alpha")
    }

    @MainActor
    func testSidebarDrawerTabsOrderAndBookmarksPropertiesTagsBridge() throws {
        XCTAssertEqual(
            DrawerTab.allCases,
            [.bookmarks, .allProperties, .tags, .search, .files]
        )
        XCTAssertEqual(
            DrawerTab.allCases.map(\.rawValue),
            ["Bookmarks", "All properties", "Tags", "Search", "Files"]
        )

        let defaults = UserDefaults(suiteName: "cc.scoria.test.drawer.\(UUID().uuidString)")!
        let store = VaultStore(defaults: defaults, inAppVaultsRoot: nil, autoOpenLastVault: false)
        XCTAssertEqual(store.drawerTab, .files)

        let root = try makeTempVault()
        defer { try? FileManager.default.removeItem(at: root) }

        let session = try ScoriaVaultSession(rootPath: root.path)
        XCTAssertTrue(try session.listBookmarks().isEmpty)

        let added = try session.toggleFileBookmark(at: "Index.md")
        XCTAssertEqual(added.count, 1)
        XCTAssertEqual(added.first?.kind, "file")
        XCTAssertEqual(added.first?.path, "Index.md")

        let props = try session.listAllProperties()
        XCTAssertEqual(Set(props.map(\.name)), ["title", "tags"])

        let tags = try session.listTags()
        XCTAssertEqual(tags.first?.name, "geology")
        XCTAssertEqual(tags.first?.count, 1)

        try session.createFolder(at: "Archive/2027")
        let refreshedListing = try session.listFiles()
        XCTAssertTrue(refreshedListing.folders.contains("Archive/2027"))

        let duplicated = try session.duplicateFile(at: "Notes/Geology/Basalt.md")
        XCTAssertEqual(duplicated, "Notes/Geology/Basalt 1.md")

        let moved = try session.renameFile(from: duplicated, to: "Archive/2027/Renamed.md")
        XCTAssertEqual(moved, "Archive/2027/Renamed.md")

        try session.mergeNotes(source: moved, into: "Index.md")
        XCTAssertThrowsError(try session.readNote(at: moved))
        let merged = try session.readNote(at: "Index.md")
        XCTAssertTrue(merged.content.contains("Volcanic rock."))

        try session.createNote(at: "Temp.md", content: "# Temp\n")
        try session.trashFile(at: "Temp.md")
        XCTAssertThrowsError(try session.readNote(at: "Temp.md"))
    }
}
