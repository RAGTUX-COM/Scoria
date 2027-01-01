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

    func testMissingVaultSurfacesRustErrorMessage() {
        let missing = FileManager.default.temporaryDirectory
            .appendingPathComponent("scoria-missing-\(UUID().uuidString)")
        XCTAssertThrowsError(try ScoriaVaultSession(rootPath: missing.path)) { error in
            XCTAssertFalse(error.localizedDescription.isEmpty)
        }
    }
}
