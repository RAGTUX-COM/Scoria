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

enum AppDateFormat: String, CaseIterable, Identifiable {
    case localeDefault = "default"
    case iso = "YYYY-MM-DD"
    case mdy = "MMM D, YYYY"
    case dmy = "DD/MM/YYYY"
    case usNumeric = "MM/DD/YYYY"

    var id: String { rawValue }

    var displayName: String {
        switch self {
        case .localeDefault: return "Default (based on locale)"
        case .iso: return "YYYY-MM-DD"
        case .mdy: return "MMM D, YYYY"
        case .dmy: return "DD/MM/YYYY"
        case .usNumeric: return "MM/DD/YYYY"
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
    case bookmarks = "Bookmarks"
    case allProperties = "All properties"
    case tags = "Tags"
    case search = "Search"
    case files = "Files"

    var id: String { rawValue }
}

enum FileSortOrder: String, CaseIterable, Identifiable {
    case nameAsc = "File name (A to Z)"
    case nameDesc = "File name (Z to A)"
    case modifiedDesc = "Modified time (new to old)"
    case modifiedAsc = "Modified time (old to new)"

    var id: String { rawValue }
}

enum InspectorPanel: String, CaseIterable, Identifiable {
    case backlinks = "Backlinks"
    case outline = "Outline"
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

        func freeze(sortOrder: FileSortOrder) -> VaultFolderNode {
            let childFolders: [VaultFolderNode] = subfolderOrder
                .compactMap { subfolders[$0]?.freeze(sortOrder: sortOrder) }
                .sorted { lhs, rhs in
                    switch sortOrder {
                    case .nameAsc, .modifiedDesc, .modifiedAsc:
                        return lhs.name.localizedStandardCompare(rhs.name) == .orderedAscending
                    case .nameDesc:
                        return lhs.name.localizedStandardCompare(rhs.name) == .orderedDescending
                    }
                }
            let sortedFiles: [FileEntry] = files.sorted { lhs, rhs in
                switch sortOrder {
                case .nameAsc:
                    return lhs.name.localizedStandardCompare(rhs.name) == .orderedAscending
                case .nameDesc:
                    return lhs.name.localizedStandardCompare(rhs.name) == .orderedDescending
                case .modifiedDesc:
                    if lhs.mtimeMs != rhs.mtimeMs {
                        return lhs.mtimeMs > rhs.mtimeMs
                    }
                    return lhs.name.localizedStandardCompare(rhs.name) == .orderedAscending
                case .modifiedAsc:
                    if lhs.mtimeMs != rhs.mtimeMs {
                        return lhs.mtimeMs < rhs.mtimeMs
                    }
                    return lhs.name.localizedStandardCompare(rhs.name) == .orderedAscending
                }
            }
            let fileCount = sortedFiles.count + childFolders.reduce(0) { $0 + $1.totalFiles }
            let children = childFolders.map(VaultTreeNode.folder) + sortedFiles.map(VaultTreeNode.file)
            return VaultFolderNode(path: path, name: name, children: children, totalFiles: fileCount)
        }
    }

    static func build(from listing: VaultListing, sortOrder: FileSortOrder = .nameAsc) -> [VaultTreeNode] {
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

        return root.freeze(sortOrder: sortOrder).children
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

    mutating func replacePath(matching oldPath: String, with newPath: String) {
        history = history.map {
            $0.caseInsensitiveCompare(oldPath) == .orderedSame ? newPath : $0
        }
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

    func openVault(at path: String, sortOrder: FileSortOrder = .nameAsc) throws -> (
        VaultInfo,
        VaultListing,
        [VaultTreeNode],
        NoteView?,
        MobileSettings,
        String,
        [BookmarkEntry],
        [VaultPropertyEntry],
        [VaultTagEntry]
    ) {
        let newSession = try ScoriaVaultSession(rootPath: path)
        let info = try newSession.info()
        let listing = try newSession.listFiles()
        let tree = VaultTreeBuilder.build(from: listing, sortOrder: sortOrder)
        let settings = try newSession.settings()
        let themeCss = try newSession.themeCss()
        let bookmarks = (try? newSession.listBookmarks()) ?? []
        let properties = (try? newSession.listAllProperties()) ?? []
        let tags = (try? newSession.listTags()) ?? []
        let initialNote: NoteView?
        if let entryPath = Self.defaultEntryNotePath(from: listing) {
            initialNote = try? newSession.readNote(at: entryPath)
        } else {
            initialNote = nil
        }
        self.session = newSession
        return (info, listing, tree, initialNote, settings, themeCss, bookmarks, properties, tags)
    }

    func sidebarIndexes() -> ([BookmarkEntry], [VaultPropertyEntry], [VaultTagEntry]) {
        guard let session else { return ([], [], []) }
        let bookmarks = (try? session.listBookmarks()) ?? []
        let properties = (try? session.listAllProperties()) ?? []
        let tags = (try? session.listTags()) ?? []
        return (bookmarks, properties, tags)
    }

    func toggleFileBookmark(at path: String) throws -> [BookmarkEntry] {
        guard let session else {
            throw ScoriaBridgeError.ffiError("No vault is currently open.")
        }
        return try session.toggleFileBookmark(at: path)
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
        return try session.commands(query, maxResults: 250)
    }

    func createNote(at path: String, content: String, sortOrder: FileSortOrder = .nameAsc) throws -> (VaultInfo, VaultListing, [VaultTreeNode], NoteView) {
        guard let session else {
            throw ScoriaBridgeError.ffiError("No vault is currently open.")
        }
        try session.createNote(at: path, content: content)
        let info = try session.info()
        let listing = try session.listFiles()
        let tree = VaultTreeBuilder.build(from: listing, sortOrder: sortOrder)
        let note = try session.readNote(at: path)
        return (info, listing, tree, note)
    }

    func createFolder(at path: String, sortOrder: FileSortOrder = .nameAsc) throws -> (VaultInfo, VaultListing, [VaultTreeNode]) {
        guard let session else {
            throw ScoriaBridgeError.ffiError("No vault is currently open.")
        }
        try session.createFolder(at: path)
        let info = try session.info()
        let listing = try session.listFiles()
        let tree = VaultTreeBuilder.build(from: listing, sortOrder: sortOrder)
        return (info, listing, tree)
    }

    func renameFile(
        from sourcePath: String,
        to destinationPath: String,
        sortOrder: FileSortOrder = .nameAsc
    ) throws -> (String, VaultInfo, VaultListing, [VaultTreeNode], [BookmarkEntry], [VaultPropertyEntry], [VaultTagEntry]) {
        guard let session else {
            throw ScoriaBridgeError.ffiError("No vault is currently open.")
        }
        let newPath = try session.renameFile(from: sourcePath, to: destinationPath)
        let info = try session.info()
        let listing = try session.listFiles()
        let tree = VaultTreeBuilder.build(from: listing, sortOrder: sortOrder)
        let bookmarks = (try? session.listBookmarks()) ?? []
        let props = (try? session.listAllProperties()) ?? []
        let tags = (try? session.listTags()) ?? []
        return (newPath, info, listing, tree, bookmarks, props, tags)
    }

    func duplicateFile(
        at path: String,
        sortOrder: FileSortOrder = .nameAsc
    ) throws -> (String, VaultInfo, VaultListing, [VaultTreeNode], [VaultPropertyEntry], [VaultTagEntry]) {
        guard let session else {
            throw ScoriaBridgeError.ffiError("No vault is currently open.")
        }
        let copyPath = try session.duplicateFile(at: path)
        let info = try session.info()
        let listing = try session.listFiles()
        let tree = VaultTreeBuilder.build(from: listing, sortOrder: sortOrder)
        let props = (try? session.listAllProperties()) ?? []
        let tags = (try? session.listTags()) ?? []
        return (copyPath, info, listing, tree, props, tags)
    }

    func trashFile(
        at path: String,
        sortOrder: FileSortOrder = .nameAsc
    ) throws -> (VaultInfo, VaultListing, [VaultTreeNode], [BookmarkEntry], [VaultPropertyEntry], [VaultTagEntry]) {
        guard let session else {
            throw ScoriaBridgeError.ffiError("No vault is currently open.")
        }
        try session.trashFile(at: path)
        let info = try session.info()
        let listing = try session.listFiles()
        let tree = VaultTreeBuilder.build(from: listing, sortOrder: sortOrder)
        let bookmarks = (try? session.listBookmarks()) ?? []
        let props = (try? session.listAllProperties()) ?? []
        let tags = (try? session.listTags()) ?? []
        return (info, listing, tree, bookmarks, props, tags)
    }

    func mergeNotes(
        source sourcePath: String,
        into targetPath: String,
        sortOrder: FileSortOrder = .nameAsc
    ) throws -> (VaultInfo, VaultListing, [VaultTreeNode], NoteView, [VaultPropertyEntry], [VaultTagEntry]) {
        guard let session else {
            throw ScoriaBridgeError.ffiError("No vault is currently open.")
        }
        try session.mergeNotes(source: sourcePath, into: targetPath)
        let info = try session.info()
        let listing = try session.listFiles()
        let tree = VaultTreeBuilder.build(from: listing, sortOrder: sortOrder)
        let note = try session.readNote(at: targetPath)
        let props = (try? session.listAllProperties()) ?? []
        let tags = (try? session.listTags()) ?? []
        return (info, listing, tree, note, props, tags)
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
    @Published private(set) var editorFocusVersion = 0
    @Published private(set) var recentVaultName: String?
    @Published private(set) var isLoading = false
    @Published var errorMessage: String?
    @Published var searchText = ""
    @Published var selectedFile: FileEntry?
    @Published var pendingHeadingScroll: String?
    @Published var isDrawerOpen = false
    @Published var drawerTab: DrawerTab = .files
    @Published var fileSortOrder: FileSortOrder = .nameAsc
    @Published var autoRevealActiveFile = false
    @Published var isRightDrawerOpen = false
    @Published var inspectorPanel: InspectorPanel = .backlinks

    @Published private(set) var bookmarks: [BookmarkEntry] = []
    @Published private(set) var vaultProperties: [VaultPropertyEntry] = []
    @Published private(set) var vaultTags: [VaultTagEntry] = []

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
    @Published var showingNewFolderPrompt = false
    @Published var contextMenuFile: FileEntry?
    @Published var pendingRenameFile: FileEntry?
    @Published var pendingMoveFile: FileEntry?
    @Published var pendingDeleteFile: FileEntry?
    @Published var pendingMergeSourceFile: FileEntry?
    @Published var pendingShareFile: FileEntry?
    @Published var showingSettings = false
    @Published var selectedLanguage: AppLanguage
    @Published var dateFormat: AppDateFormat
    @Published var use24HourTime: Bool
    @Published var notifySlowStartup: Bool
    @Published var nativeInterface: Bool
    @Published var fullScreenMode: Bool
    @Published var showEditingModeInStatusBar: Bool
    @Published var pullDownCommandId: String
    @Published var pullDownCommandName: String
    @Published private(set) var settings: MobileSettings?
    @Published private(set) var themeCss = ""

    private let worker = VaultSessionWorker()
    private(set) var activeURL: URL?
    private var didStartSecurityScope = false
    private var latestSyncToken = 0
    private var autoSaveTask: Task<Void, Never>?

    private enum DefaultsKey {
        static let bookmarkData = "scoria.mobile.lastVaultBookmark"
        static let vaultName = "scoria.mobile.lastVaultName"
        static let inAppVaultName = "scoria.mobile.lastInAppVaultName"
        static let appLanguage = "scoria.mobile.appLanguage"
        static let dateFormat = "scoria.mobile.dateFormat"
        static let use24HourTime = "scoria.mobile.use24HourTime"
        static let notifySlowStartup = "scoria.mobile.notifySlowStartup"
        static let nativeInterface = "scoria.mobile.nativeInterface"
        static let fullScreenMode = "scoria.mobile.fullScreenMode"
        static let showEditingModeInStatusBar = "scoria.mobile.showEditingModeInStatusBar"
        static let pullDownCommandId = "scoria.mobile.pullDownCommandId"
        static let pullDownCommandName = "scoria.mobile.pullDownCommandName"
    }

    private let defaults: UserDefaults
    private let inAppVaultsRoot: URL?

    init(
        defaults: UserDefaults = .standard,
        inAppVaultsRoot: URL? = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask).first,
        autoOpenLastVault: Bool = true
    ) {
        self.defaults = defaults
        self.inAppVaultsRoot = inAppVaultsRoot
        let savedLanguage = defaults.string(forKey: DefaultsKey.appLanguage).flatMap(AppLanguage.init(rawValue:))
        self.selectedLanguage = savedLanguage ?? .en
        let savedDateFormat = defaults.string(forKey: DefaultsKey.dateFormat).flatMap(AppDateFormat.init(rawValue:))
        self.dateFormat = savedDateFormat ?? .localeDefault
        self.use24HourTime = defaults.bool(forKey: DefaultsKey.use24HourTime)
        self.notifySlowStartup = defaults.bool(forKey: DefaultsKey.notifySlowStartup)
        self.nativeInterface = defaults.object(forKey: DefaultsKey.nativeInterface) as? Bool ?? true
        self.fullScreenMode = defaults.object(forKey: DefaultsKey.fullScreenMode) as? Bool ?? true
        self.showEditingModeInStatusBar = defaults.object(forKey: DefaultsKey.showEditingModeInStatusBar) as? Bool ?? true
        self.pullDownCommandId = defaults.string(forKey: DefaultsKey.pullDownCommandId) ?? "command-palette:open"
        self.pullDownCommandName = defaults.string(forKey: DefaultsKey.pullDownCommandName) ?? "Command palette: Open command palette"

        if defaults.data(forKey: DefaultsKey.bookmarkData) != nil ||
            defaults.string(forKey: DefaultsKey.inAppVaultName) != nil {
            self.recentVaultName = defaults.string(forKey: DefaultsKey.vaultName)
                ?? defaults.string(forKey: DefaultsKey.inAppVaultName)
        } else if let latestInApp = Self.findMostRecentInAppVault(in: inAppVaultsRoot) {
            self.recentVaultName = latestInApp.lastPathComponent
        }

        if autoOpenLastVault, let startupURL = preferredStartupVaultURL() {
            openVault(at: startupURL, saveBookmark: false, suppressErrorOnFailure: true)
        }
    }

    func setLanguage(_ language: AppLanguage) {
        selectedLanguage = language
        defaults.set(language.rawValue, forKey: DefaultsKey.appLanguage)
    }

    func setDateFormat(_ format: AppDateFormat) {
        dateFormat = format
        defaults.set(format.rawValue, forKey: DefaultsKey.dateFormat)
    }

    func setUse24HourTime(_ enabled: Bool) {
        use24HourTime = enabled
        defaults.set(enabled, forKey: DefaultsKey.use24HourTime)
    }

    func setNotifySlowStartup(_ enabled: Bool) {
        notifySlowStartup = enabled
        defaults.set(enabled, forKey: DefaultsKey.notifySlowStartup)
    }

    func setNativeInterface(_ enabled: Bool) {
        nativeInterface = enabled
        defaults.set(enabled, forKey: DefaultsKey.nativeInterface)
    }

    func setFullScreenMode(_ enabled: Bool) {
        fullScreenMode = enabled
        defaults.set(enabled, forKey: DefaultsKey.fullScreenMode)
    }

    func setShowEditingModeInStatusBar(_ enabled: Bool) {
        showEditingModeInStatusBar = enabled
        defaults.set(enabled, forKey: DefaultsKey.showEditingModeInStatusBar)
    }

    func setPullDownCommand(id: String, name: String) {
        pullDownCommandId = id
        pullDownCommandName = name
        defaults.set(id, forKey: DefaultsKey.pullDownCommandId)
        defaults.set(name, forKey: DefaultsKey.pullDownCommandName)
    }

    func triggerPullDownCommand() {
        let cmd = commandItems.first(where: { $0.id == pullDownCommandId })
            ?? CommandItem(
                id: pullDownCommandId,
                name: pullDownCommandName,
                icon: nil,
                hotkey: nil,
                pinned: false,
                executableOnMobile: true,
                score: 0
            )
        executeCommand(cmd)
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
        guard let docsURL = inAppVaultsRoot else {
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

    static func findMostRecentInAppVault(in root: URL?) -> URL? {
        guard let root,
              let entries = try? FileManager.default.contentsOfDirectory(
                  at: root,
                  includingPropertiesForKeys: [.isDirectoryKey, .contentModificationDateKey],
                  options: [.skipsHiddenFiles]
              ) else {
            return nil
        }

        let vaults = entries.compactMap { entry -> (URL, Date)? in
            let values = try? entry.resourceValues(forKeys: [.isDirectoryKey, .contentModificationDateKey])
            guard values?.isDirectory == true else { return nil }
            let configDir = entry.appendingPathComponent(".obsidian", isDirectory: true)
            var isConfigDir: ObjCBool = false
            guard FileManager.default.fileExists(atPath: configDir.path, isDirectory: &isConfigDir),
                  isConfigDir.boolValue else {
                return nil
            }
            let modified = (try? configDir.resourceValues(forKeys: [.contentModificationDateKey]))?.contentModificationDate
                ?? values?.contentModificationDate
                ?? .distantPast
            return (entry, modified)
        }

        return vaults.max(by: { $0.1 < $1.1 })?.0
    }

    func preferredStartupVaultURL() -> URL? {
        if let data = defaults.data(forKey: DefaultsKey.bookmarkData) {
            var isStale = false
            if let url = try? URL(
                resolvingBookmarkData: data,
                options: [],
                relativeTo: nil,
                bookmarkDataIsStale: &isStale
            ), FileManager.default.fileExists(atPath: url.path) {
                return url
            }
            defaults.removeObject(forKey: DefaultsKey.bookmarkData)
        }

        if let inAppName = defaults.string(forKey: DefaultsKey.inAppVaultName),
           let root = inAppVaultsRoot {
            let candidate = root.appendingPathComponent(inAppName, isDirectory: true)
            var isDir: ObjCBool = false
            if FileManager.default.fileExists(atPath: candidate.path, isDirectory: &isDir), isDir.boolValue {
                return candidate
            }
            defaults.removeObject(forKey: DefaultsKey.inAppVaultName)
        }

        return Self.findMostRecentInAppVault(in: inAppVaultsRoot)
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
        if let url = preferredStartupVaultURL() {
            openVault(at: url, saveBookmark: true)
            return
        }

        defaults.removeObject(forKey: DefaultsKey.bookmarkData)
        defaults.removeObject(forKey: DefaultsKey.inAppVaultName)
        defaults.removeObject(forKey: DefaultsKey.vaultName)
        recentVaultName = nil
        errorMessage = "No saved vault found."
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
        contextMenuFile = nil
        pendingRenameFile = nil
        pendingMoveFile = nil
        pendingDeleteFile = nil
        pendingMergeSourceFile = nil
        pendingShareFile = nil
        settings = nil
        themeCss = ""
        bookmarks = []
        vaultProperties = []
        vaultTags = []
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

    func enterEditMode(focusHint: String? = nil, placeCaretAtEnd: Bool = true) {
        guard let path = activeNote?.path else { return }
        errorMessage = nil
        Task {
            do {
                var state = try await worker.openEditor(at: path)
                let caretOffset = Self.resolvedCaretUTF16(
                    in: state.text,
                    hint: focusHint,
                    fallbackOffset: state.selStartUtf16,
                    placeAtEnd: placeCaretAtEnd
                )
                if caretOffset != state.selStartUtf16 || caretOffset != state.selEndUtf16 {
                    state = try await worker.syncEditor(text: state.text, selStart: caretOffset, selEnd: caretOffset)
                }
                self.editorState = state
                self.editorSelectionStartUTF16 = caretOffset
                self.editorSelectionEndUTF16 = caretOffset
                self.editorProgrammaticVersion += 1
                self.editorFocusVersion += 1
                self.isEditing = true
            } catch {
                self.errorMessage = error.localizedDescription
            }
        }
    }

    nonisolated static func resolvedCaretUTF16(
        in text: String,
        hint: String?,
        fallbackOffset: Int,
        placeAtEnd: Bool
    ) -> Int {
        let ns = text as NSString
        if let hint = hint?.trimmingCharacters(in: .whitespacesAndNewlines), !hint.isEmpty {
            let needle = String(hint.prefix(80))
            let match = ns.range(of: needle, options: [.caseInsensitive, .diacriticInsensitive])
            if match.location != NSNotFound {
                let lineRange = ns.lineRange(for: NSRange(location: match.location, length: 0))
                var lineEnd = NSMaxRange(lineRange)
                while lineEnd > match.location {
                    let ch = ns.character(at: lineEnd - 1)
                    if ch == 10 || ch == 13 {
                        lineEnd -= 1
                    } else {
                        break
                    }
                }
                return lineEnd
            }
        }
        return placeAtEnd ? ns.length : max(0, min(fallbackOffset, ns.length))
    }

    func saveCurrentEdit() {
        guard isEditing else { return }
        errorMessage = nil
        Task {
            do {
                let savedNote = try await worker.saveEditor()
                self.activeNote = savedNote
                let (_, properties, tags) = await worker.sidebarIndexes()
                self.vaultProperties = properties
                self.vaultTags = tags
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
                let (_, properties, tags) = await worker.sidebarIndexes()
                self.vaultProperties = properties
                self.vaultTags = tags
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
        autoSaveTask?.cancel()
        Task {
            do {
                let synced = try await worker.syncEditor(text: text, selStart: selStart, selEnd: selEnd)
                if self.latestSyncToken == token {
                    self.editorState = synced
                    if synced.dirty {
                        self.scheduleAutoSave()
                    }
                }
            } catch {
                self.errorMessage = error.localizedDescription
            }
        }
    }

    private func scheduleAutoSave() {
        autoSaveTask?.cancel()
        autoSaveTask = Task {
            try? await Task.sleep(nanoseconds: 600_000_000)
            guard !Task.isCancelled, self.isEditing, self.editorState?.dirty == true else { return }
            if let savedNote = try? await worker.saveEditor() {
                self.activeNote = savedNote
                let (_, properties, tags) = await worker.sidebarIndexes()
                self.vaultProperties = properties
                self.vaultTags = tags
                if var current = self.editorState {
                    current.dirty = false
                    self.editorState = current
                }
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
        runCommandSearch("")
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

    func setFileSortOrder(_ order: FileSortOrder) {
        fileSortOrder = order
        if let listing {
            treeNodes = VaultTreeBuilder.build(from: listing, sortOrder: order)
        }
    }

    static func ancestorFolderPaths(for relativePath: String) -> Set<String> {
        let components = relativePath.split(separator: "/").dropLast().map(String.init)
        var result: Set<String> = []
        var accumulated = ""
        for component in components {
            accumulated = accumulated.isEmpty ? component : "\(accumulated)/\(component)"
            result.insert(accumulated)
        }
        return result
    }

    func createFolder(rawPath: String, onCreated: ((Set<String>) -> Void)? = nil) {
        let trimmed = rawPath.trimmingCharacters(in: .whitespacesAndNewlines)
            .trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        guard !trimmed.isEmpty else { return }
        errorMessage = nil
        let sortOrder = fileSortOrder
        Task {
            do {
                let (info, listing, tree) = try await worker.createFolder(at: trimmed, sortOrder: sortOrder)
                self.sessionInfo = info
                self.listing = listing
                self.treeNodes = tree
                var toExpand = Self.ancestorFolderPaths(for: "\(trimmed)/_")
                toExpand.insert(trimmed)
                onCreated?(toExpand)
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

    var isActiveNoteBookmarked: Bool {
        guard let activePath = activeNote?.path else { return false }
        return isFileBookmarked(activePath)
    }

    func isFileBookmarked(_ path: String) -> Bool {
        bookmarks.contains {
            $0.kind == "file" &&
                $0.subpath == nil &&
                ($0.path?.caseInsensitiveCompare(path) == .orderedSame)
        }
    }

    func toggleBookmarkForActiveNote() {
        guard let path = activeNote?.path else { return }
        toggleBookmark(for: path)
    }

    func toggleBookmark(for path: String) {
        Task {
            do {
                self.bookmarks = try await worker.toggleFileBookmark(at: path)
            } catch {
                self.errorMessage = error.localizedDescription
            }
        }
    }

    func obsidianURL(for path: String) -> String {
        let vaultName = (sessionInfo?.name ?? "Vault")
            .addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed) ?? "Vault"
        let encodedFile = path.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed) ?? path
        return "obsidian://open?vault=\(vaultName)&file=\(encodedFile)"
    }

    func diskURL(for entry: FileEntry) -> URL? {
        activeURL?.appendingPathComponent(entry.path)
    }

    func renameFile(_ entry: FileEntry, newName rawName: String) {
        let trimmed = rawName.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty,
              !trimmed.contains("/"),
              !trimmed.contains("\\"),
              !trimmed.contains(":") else {
            errorMessage = "Enter a valid file name."
            return
        }
        let targetName: String
        if entry.kind == "markdown" && !trimmed.lowercased().hasSuffix(".md") {
            targetName = "\(trimmed).md"
        } else {
            targetName = trimmed
        }
        let destination = entry.parentFolder.isEmpty ? targetName : "\(entry.parentFolder)/\(targetName)"
        moveOrRenameFile(entry, destinationPath: destination)
    }

    func moveFile(_ entry: FileEntry, destinationFolder rawFolder: String) {
        let cleanedFolder = rawFolder.trimmingCharacters(in: CharacterSet(charactersIn: "/ "))
        let destination = cleanedFolder.isEmpty ? entry.name : "\(cleanedFolder)/\(entry.name)"
        moveOrRenameFile(entry, destinationPath: destination)
    }

    private func moveOrRenameFile(_ entry: FileEntry, destinationPath: String) {
        let sortOrder = fileSortOrder
        errorMessage = nil
        Task {
            do {
                if self.isEditing, self.activeNote?.path.caseInsensitiveCompare(entry.path) == .orderedSame {
                    _ = try await worker.saveEditor()
                    await worker.closeEditor()
                    self.isEditing = false
                    self.editorState = nil
                }
                let (newPath, info, listing, tree, bookmarks, props, tags) = try await worker.renameFile(
                    from: entry.path,
                    to: destinationPath,
                    sortOrder: sortOrder
                )
                self.sessionInfo = info
                self.listing = listing
                self.treeNodes = tree
                self.bookmarks = bookmarks
                self.vaultProperties = props
                self.vaultTags = tags
                for idx in self.tabs.indices {
                    self.tabs[idx].replacePath(matching: entry.path, with: newPath)
                }
                if self.activeNote?.path.caseInsensitiveCompare(entry.path) == .orderedSame {
                    self.activeNote = try? await worker.readNote(at: newPath)
                }
            } catch {
                self.errorMessage = error.localizedDescription
            }
        }
    }

    func duplicateFile(_ entry: FileEntry) {
        let sortOrder = fileSortOrder
        errorMessage = nil
        Task {
            do {
                let (copyPath, info, listing, tree, props, tags) = try await worker.duplicateFile(
                    at: entry.path,
                    sortOrder: sortOrder
                )
                self.sessionInfo = info
                self.listing = listing
                self.treeNodes = tree
                self.vaultProperties = props
                self.vaultTags = tags
                if entry.kind == "markdown" {
                    self.openNote(at: copyPath, inNewTab: false)
                    self.isDrawerOpen = false
                }
            } catch {
                self.errorMessage = error.localizedDescription
            }
        }
    }

    func deleteFile(_ entry: FileEntry) {
        let sortOrder = fileSortOrder
        errorMessage = nil
        Task {
            do {
                if self.isEditing, self.activeNote?.path.caseInsensitiveCompare(entry.path) == .orderedSame {
                    await worker.closeEditor()
                    self.isEditing = false
                    self.editorState = nil
                }
                let (info, listing, tree, bookmarks, props, tags) = try await worker.trashFile(
                    at: entry.path,
                    sortOrder: sortOrder
                )
                self.sessionInfo = info
                self.listing = listing
                self.treeNodes = tree
                self.bookmarks = bookmarks
                self.vaultProperties = props
                self.vaultTags = tags
                let matchingIDs = self.tabs
                    .filter { $0.currentPath.caseInsensitiveCompare(entry.path) == .orderedSame }
                    .map(\.id)
                for tabID in matchingIDs {
                    self.closeTab(tabID)
                }
                if self.activeNote?.path.caseInsensitiveCompare(entry.path) == .orderedSame {
                    self.activeNote = nil
                }
            } catch {
                self.errorMessage = error.localizedDescription
            }
        }
    }

    func mergeFile(_ source: FileEntry, into targetPath: String) {
        let sortOrder = fileSortOrder
        errorMessage = nil
        Task {
            do {
                if self.isEditing, self.activeNote?.path.caseInsensitiveCompare(source.path) == .orderedSame {
                    _ = try await worker.saveEditor()
                    await worker.closeEditor()
                    self.isEditing = false
                    self.editorState = nil
                }
                let (info, listing, tree, targetNote, props, tags) = try await worker.mergeNotes(
                    source: source.path,
                    into: targetPath,
                    sortOrder: sortOrder
                )
                self.sessionInfo = info
                self.listing = listing
                self.treeNodes = tree
                self.vaultProperties = props
                self.vaultTags = tags
                for idx in self.tabs.indices {
                    self.tabs[idx].replacePath(matching: source.path, with: targetNote.path)
                }
                self.activeNote = targetNote
                self.isDrawerOpen = false
            } catch {
                self.errorMessage = error.localizedDescription
            }
        }
    }

    func openPropertySearch(_ propertyName: String) {
        let escaped = propertyName.replacingOccurrences(of: "\"", with: "\\\"")
        let query = propertyName.contains(where: { $0.isWhitespace || $0 == ":" || $0 == "]" || $0 == "\"" })
            ? "[\"\(escaped)\"]"
            : "[\(propertyName)]"
        openSearchDrawer(initialQuery: query)
    }

    func openTagSearch(_ tagName: String) {
        let normalized = tagName.hasPrefix("#") ? String(tagName.dropFirst()) : tagName
        openSearchDrawer(initialQuery: "tag:#\(normalized)")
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
                let sortOrder = self.fileSortOrder
                let (info, listing, tree, note) = try await worker.createNote(at: path, content: body, sortOrder: sortOrder)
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
                self.editorFocusVersion += 1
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
        case "file-explorer:open", "file-explorer:reveal-active-file":
            isRightDrawerOpen = false
            drawerTab = .files
            isDrawerOpen = true
        case "bookmarks:open":
            isRightDrawerOpen = false
            drawerTab = .bookmarks
            isDrawerOpen = true
        case "tag-pane:open":
            isRightDrawerOpen = false
            drawerTab = .tags
            isDrawerOpen = true
        case "all-properties:open":
            isRightDrawerOpen = false
            drawerTab = .allProperties
            isDrawerOpen = true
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
                self.editorFocusVersion += 1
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

    func openVault(at url: URL, saveBookmark: Bool, suppressErrorOnFailure: Bool = false) {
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
                let sortOrder = self.fileSortOrder
                let (info, listing, tree, initialNote, settings, css, bookmarks, properties, tags) = try await worker.openVault(at: path, sortOrder: sortOrder)
                self.sessionInfo = info
                self.listing = listing
                self.treeNodes = tree
                self.settings = settings
                self.themeCss = css
                self.bookmarks = bookmarks
                self.vaultProperties = properties
                self.vaultTags = tags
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
                if !suppressErrorOnFailure {
                    self.errorMessage = error.localizedDescription
                }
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
        if let root = inAppVaultsRoot?.standardizedFileURL,
           url.deletingLastPathComponent().standardizedFileURL == root {
            defaults.set(url.lastPathComponent, forKey: DefaultsKey.inAppVaultName)
        } else {
            defaults.removeObject(forKey: DefaultsKey.inAppVaultName)
        }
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
