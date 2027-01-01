import Foundation
import SwiftUI

/// Hierarchical folder or file node derived from `VaultListing`.
enum VaultTreeNode: Identifiable, Hashable {
    case folder(VaultFolderNode)
    case file(FileEntry)

    var id: String {
        switch self {
        case let .folder(folder):
            return "folder:\(folder.path)"
        case let .file(entry):
            return "file:\(entry.path)"
        }
    }
}

struct VaultFolderNode: Identifiable, Hashable {
    let path: String
    let name: String
    let children: [VaultTreeNode]
    let totalFiles: Int

    var id: String { path }
}

enum VaultTreeBuilder {
    private final class MutableFolder {
        let path: String
        let name: String
        var subfolderOrder: [String] = []
        var subfolders: [String: MutableFolder] = [:]
        var files: [FileEntry] = []

        init(path: String, name: String) {
            self.path = path
            self.name = name
        }

        func freeze() -> VaultFolderNode {
            let childFolders = subfolderOrder.compactMap { subfolders[$0]?.freeze() }
            let fileCount = files.count + childFolders.reduce(0) { $0 + $1.totalFiles }
            let children = childFolders.map(VaultTreeNode.folder) + files.map(VaultTreeNode.file)
            return VaultFolderNode(path: path, name: name, children: children, totalFiles: fileCount)
        }
    }

    static func build(from listing: VaultListing) -> [VaultTreeNode] {
        let root = MutableFolder(path: "", name: "")

        func ensureFolder(_ path: String) -> MutableFolder {
            let trimmed = path.trimmingCharacters(in: CharacterSet(charactersIn: "/"))
            guard !trimmed.isEmpty else { return root }

            var current = root
            var accumulated = ""
            for component in trimmed.split(separator: "/").map(String.init) {
                accumulated = accumulated.isEmpty ? component : "\(accumulated)/\(component)"
                if let existing = current.subfolders[accumulated] {
                    current = existing
                } else {
                    let child = MutableFolder(path: accumulated, name: component)
                    current.subfolderOrder.append(accumulated)
                    current.subfolders[accumulated] = child
                    current = child
                }
            }
            return current
        }

        for folder in listing.folders {
            _ = ensureFolder(folder)
        }

        for entry in listing.files {
            let folder = ensureFolder(entry.parentFolder)
            folder.files.append(entry)
        }

        return root.freeze().children
    }
}

/// Manages the active read-only `ScoriaVaultSession`, security-scoped bookmark
/// persistence, and tree/search state for the iOS shell.
@MainActor
final class VaultStore: ObservableObject {
    @Published private(set) var sessionInfo: VaultInfo?
    @Published private(set) var listing: VaultListing?
    @Published private(set) var treeNodes: [VaultTreeNode] = []
    @Published private(set) var recentVaultName: String?
    @Published private(set) var isLoading = false
    @Published var errorMessage: String?
    @Published var searchText = ""
    @Published var selectedFile: FileEntry?

    private var activeURL: URL?
    private var didStartSecurityScope = false

    private enum DefaultsKey {
        static let bookmarkData = "scoria.mobile.lastVaultBookmark"
        static let vaultName = "scoria.mobile.lastVaultName"
    }

    private let defaults: UserDefaults

    init(defaults: UserDefaults = .standard) {
        self.defaults = defaults
        if defaults.data(forKey: DefaultsKey.bookmarkData) != nil {
            self.recentVaultName = defaults.string(forKey: DefaultsKey.vaultName)
        }
    }

    deinit {
        if didStartSecurityScope, let url = activeURL {
            url.stopAccessingSecurityScopedResource()
        }
    }

    var filteredFiles: [FileEntry] {
        guard let files = listing?.files else { return [] }
        let query = searchText.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !query.isEmpty else { return files }
        return files.filter { $0.path.localizedCaseInsensitiveContains(query) }
    }

    var filteredFolders: [String] {
        guard let folders = listing?.folders else { return [] }
        let query = searchText.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !query.isEmpty else { return folders }
        return folders.filter { $0.localizedCaseInsensitiveContains(query) }
    }

    func openPickedFolder(_ url: URL) {
        openVault(at: url, saveBookmark: true)
    }

    func reopenLastVault() {
        guard let data = defaults.data(forKey: DefaultsKey.bookmarkData) else {
            errorMessage = "No saved vault bookmark found."
            return
        }

        do {
            var isStale = false
            let url = try URL(
                resolvingBookmarkData: data,
                options: [],
                relativeTo: nil,
                bookmarkDataIsStale: &isStale
            )
            openVault(at: url, saveBookmark: true)
        } catch {
            defaults.removeObject(forKey: DefaultsKey.bookmarkData)
            defaults.removeObject(forKey: DefaultsKey.vaultName)
            recentVaultName = nil
            errorMessage = "Could not reopen the previous vault: \(error.localizedDescription)"
        }
    }

    func refresh() {
        guard let activeURL else { return }
        openVault(at: activeURL, saveBookmark: false)
    }

    func closeVault() {
        releaseSecurityScope()
        sessionInfo = nil
        listing = nil
        treeNodes = []
        searchText = ""
        selectedFile = nil
        errorMessage = nil
    }

    func openVault(at url: URL, saveBookmark: Bool) {
        isLoading = true
        errorMessage = nil

        let switchingURL = activeURL?.standardizedFileURL != url.standardizedFileURL
        if switchingURL {
            releaseSecurityScope()
            didStartSecurityScope = url.startAccessingSecurityScopedResource()
            activeURL = url
        }

        let path = url.path
        Task {
            do {
                let result = try await Task.detached(priority: .userInitiated) {
                    let session = try ScoriaVaultSession(rootPath: path)
                    let info = try session.info()
                    let listing = try session.listFiles()
                    let tree = VaultTreeBuilder.build(from: listing)
                    return (info, listing, tree)
                }.value

                self.sessionInfo = result.0
                self.listing = result.1
                self.treeNodes = result.2
                self.recentVaultName = result.0.name
                self.isLoading = false

                if saveBookmark {
                    self.persistBookmark(for: url, vaultName: result.0.name)
                }
            } catch {
                if switchingURL {
                    self.releaseSecurityScope()
                }
                self.isLoading = false
                self.errorMessage = error.localizedDescription
            }
        }
    }

    private func persistBookmark(for url: URL, vaultName: String) {
        defaults.set(vaultName, forKey: DefaultsKey.vaultName)
        if let data = try? url.bookmarkData(
            options: [],
            includingResourceValuesForKeys: nil,
            relativeTo: nil
        ) {
            defaults.set(data, forKey: DefaultsKey.bookmarkData)
        }
    }

    private func releaseSecurityScope() {
        if didStartSecurityScope, let url = activeURL {
            url.stopAccessingSecurityScopedResource()
        }
        didStartSecurityScope = false
        activeURL = nil
    }
}
