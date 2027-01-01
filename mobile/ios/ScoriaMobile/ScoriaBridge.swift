import Foundation
import ScoriaMobileFFI

/// Metadata summary for a vault returned by `scoria-mobile`.
struct VaultInfo: Codable, Equatable {
    let name: String
    let root: String
    let configDir: String
    let fileCount: Int
    let folderCount: Int
    let noteCount: Int
    let theme: String?
    let cssTheme: String?
    let accentColor: String?
    let readableLineLength: Bool
    let strictLineBreaks: Bool

    enum CodingKeys: String, CodingKey {
        case name
        case root
        case configDir = "config_dir"
        case fileCount = "file_count"
        case folderCount = "folder_count"
        case noteCount = "note_count"
        case theme
        case cssTheme = "css_theme"
        case accentColor = "accent_color"
        case readableLineLength = "readable_line_length"
        case strictLineBreaks = "strict_line_breaks"
    }
}

/// One file entry inside a vault returned by `scoria-mobile`.
struct FileEntry: Codable, Equatable, Identifiable, Hashable {
    let path: String
    let kind: String
    let size: UInt64
    let mtimeMs: UInt64

    var id: String { path }

    var name: String {
        (path as NSString).lastPathComponent
    }

    var parentFolder: String {
        let parent = (path as NSString).deletingLastPathComponent
        return parent == "." ? "" : parent
    }

    enum CodingKeys: String, CodingKey {
        case path
        case kind
        case size
        case mtimeMs = "mtime_ms"
    }
}

/// Folders and files listing returned by `scoria-mobile`.
struct VaultListing: Codable, Equatable {
    let folders: [String]
    let files: [FileEntry]
}

struct HeadingInfo: Codable, Equatable, Identifiable {
    let level: UInt8
    let heading: String
    let line: UInt32

    var id: String { "\(line):\(level):\(heading)" }
}

struct LinkInfo: Codable, Equatable, Identifiable {
    let link: String
    let displayText: String?
    let resolvedPath: String?
    let line: UInt32

    var id: String { "\(line):\(link)" }

    enum CodingKeys: String, CodingKey {
        case link
        case displayText = "display_text"
        case resolvedPath = "resolved_path"
        case line
    }
}

struct BacklinkInfo: Codable, Equatable, Identifiable {
    let source: String
    let original: String
    let line: UInt32
    let key: String?

    var id: String { "\(source):\(line):\(original)" }
}

struct PropertyItem: Codable, Equatable, Identifiable {
    let key: String
    let valueType: String
    let values: [String]

    var id: String { key }

    enum CodingKeys: String, CodingKey {
        case key
        case valueType = "value_type"
        case values
    }
}

struct EmbedInfo: Codable, Equatable, Identifiable {
    let target: String
    let displayText: String?
    let resolvedPath: String?
    let kind: String?
    let line: UInt32
    let embeddedHtml: String?

    var id: String { "\(line):\(target)" }

    enum CodingKeys: String, CodingKey {
        case target
        case displayText = "display_text"
        case resolvedPath = "resolved_path"
        case kind
        case line
        case embeddedHtml = "embedded_html"
    }
}

/// Full rendered note view returned by `scoria_mobile_read_note_json`.
struct NoteView: Codable, Equatable {
    let path: String
    let content: String
    let html: String
    let words: Int
    let chars: Int
    let tags: [String]
    let properties: [PropertyItem]
    let headings: [HeadingInfo]
    let links: [LinkInfo]
    let embeds: [EmbedInfo]
    let backlinks: [BacklinkInfo]
}

/// Snapshot of the `scoria-text` mobile editor buffer.
struct EditorState: Codable, Equatable {
    let path: String
    let text: String
    let selStartUtf16: Int
    let selEndUtf16: Int
    let canUndo: Bool
    let canRedo: Bool
    var dirty: Bool
    let crlf: Bool
    let bom: Bool
    let words: Int
    let chars: Int

    enum CodingKeys: String, CodingKey {
        case path
        case text
        case selStartUtf16 = "sel_start_utf16"
        case selEndUtf16 = "sel_end_utf16"
        case canUndo = "can_undo"
        case canRedo = "can_redo"
        case dirty
        case crlf
        case bom
        case words
        case chars
    }
}

struct SearchLine: Codable, Equatable, Identifiable {
    let offset: Int
    let snippet: String
    let ranges: [[Int]]

    var id: String { "\(offset):\(snippet)" }
}

struct SearchHit: Codable, Equatable, Identifiable {
    let path: String
    let matchCount: Int
    let lines: [SearchLine]

    var id: String { path }

    enum CodingKeys: String, CodingKey {
        case path
        case matchCount = "match_count"
        case lines
    }
}

struct QuickSwitchHit: Codable, Equatable, Identifiable {
    let path: String
    let kind: String
    let score: Double

    var id: String { path }
}

struct CommandItem: Codable, Equatable, Identifiable {
    let id: String
    let name: String
    let icon: String?
    let hotkey: String?
    let pinned: Bool
    let executableOnMobile: Bool
    let score: Double

    enum CodingKeys: String, CodingKey {
        case id
        case name
        case icon
        case hotkey
        case pinned
        case executableOnMobile = "executable_on_mobile"
        case score
    }
}

struct BookmarkEntry: Codable, Equatable {
    let kind: String
    let title: String
    let path: String?
    let subpath: String?
    let query: String?
    let url: String?
    let items: [BookmarkEntry]
}

struct VaultPropertyEntry: Codable, Equatable, Identifiable {
    let name: String
    let valueType: String
    let count: Int

    var id: String { name.lowercased() }

    enum CodingKeys: String, CodingKey {
        case name
        case valueType = "value_type"
        case count
    }
}

struct VaultTagEntry: Codable, Equatable, Identifiable {
    let name: String
    let count: Int

    var id: String { name.lowercased() }
}

struct CorePluginItem: Codable, Equatable, Identifiable {
    let id: String
    let name: String
    let description: String
    var enabled: Bool
}

struct MobileSettings: Codable, Equatable {
    var theme: String
    var cssTheme: String?
    let availableThemes: [String]
    var accentColor: String?
    var baseFontSize: Int
    var baseFontSizeAction: Bool
    var interfaceFontFamily: String?
    var textFontFamily: String?
    var monospaceFontFamily: String?
    var enabledCssSnippets: [String]
    let availableSnippets: [String]
    var readableLineLength: Bool
    var strictLineBreaks: Bool
    var showInlineTitle: Bool
    var propertiesInDocument: String
    var foldHeading: Bool
    var foldIndent: Bool
    var showLineNumber: Bool
    var showIndentGuide: Bool
    var rightToLeft: Bool
    var spellcheck: Bool
    var autoPairBrackets: Bool
    var autoPairMarkdown: Bool
    var autoConvertHtml: Bool
    var vimMode: Bool
    var useTab: Bool
    var tabSize: Int
    var smartIndentList: Bool
    var defaultViewMode: String
    var focusNewTab: Bool
    var newFileLocation: String
    var newFileFolderPath: String?
    var attachmentFolderPath: String?
    var newLinkFormat: String
    var alwaysUpdateLinks: Bool
    var useMarkdownLinks: Bool
    var showUnsupportedFiles: Bool
    var promptDelete: Bool
    var trashOption: String
    var userIgnoreFilters: [String]
    var corePlugins: [CorePluginItem]
    var pinnedCommands: [String]

    enum CodingKeys: String, CodingKey {
        case theme
        case cssTheme = "css_theme"
        case availableThemes = "available_themes"
        case accentColor = "accent_color"
        case baseFontSize = "base_font_size"
        case baseFontSizeAction = "base_font_size_action"
        case interfaceFontFamily = "interface_font_family"
        case textFontFamily = "text_font_family"
        case monospaceFontFamily = "monospace_font_family"
        case enabledCssSnippets = "enabled_css_snippets"
        case availableSnippets = "available_snippets"
        case readableLineLength = "readable_line_length"
        case strictLineBreaks = "strict_line_breaks"
        case showInlineTitle = "show_inline_title"
        case propertiesInDocument = "properties_in_document"
        case foldHeading = "fold_heading"
        case foldIndent = "fold_indent"
        case showLineNumber = "show_line_number"
        case showIndentGuide = "show_indent_guide"
        case rightToLeft = "right_to_left"
        case spellcheck
        case autoPairBrackets = "auto_pair_brackets"
        case autoPairMarkdown = "auto_pair_markdown"
        case autoConvertHtml = "auto_convert_html"
        case vimMode = "vim_mode"
        case useTab = "use_tab"
        case tabSize = "tab_size"
        case smartIndentList = "smart_indent_list"
        case defaultViewMode = "default_view_mode"
        case focusNewTab = "focus_new_tab"
        case newFileLocation = "new_file_location"
        case newFileFolderPath = "new_file_folder_path"
        case attachmentFolderPath = "attachment_folder_path"
        case newLinkFormat = "new_link_format"
        case alwaysUpdateLinks = "always_update_links"
        case useMarkdownLinks = "use_markdown_links"
        case showUnsupportedFiles = "show_unsupported_files"
        case promptDelete = "prompt_delete"
        case trashOption = "trash_option"
        case userIgnoreFilters = "user_ignore_filters"
        case corePlugins = "core_plugins"
        case pinnedCommands = "pinned_commands"
    }
}

struct SettingsPatch: Encodable {
    var theme: String?
    var cssTheme: String?
    var accentColor: String?
    var baseFontSize: Int?
    var baseFontSizeAction: Bool?
    var interfaceFontFamily: String?
    var textFontFamily: String?
    var monospaceFontFamily: String?
    var enabledCssSnippets: [String]?
    var readableLineLength: Bool?
    var strictLineBreaks: Bool?
    var showInlineTitle: Bool?
    var propertiesInDocument: String?
    var foldHeading: Bool?
    var foldIndent: Bool?
    var showLineNumber: Bool?
    var showIndentGuide: Bool?
    var rightToLeft: Bool?
    var spellcheck: Bool?
    var autoPairBrackets: Bool?
    var autoPairMarkdown: Bool?
    var autoConvertHtml: Bool?
    var vimMode: Bool?
    var useTab: Bool?
    var tabSize: Int?
    var smartIndentList: Bool?
    var defaultViewMode: String?
    var focusNewTab: Bool?
    var newFileLocation: String?
    var newFileFolderPath: String?
    var attachmentFolderPath: String?
    var newLinkFormat: String?
    var alwaysUpdateLinks: Bool?
    var useMarkdownLinks: Bool?
    var showUnsupportedFiles: Bool?
    var promptDelete: Bool?
    var trashOption: String?
    var userIgnoreFilters: [String]?
    var corePlugins: [String: Bool]?
    var pinnedCommands: [String]?

    enum CodingKeys: String, CodingKey {
        case theme
        case cssTheme = "css_theme"
        case accentColor = "accent_color"
        case baseFontSize = "base_font_size"
        case baseFontSizeAction = "base_font_size_action"
        case interfaceFontFamily = "interface_font_family"
        case textFontFamily = "text_font_family"
        case monospaceFontFamily = "monospace_font_family"
        case enabledCssSnippets = "enabled_css_snippets"
        case readableLineLength = "readable_line_length"
        case strictLineBreaks = "strict_line_breaks"
        case showInlineTitle = "show_inline_title"
        case propertiesInDocument = "properties_in_document"
        case foldHeading = "fold_heading"
        case foldIndent = "fold_indent"
        case showLineNumber = "show_line_number"
        case showIndentGuide = "show_indent_guide"
        case rightToLeft = "right_to_left"
        case spellcheck
        case autoPairBrackets = "auto_pair_brackets"
        case autoPairMarkdown = "auto_pair_markdown"
        case autoConvertHtml = "auto_convert_html"
        case vimMode = "vim_mode"
        case useTab = "use_tab"
        case tabSize = "tab_size"
        case smartIndentList = "smart_indent_list"
        case defaultViewMode = "default_view_mode"
        case focusNewTab = "focus_new_tab"
        case newFileLocation = "new_file_location"
        case newFileFolderPath = "new_file_folder_path"
        case attachmentFolderPath = "attachment_folder_path"
        case newLinkFormat = "new_link_format"
        case alwaysUpdateLinks = "always_update_links"
        case useMarkdownLinks = "use_markdown_links"
        case showUnsupportedFiles = "show_unsupported_files"
        case promptDelete = "prompt_delete"
        case trashOption = "trash_option"
        case userIgnoreFilters = "user_ignore_filters"
        case corePlugins = "core_plugins"
        case pinnedCommands = "pinned_commands"
    }
}

/// Errors raised by `ScoriaVaultSession` calls into `scoria-mobile`.
enum ScoriaBridgeError: LocalizedError, Equatable {
    case ffiError(String)
    case invalidJSON

    var errorDescription: String? {
        switch self {
        case let .ffiError(message):
            return message
        case .invalidJSON:
            return "Failed to decode JSON response from scoria-mobile."
        }
    }
}

/// Global helpers for the linked `scoria-mobile` FFI library.
enum ScoriaBridge {
    static var version: String {
        guard let ptr = scoria_mobile_version() else {
            return "unknown"
        }
        return String(cString: ptr)
    }

    fileprivate static func lastError(fallback: String) -> ScoriaBridgeError {
        guard let ptr = scoria_mobile_last_error() else {
            return .ffiError(fallback)
        }
        defer { scoria_mobile_string_free(ptr) }
        return .ffiError(String(cString: ptr))
    }

    fileprivate static func takeOwnedString(
        _ ptr: UnsafeMutablePointer<CChar>?,
        fallbackError: String
    ) throws -> String {
        guard let ptr else {
            throw lastError(fallback: fallbackError)
        }
        defer { scoria_mobile_string_free(ptr) }
        return String(cString: ptr)
    }

    fileprivate static func decodeJSON<T: Decodable>(
        _ ptr: UnsafeMutablePointer<CChar>?,
        fallbackError: String
    ) throws -> T {
        let json = try takeOwnedString(ptr, fallbackError: fallbackError)
        guard let data = json.data(using: .utf8) else {
            throw ScoriaBridgeError.invalidJSON
        }
        do {
            return try JSONDecoder().decode(T.self, from: data)
        } catch {
            throw ScoriaBridgeError.invalidJSON
        }
    }
}

/// Owns a native `ScoriaMobileVault` handle across vault queries and edits.
final class ScoriaVaultSession {
    private let handle: OpaquePointer

    init(rootPath: String) throws {
        let pointer = rootPath.withCString { cPath in
            scoria_mobile_open(cPath)
        }
        guard let pointer else {
            throw ScoriaBridge.lastError(fallback: "Unable to open vault at \(rootPath)")
        }
        self.handle = pointer
    }

    deinit {
        scoria_mobile_free(handle)
    }

    func info() throws -> VaultInfo {
        try ScoriaBridge.decodeJSON(
            scoria_mobile_info_json(handle),
            fallbackError: "Unable to read vault metadata"
        )
    }

    func listFiles() throws -> VaultListing {
        try ScoriaBridge.decodeJSON(
            scoria_mobile_list_files_json(handle),
            fallbackError: "Unable to list vault files"
        )
    }

    func readNote(at relativePath: String) throws -> NoteView {
        try relativePath.withCString { cPath in
            try ScoriaBridge.decodeJSON(
                scoria_mobile_read_note_json(handle, cPath),
                fallbackError: "Unable to read note \(relativePath)"
            )
        }
    }

    func resolveLink(_ linktext: String, from sourcePath: String) -> String? {
        linktext.withCString { cLink in
            sourcePath.withCString { cSource in
                guard let ptr = scoria_mobile_resolve_link(handle, cLink, cSource) else {
                    return nil
                }
                defer { scoria_mobile_string_free(ptr) }
                return String(cString: ptr)
            }
        }
    }

    func openEditor(at relativePath: String) throws -> EditorState {
        try relativePath.withCString { cPath in
            try ScoriaBridge.decodeJSON(
                scoria_mobile_editor_open_json(handle, cPath),
                fallbackError: "Unable to open editor for \(relativePath)"
            )
        }
    }

    func syncEditor(text: String, selStartUtf16: Int, selEndUtf16: Int) throws -> EditorState {
        try text.withCString { cText in
            try ScoriaBridge.decodeJSON(
                scoria_mobile_editor_sync_json(handle, cText, selStartUtf16, selEndUtf16),
                fallbackError: "Unable to sync editor text"
            )
        }
    }

    func editorAction(_ action: String, selStartUtf16: Int, selEndUtf16: Int) throws -> EditorState {
        try action.withCString { cAction in
            try ScoriaBridge.decodeJSON(
                scoria_mobile_editor_action_json(handle, cAction, selStartUtf16, selEndUtf16),
                fallbackError: "Unable to apply editor action \(action)"
            )
        }
    }

    func saveEditor() throws -> NoteView {
        try ScoriaBridge.decodeJSON(
            scoria_mobile_editor_save_json(handle),
            fallbackError: "Unable to save note"
        )
    }

    func closeEditor() {
        scoria_mobile_editor_close(handle)
    }

    func search(_ query: String, maxResults: Int = 50) throws -> [SearchHit] {
        try query.withCString { cQuery in
            try ScoriaBridge.decodeJSON(
                scoria_mobile_search_json(handle, cQuery, maxResults),
                fallbackError: "Search failed"
            )
        }
    }

    func quickSwitch(_ query: String, maxResults: Int = 50) throws -> [QuickSwitchHit] {
        try query.withCString { cQuery in
            try ScoriaBridge.decodeJSON(
                scoria_mobile_quick_switch_json(handle, cQuery, maxResults),
                fallbackError: "Quick switcher failed"
            )
        }
    }

    func commands(_ query: String, maxResults: Int = 250) throws -> [CommandItem] {
        try query.withCString { cQuery in
            try ScoriaBridge.decodeJSON(
                scoria_mobile_commands_json(handle, cQuery, maxResults),
                fallbackError: "Command lookup failed"
            )
        }
    }

    func createNote(at relativePath: String, content: String = "") throws {
        let ok = relativePath.withCString { cPath in
            content.withCString { cContent in
                scoria_mobile_create_note(handle, cPath, cContent)
            }
        }
        if !ok {
            throw ScoriaBridge.lastError(fallback: "Unable to create note \(relativePath)")
        }
    }

    func createFolder(at relativePath: String) throws {
        let ok = relativePath.withCString { cPath in
            scoria_mobile_create_folder(handle, cPath)
        }
        if !ok {
            throw ScoriaBridge.lastError(fallback: "Unable to create folder \(relativePath)")
        }
    }

    func renameFile(from sourcePath: String, to destinationPath: String) throws -> String {
        try sourcePath.withCString { cFrom in
            try destinationPath.withCString { cTo in
                try ScoriaBridge.takeOwnedString(
                    scoria_mobile_rename_file(handle, cFrom, cTo),
                    fallbackError: "Unable to rename \(sourcePath)"
                )
            }
        }
    }

    func duplicateFile(at relativePath: String) throws -> String {
        try relativePath.withCString { cPath in
            try ScoriaBridge.takeOwnedString(
                scoria_mobile_duplicate_file(handle, cPath),
                fallbackError: "Unable to duplicate \(relativePath)"
            )
        }
    }

    func trashFile(at relativePath: String) throws {
        let ok = relativePath.withCString { cPath in
            scoria_mobile_trash_file(handle, cPath)
        }
        if !ok {
            throw ScoriaBridge.lastError(fallback: "Unable to delete \(relativePath)")
        }
    }

    func mergeNotes(source sourcePath: String, into targetPath: String) throws {
        let ok = sourcePath.withCString { cSource in
            targetPath.withCString { cTarget in
                scoria_mobile_merge_notes(handle, cSource, cTarget)
            }
        }
        if !ok {
            throw ScoriaBridge.lastError(fallback: "Unable to merge \(sourcePath) into \(targetPath)")
        }
    }

    func settings() throws -> MobileSettings {
        try ScoriaBridge.decodeJSON(
            scoria_mobile_settings_json(handle),
            fallbackError: "Unable to read settings"
        )
    }

    func updateSettings(_ patch: SettingsPatch) throws -> MobileSettings {
        guard let data = try? JSONEncoder().encode(patch),
              let json = String(data: data, encoding: .utf8) else {
            throw ScoriaBridgeError.invalidJSON
        }
        return try json.withCString { cPatch in
            try ScoriaBridge.decodeJSON(
                scoria_mobile_update_settings_json(handle, cPatch),
                fallbackError: "Unable to update settings"
            )
        }
    }

    func themeCss() throws -> String {
        try ScoriaBridge.takeOwnedString(
            scoria_mobile_theme_css(handle),
            fallbackError: "Unable to read vault theme CSS"
        )
    }

    func listBookmarks() throws -> [BookmarkEntry] {
        try ScoriaBridge.decodeJSON(
            scoria_mobile_bookmarks_json(handle),
            fallbackError: "Unable to read bookmarks"
        )
    }

    func toggleFileBookmark(at relativePath: String) throws -> [BookmarkEntry] {
        try relativePath.withCString { cPath in
            try ScoriaBridge.decodeJSON(
                scoria_mobile_toggle_file_bookmark_json(handle, cPath),
                fallbackError: "Unable to update bookmark"
            )
        }
    }

    func listAllProperties() throws -> [VaultPropertyEntry] {
        try ScoriaBridge.decodeJSON(
            scoria_mobile_properties_json(handle),
            fallbackError: "Unable to read vault properties"
        )
    }

    func listTags() throws -> [VaultTagEntry] {
        try ScoriaBridge.decodeJSON(
            scoria_mobile_tags_json(handle),
            fallbackError: "Unable to read vault tags"
        )
    }
}
