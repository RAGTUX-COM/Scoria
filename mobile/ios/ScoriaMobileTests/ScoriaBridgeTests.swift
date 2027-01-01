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
        try "# Index\n\nSee [[Basalt]].\n".write(
            to: root.appendingPathComponent("Index.md"),
            atomically: true,
            encoding: .utf8
        )
        try "# Basalt\n\nVolcanic rock.\n".write(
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

    func testOpensVaultAndBuildsTreeThroughRustFFI() throws {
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
        XCTAssertEqual(tree.count, 3) // Notes folder, Index.md, Map.canvas
        guard case let .folder(notesFolder) = tree.first else {
            XCTFail("Expected Notes folder first")
            return
        }
        XCTAssertEqual(notesFolder.name, "Notes")
        XCTAssertEqual(notesFolder.totalFiles, 1)
    }

    func testMissingVaultSurfacesRustErrorMessage() {
        let missing = FileManager.default.temporaryDirectory
            .appendingPathComponent("scoria-missing-\(UUID().uuidString)")
        XCTAssertThrowsError(try ScoriaVaultSession(rootPath: missing.path)) { error in
            XCTAssertFalse(error.localizedDescription.isEmpty)
        }
    }
}
