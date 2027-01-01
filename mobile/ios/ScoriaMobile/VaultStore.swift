import Foundation
import SwiftUI

enum AppLanguage: String, CaseIterable, Identifiable {
    case en
    case es
    case fr
    case de
    case it
    case pt
    case ja
    case ko
    case zhHans = "zh-Hans"
    case zhHant = "zh-Hant"
    case ar

    var id: String { rawValue }

    var displayName: String {
        switch self {
        case .en: return "English"
        case .es: return "Español"
        case .fr: return "Français"
        case .de: return "Deutsch"
        case .it: return "Italiano"
        case .pt: return "Português"
        case .ja: return "日本語"
        case .ko: return "한국어"
        case .zhHans: return "中文 (简体)"
        case .zhHant: return "中文 (繁體)"
        case .ar: return "العربية"
        }
    }
}

enum VaultLocationSource: String, CaseIterable, Identifiable {
    case onThisDevice
    case githubRepo
    case other

    var id: String { rawValue }
}

enum DrawerTab: String, CaseIterable, Identifiable {
    case files = "Files"
    case search = "Search"

    var id: String { rawValue }
}

enum InspectorPanel: String, CaseIterable, Identifiable {
    case outline = "Outline"
    case backlinks = "Backlinks"
    case links = "Links"
    case info = "Info"

    var id: String { rawValue }
}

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

    func openVault(at path: String) throws -> (VaultInfo, VaultListing, [VaultTreeNode], NoteView?, MobileSettings, String) {
        let newSession = try ScoriaVaultSession(rootPath: path)
        let info = try newSession.info()
        let listing = try newSession.listFiles()
        let tree = VaultTreeBuilder.build(from: listing)
        let settings = try newSession.settings()
        let themeCss = try newSession.themeCss()
        let initialNote: NoteView?
        if let entryPath = Self.defaultEntryNotePath(from: listing) {
            initialNote = try? newSession.readNote(at: entryPath)
        } else {
            initialNote = nil
        }
        self.session = newSession
        return (info, listing, tree, initialNote, settings, themeCss)
    }

    func updateSettings(_ patch: SettingsPatch) throws -> (VaultInfo, MobileSettings, String, String?) {
        guard let session else {
            throw ScoriaBridgeError.ffiError("No vault is currently open.")
        }
        let updated = try session.updateSettings(patch)
        let info = try session.info()
        let css = try session.themeCss()
        return (info, updated, css, nil)
    }

    func listingSnapshot() throws -> (VaultInfo, VaultListing, [VaultTreeNode]) {
        guard let session else {
            throw ScoriaBridgeError.ffiError("No vault is currently open.")
        }
        let info = try session.info()
        let listing = try session.listFiles()
        let tree = VaultTreeBuilder.build(from: listing)
        return (info, listing, tree)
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

    func search(_ query: String) throws -> [SearchHit] {
        guard let session else { return [] }
        return try session.search(query, maxResults: 50)
    }

    func quickSwitch(_ query: String) throws -> [QuickSwitchHit] {
        guard let session else { return [] }
        return try session.quickSwitch(query, maxResults: 50)
    }

    func commands(_ query: String) throws -> [CommandItem] {
        guard let session else { return [] }
        return try session.commands(query, maxResults: 80)
    }

    func createNote(at path: String, content: String) throws -> (VaultInfo, VaultListing, [VaultTreeNode], NoteView) {
        guard let session else {
            throw ScoriaBridgeError.ffiError("No vault is currently open.")
        }
        try session.createNote(at: path, content: content)
        let info = try session.info()
        let listing = try session.listFiles()
        let tree = VaultTreeBuilder.build(from: listing)
        let note = try session.readNote(at: path)
        return (info, listing, tree, note)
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
/// tab/navigation state, Markdown reading view, `scoria-text` editor,
/// search, quick switcher, command palette, and side views.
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
    @Published var drawerTab: DrawerTab = .files
    @Published var isRightDrawerOpen = false
    @Published var inspectorPanel: InspectorPanel = .outline

    @Published var vaultSearchQuery = ""
    @Published private(set) var vaultSearchHits: [SearchHit] = []
    @Published var vaultSearchError: String?

    @Published var showingQuickSwitcher = false
    @Published var quickSwitchQuery = ""
    @Published private(set) var quickSwitchHits: [QuickSwitchHit] = []

    @Published var showingCommandPalette = false
    @Published var commandQuery = ""
    @Published private(set) var commandItems: [CommandItem] = []

    @Published var showingNewNotePrompt = false
    @Published var showingSettings = false
    @Published var selectedLanguage: AppLanguage
    @Published private(set) var settings: MobileSettings?
    @Published private(set) var themeCss = ""

    private let worker = VaultSessionWorker()
    private(set) var activeURL: URL?
    private var didStartSecurityScope = false
    private var latestSyncToken = 0

    private enum DefaultsKey {
        static let bookmarkData = "scoria.mobile.lastVaultBookmark"
        static let vaultName = "scoria.mobile.lastVaultName"
        static let appLanguage = "scoria.mobile.appLanguage"
    }

    private let defaults: UserDefaults

    init(defaults: UserDefaults = .standard) {
        self.defaults = defaults
        let savedLanguage = defaults.string(forKey: DefaultsKey.appLanguage).flatMap(AppLanguage.init(rawValue:))
        self.selectedLanguage = savedLanguage ?? .en
        if defaults.data(forKey: DefaultsKey.bookmarkData) != nil {
            self.recentVaultName = defaults.string(forKey: DefaultsKey.vaultName)
        }
    }

    func setLanguage(_ language: AppLanguage) {
        selectedLanguage = language
        defaults.set(language.rawValue, forKey: DefaultsKey.appLanguage)
    }

    static func sanitizeVaultName(_ rawName: String) -> String? {
        let trimmed = rawName.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty,
              trimmed != ".",
              trimmed != "..",
              !trimmed.contains("/"),
              !trimmed.contains("\\"),
              !trimmed.contains(":") else {
            return nil
        }
        return trimmed
    }

    func createInAppVault(rawName: String) {
        guard let vaultName = Self.sanitizeVaultName(rawName) else {
            errorMessage = "Enter a valid vault name without / or \\ characters."
            return
        }
        guard let docsURL = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask).first else {
            errorMessage = "Unable to locate Scoria's on-device vault directory."
            return
        }

        let vaultURL = docsURL.appendingPathComponent(vaultName, isDirectory: true)
        let configURL = vaultURL.appendingPathComponent(".obsidian", isDirectory: true)

        if FileManager.default.fileExists(atPath: vaultURL.path) {
            errorMessage = "A vault named \"\(vaultName)\" already exists in the app."
            return
        }

        do {
            try FileManager.default.createDirectory(at: configURL, withIntermediateDirectories: true)
            openVault(at: vaultURL, saveBookmark: true)
        } catch {
            errorMessage = "Could not create vault: \(error.localizedDescription)"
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

    var resolvedAccentColor: Color {
        settings?.swiftUIAccentColor ?? Color(red: 1.0, green: 0.341, blue: 0.129)
    }

    var resolvedColorScheme: ColorScheme? {
        settings?.preferredSwiftUIColorScheme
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
        vaultSearchQuery = ""
        vaultSearchHits = []
        vaultSearchError = nil
        quickSwitchQuery = ""
        quickSwitchHits = []
        commandQuery = ""
        commandItems = []
        selectedFile = nil
        pendingHeadingScroll = nil
        isDrawerOpen = false
        isRightDrawerOpen = false
        showingSettings = false
        settings = nil
        themeCss = ""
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

    func runVaultSearch(_ query: String) {
        vaultSearchQuery = query
        vaultSearchError = nil
        let trimmed = query.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else {
            vaultSearchHits = []
            return
        }
        Task {
            do {
                let hits = try await worker.search(query)
                if self.vaultSearchQuery == query {
                    self.vaultSearchHits = hits
                }
            } catch {
                if self.vaultSearchQuery == query {
                    self.vaultSearchHits = []
                    self.vaultSearchError = error.localizedDescription
                }
            }
        }
    }

    func openQuickSwitcher() {
        showingQuickSwitcher = true
        runQuickSwitch(quickSwitchQuery)
    }

    func runQuickSwitch(_ query: String) {
        quickSwitchQuery = query
        Task {
            do {
                let hits = try await worker.quickSwitch(query)
                if self.quickSwitchQuery == query {
                    self.quickSwitchHits = hits
                }
            } catch {
                self.errorMessage = error.localizedDescription
            }
        }
    }

    func openCommandPalette() {
        showingCommandPalette = true
        runCommandSearch(commandQuery)
    }

    func runCommandSearch(_ query: String) {
        commandQuery = query
        Task {
            do {
                let cmds = try await worker.commands(query)
                if self.commandQuery == query {
                    self.commandItems = cmds
                }
            } catch {
                self.errorMessage = error.localizedDescription
            }
        }
    }

    func openSearchDrawer(initialQuery: String? = nil) {
        isRightDrawerOpen = false
        drawerTab = .search
        isDrawerOpen = true
        if let initialQuery {
            runVaultSearch(initialQuery)
        }
    }

    func openRightSideView(_ panel: InspectorPanel) {
        isDrawerOpen = false
        inspectorPanel = panel
        isRightDrawerOpen = true
    }

    func createAndOpenNote(rawTitle: String) {
        let trimmed = rawTitle.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        let path = trimmed.hasSuffix(".md") ? trimmed : "\(trimmed).md"
        let title = MarkdownDocumentHTML.displayTitle(for: path)
        let body = "# \(title)\n\n"
        errorMessage = nil

        Task {
            do {
                if self.isEditing {
                    _ = try await worker.saveEditor()
                    await worker.closeEditor()
                }
                let (info, listing, tree, note) = try await worker.createNote(at: path, content: body)
                self.sessionInfo = info
                self.listing = listing
                self.treeNodes = tree
                let tab = NoteTab(initialPath: note.path)
                self.tabs.append(tab)
                self.activeTabID = tab.id
                self.activeNote = note
                self.showingQuickSwitcher = false
                self.showingNewNotePrompt = false
                self.isDrawerOpen = false

                let editor = try await worker.openEditor(at: note.path)
                self.editorState = editor
                self.editorSelectionStartUTF16 = editor.selStartUtf16
                self.editorSelectionEndUTF16 = editor.selEndUtf16
                self.editorProgrammaticVersion += 1
                self.isEditing = true
            } catch {
                self.errorMessage = error.localizedDescription
            }
        }
    }

    func executeCommand(_ cmd: CommandItem) {
        showingCommandPalette = false
        switch cmd.id {
        case "command-palette:open":
            openCommandPalette()
        case "switcher:open":
            openQuickSwitcher()
        case "global-search:open":
            openSearchDrawer()
        case "app:open-settings":
            showingSettings = true
        case "file-explorer:new-file":
            showingNewNotePrompt = true
        case "outline:open":
            openRightSideView(.outline)
        case "backlink:open":
            openRightSideView(.backlinks)
        case "outgoing-links:open":
            openRightSideView(.links)
        case "markdown:toggle-preview":
            toggleEditMode()
        case "editor:save-file":
            saveCurrentEdit()
        case "app:go-back":
            goBack()
        case "app:go-forward":
            goForward()
        case "workspace:new-tab":
            openQuickSwitcher()
        case "workspace:close":
            if let activeTabID {
                closeTab(activeTabID)
            }
        default:
            if let action = Self.editorActionMap[cmd.id] {
                runOrEnterEditAndRunAction(action)
            } else {
                errorMessage = "\"\(cmd.name)\" is not wired on mobile yet."
            }
        }
    }

    private func runOrEnterEditAndRunAction(_ action: String) {
        if isEditing {
            runEditorAction(action)
            return
        }
        guard let path = activeNote?.path else { return }
        Task {
            do {
                let state = try await worker.openEditor(at: path)
                let updated = try await worker.editorAction(
                    action,
                    selStart: state.selStartUtf16,
                    selEnd: state.selEndUtf16
                )
                self.editorState = updated
                self.editorSelectionStartUTF16 = updated.selStartUtf16
                self.editorSelectionEndUTF16 = updated.selEndUtf16
                self.editorProgrammaticVersion += 1
                self.isEditing = true
            } catch {
                self.errorMessage = error.localizedDescription
            }
        }
    }

    private static let editorActionMap: [String: String] = [
        "editor:undo": "undo",
        "editor:redo": "redo",
        "editor:toggle-bold": "bold",
        "editor:toggle-italics": "italic",
        "editor:toggle-strikethrough": "strikethrough",
        "editor:toggle-highlight": "highlight",
        "editor:toggle-code": "code",
        "editor:insert-wikilink": "wikilink",
        "editor:insert-link": "link",
        "editor:insert-embed": "embed",
        "editor:toggle-checklist-status": "checklist",
        "editor:toggle-bullet-list": "bullet",
        "editor:toggle-numbered-list": "ordered",
        "editor:toggle-blockquote": "blockquote",
        "editor:set-heading-1": "heading_1",
        "editor:set-heading-2": "heading_2",
        "editor:set-heading-3": "heading_3",
        "editor:insert-codeblock": "code_block",
        "editor:insert-callout": "callout",
        "editor:insert-horizontal-rule": "hr",
    ]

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
                self.errorMessage = error.localizedDescription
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
                let (info, listing, tree, initialNote, settings, css) = try await worker.openVault(at: path)
                self.sessionInfo = info
                self.listing = listing
                self.treeNodes = tree
                self.settings = settings
                self.themeCss = css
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

    func applySettingsPatch(_ patch: SettingsPatch) {
        errorMessage = nil
        Task {
            do {
                let (info, updated, css, _) = try await worker.updateSettings(patch)
                self.sessionInfo = info
                self.settings = updated
                self.themeCss = css
                if !self.isEditing, let currentPath = self.activeNote?.path {
                    self.activeNote = try await worker.readNote(at: currentPath)
                }
            } catch {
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
