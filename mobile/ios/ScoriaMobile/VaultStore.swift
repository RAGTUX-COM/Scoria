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

struct NoteTab: Identifiable, Equatable {
    let id: UUID
    var history: [String]
    var historyIndex: Int

    init(id: UUID = UUID(), initialPath: String) {
        self.id = id
        self.history = [initialPath]
        self.historyIndex = 0
    }

    var currentPath: String {
        history[historyIndex]
    }

    var title: String {
        MarkdownDocumentHTML.displayTitle(for: currentPath)
    }

    var canGoBack: Bool {
        historyIndex > 0
    }

    var canGoForward: Bool {
        historyIndex + 1 < history.count
    }

    mutating func navigate(to path: String) {
        if currentPath.caseInsensitiveCompare(path) == .orderedSame {
            return
        }
        if historyIndex + 1 < history.count {
            history.removeSubrange((historyIndex + 1)..<history.count)
        }
        history.append(path)
        historyIndex = history.count - 1
    }

    mutating func goBack() -> String? {
        guard canGoBack else { return nil }
        historyIndex -= 1
        return currentPath
    }

    mutating func goForward() -> String? {
        guard canGoForward else { return nil }
        historyIndex += 1
        return currentPath
    }
}

private actor VaultSessionWorker {
    private var session: ScoriaVaultSession?

    func openVault(at path: String) throws -> (VaultInfo, VaultListing, [VaultTreeNode], NoteView?) {
        let newSession = try ScoriaVaultSession(rootPath: path)
        let info = try newSession.info()
        let listing = try newSession.listFiles()
        let tree = VaultTreeBuilder.build(from: listing)
        let initialNote: NoteView?
        if let entryPath = Self.defaultEntryNotePath(from: listing) {
            initialNote = try? newSession.readNote(at: entryPath)
        } else {
            initialNote = nil
        }
        self.session = newSession
        return (info, listing, tree, initialNote)
    }

    func readNote(at path: String) throws -> NoteView {
        guard let session else {
            throw ScoriaBridgeError.ffiError("No vault is currently open.")
        }
        return try session.readNote(at: path)
    }

    func resolveLink(_ linktext: String, from sourcePath: String) -> String? {
        session?.resolveLink(linktext, from: sourcePath)
    }

    func openEditor(at path: String) throws -> EditorState {
        guard let session else {
            throw ScoriaBridgeError.ffiError("No vault is currently open.")
        }
        return try session.openEditor(at: path)
    }

    func syncEditor(text: String, selStart: Int, selEnd: Int) throws -> EditorState {
        guard let session else {
            throw ScoriaBridgeError.ffiError("No vault is currently open.")
        }
        return try session.syncEditor(text: text, selStartUtf16: selStart, selEndUtf16: selEnd)
    }

    func editorAction(_ action: String, selStart: Int, selEnd: Int) throws -> EditorState {
        guard let session else {
            throw ScoriaBridgeError.ffiError("No vault is currently open.")
        }
        return try session.editorAction(action, selStartUtf16: selStart, selEndUtf16: selEnd)
    }

    func saveEditor() throws -> NoteView {
        guard let session else {
            throw ScoriaBridgeError.ffiError("No vault is currently open.")
        }
        return try session.saveEditor()
    }

    func closeEditor() {
        session?.closeEditor()
    }

    func close() {
        session = nil
    }

    private static func defaultEntryNotePath(from listing: VaultListing) -> String? {
        let markdownFiles = listing.files.filter { $0.kind == "markdown" }
        let preferredNames = ["Home.md", "Index.md", "README.md"]
        for preferred in preferredNames {
            if let match = markdownFiles.first(where: { $0.path.caseInsensitiveCompare(preferred) == .orderedSame }) {
                return match.path
            }
        }
        return markdownFiles.first?.path
    }
}

/// Manages the active `ScoriaVaultSession`, security-scoped bookmarks,
/// tab/navigation state, Markdown reading view, and `scoria-text` editor.
@MainActor
final class VaultStore: ObservableObject {
    @Published private(set) var sessionInfo: VaultInfo?
    @Published private(set) var listing: VaultListing?
    @Published private(set) var treeNodes: [VaultTreeNode] = []
    @Published private(set) var tabs: [NoteTab] = []
    @Published private(set) var activeTabID: UUID?
    @Published private(set) var activeNote: NoteView?
    @Published private(set) var isEditing = false
    @Published private(set) var editorState: EditorState?
    @Published private(set) var editorSelectionStartUTF16 = 0
    @Published private(set) var editorSelectionEndUTF16 = 0
    @Published private(set) var editorProgrammaticVersion = 0
    @Published private(set) var recentVaultName: String?
    @Published private(set) var isLoading = false
    @Published var errorMessage: String?
    @Published var searchText = ""
    @Published var selectedFile: FileEntry?
    @Published var pendingHeadingScroll: String?
    @Published var isDrawerOpen = false

    private let worker = VaultSessionWorker()
    private(set) var activeURL: URL?
    private var didStartSecurityScope = false
    private var latestSyncToken = 0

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

    var activeTab: NoteTab? {
        guard let activeTabID else { return nil }
        return tabs.first(where: { $0.id == activeTabID })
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
        tabs = []
        activeTabID = nil
        activeNote = nil
        isEditing = false
        editorState = nil
        searchText = ""
        selectedFile = nil
        pendingHeadingScroll = nil
        isDrawerOpen = false
        errorMessage = nil
        Task {
            await worker.close()
        }
    }

    func toggleEditMode() {
        if isEditing {
            saveAndExitEditMode()
        } else {
            enterEditMode()
        }
    }

    func enterEditMode() {
        guard let path = activeNote?.path else { return }
        errorMessage = nil
        Task {
            do {
                let state = try await worker.openEditor(at: path)
                self.editorState = state
                self.editorSelectionStartUTF16 = state.selStartUtf16
                self.editorSelectionEndUTF16 = state.selEndUtf16
                self.editorProgrammaticVersion += 1
                self.isEditing = true
            } catch {
                self.errorMessage = error.localizedDescription
            }
        }
    }

    func saveCurrentEdit() {
        guard isEditing else { return }
        errorMessage = nil
        Task {
            do {
                let savedNote = try await worker.saveEditor()
                self.activeNote = savedNote
                if var current = self.editorState {
                    current.dirty = false
                    self.editorState = current
                }
            } catch {
                self.errorMessage = error.localizedDescription
            }
        }
    }

    func saveAndExitEditMode() {
        guard isEditing else { return }
        errorMessage = nil
        Task {
            do {
                let savedNote = try await worker.saveEditor()
                await worker.closeEditor()
                self.activeNote = savedNote
                self.isEditing = false
                self.editorState = nil
            } catch {
                self.errorMessage = error.localizedDescription
            }
        }
    }

    func syncEditorInput(text: String, selStart: Int, selEnd: Int) {
        editorSelectionStartUTF16 = selStart
        editorSelectionEndUTF16 = selEnd
        latestSyncToken += 1
        let token = latestSyncToken
        Task {
            do {
                let synced = try await worker.syncEditor(text: text, selStart: selStart, selEnd: selEnd)
                if self.latestSyncToken == token {
                    self.editorState = synced
                }
            } catch {
                self.errorMessage = error.localizedDescription
            }
        }
    }

    func runEditorAction(_ actionID: String) {
        guard isEditing else { return }
        errorMessage = nil
        let selStart = editorSelectionStartUTF16
        let selEnd = editorSelectionEndUTF16
        Task {
            do {
                let updated = try await worker.editorAction(actionID, selStart: selStart, selEnd: selEnd)
                self.editorState = updated
                self.editorSelectionStartUTF16 = updated.selStartUtf16
                self.editorSelectionEndUTF16 = updated.selEndUtf16
                self.editorProgrammaticVersion += 1
            } catch {
                self.errorMessage = error.localizedDescription
            }
        }
    }

    func openFileEntry(_ entry: FileEntry, inNewTab: Bool = false) {
        if entry.kind == "markdown" {
            openNote(at: entry.path, inNewTab: inNewTab, heading: nil)
            isDrawerOpen = false
        } else {
            selectedFile = entry
        }
    }

    func openNote(at path: String, inNewTab: Bool = false, heading: String? = nil) {
        errorMessage = nil
        Task {
            do {
                if self.isEditing {
                    _ = try await worker.saveEditor()
                    await worker.closeEditor()
                    self.isEditing = false
                    self.editorState = nil
                }
                let note = try await worker.readNote(at: path)
                if !inNewTab, let activeTabID, let index = tabs.firstIndex(where: { $0.id == activeTabID }) {
                    tabs[index].navigate(to: note.path)
                } else {
                    let tab = NoteTab(initialPath: note.path)
                    tabs.append(tab)
                    activeTabID = tab.id
                }
                activeNote = note
                pendingHeadingScroll = heading
            } catch {
                errorMessage = error.localizedDescription
            }
        }
    }

    func openInternalLink(_ linktext: String) {
        guard let sourcePath = activeNote?.path else { return }
        let parts = linktext.split(separator: "#", maxSplits: 1).map(String.init)
        let targetNote = parts.first ?? linktext
        let heading = parts.count > 1 ? parts[1] : nil

        if targetNote.isEmpty, let heading {
            pendingHeadingScroll = heading
            return
        }

        Task {
            guard let resolved = await worker.resolveLink(linktext, from: sourcePath) else {
                errorMessage = "\"\(targetNote)\" does not exist in this vault yet."
                return
            }
            if let fileEntry = listing?.files.first(where: { $0.path.caseInsensitiveCompare(resolved) == .orderedSame }),
               fileEntry.kind != "markdown" {
                selectedFile = fileEntry
                return
            }
            openNote(at: resolved, inNewTab: false, heading: heading)
        }
    }

    func switchToTab(_ id: UUID) {
        guard let tab = tabs.first(where: { $0.id == id }) else { return }
        activeTabID = tab.id
        loadNoteForActiveTab(tab.currentPath)
    }

    func closeTab(_ id: UUID) {
        guard let idx = tabs.firstIndex(where: { $0.id == id }) else { return }
        tabs.remove(at: idx)
        if tabs.isEmpty {
            activeTabID = nil
            activeNote = nil
            isEditing = false
            editorState = nil
            return
        }
        if activeTabID == id {
            let nextIdx = min(idx, tabs.count - 1)
            let nextTab = tabs[nextIdx]
            activeTabID = nextTab.id
            loadNoteForActiveTab(nextTab.currentPath)
        }
    }

    func goBack() {
        guard let activeTabID, let index = tabs.firstIndex(where: { $0.id == activeTabID }),
              let target = tabs[index].goBack() else {
            return
        }
        loadNoteForActiveTab(target)
    }

    func goForward() {
        guard let activeTabID, let index = tabs.firstIndex(where: { $0.id == activeTabID }),
              let target = tabs[index].goForward() else {
            return
        }
        loadNoteForActiveTab(target)
    }

    private func loadNoteForActiveTab(_ path: String) {
        Task {
            do {
                if self.isEditing {
                    _ = try await worker.saveEditor()
                    await worker.closeEditor()
                    self.isEditing = false
                    self.editorState = nil
                }
                let note = try await worker.readNote(at: path)
                activeNote = note
            } catch {
                errorMessage = error.localizedDescription
            }
        }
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
                if self.isEditing {
                    _ = try? await worker.saveEditor()
                    await worker.closeEditor()
                    self.isEditing = false
                    self.editorState = nil
                }
                let (info, listing, tree, initialNote) = try await worker.openVault(at: path)
                self.sessionInfo = info
                self.listing = listing
                self.treeNodes = tree
                self.recentVaultName = info.name
                self.isLoading = false

                if switchingURL || self.tabs.isEmpty {
                    if let initialNote {
                        let tab = NoteTab(initialPath: initialNote.path)
                        self.tabs = [tab]
                        self.activeTabID = tab.id
                        self.activeNote = initialNote
                        self.isDrawerOpen = false
                    } else {
                        self.tabs = []
                        self.activeTabID = nil
                        self.activeNote = nil
                        self.isDrawerOpen = true
                    }
                } else if let currentPath = self.activeNote?.path {
                    self.loadNoteForActiveTab(currentPath)
                }

                if saveBookmark {
                    self.persistBookmark(for: url, vaultName: info.name)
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
