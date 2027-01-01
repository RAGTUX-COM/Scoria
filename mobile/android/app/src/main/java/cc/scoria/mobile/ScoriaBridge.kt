package cc.scoria.mobile

import java.io.Closeable
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json

@Serializable
data class VaultInfo(
    val name: String,
    val root: String,
    @SerialName("config_dir") val configDir: String,
    @SerialName("file_count") val fileCount: Int,
    @SerialName("folder_count") val folderCount: Int,
    @SerialName("note_count") val noteCount: Int,
    val theme: String? = null,
    @SerialName("css_theme") val cssTheme: String? = null,
    @SerialName("accent_color") val accentColor: String? = null,
    @SerialName("readable_line_length") val readableLineLength: Boolean = true,
    @SerialName("strict_line_breaks") val strictLineBreaks: Boolean = false,
)

@Serializable
data class FileEntry(
    val path: String,
    val kind: String,
    val size: Long,
    @SerialName("mtime_ms") val mtimeMs: Long,
) {
    val name: String
        get() = path.substringAfterLast('/')

    val parentFolder: String
        get() = if ('/' in path) path.substringBeforeLast('/') else ""
}

@Serializable
data class VaultListing(
    val folders: List<String>,
    val files: List<FileEntry>,
)

@Serializable
data class HeadingInfo(
    val level: Int,
    val heading: String,
    val line: Int,
)

@Serializable
data class LinkInfo(
    val link: String,
    @SerialName("display_text") val displayText: String? = null,
    @SerialName("resolved_path") val resolvedPath: String? = null,
    val line: Int,
)

@Serializable
data class BacklinkInfo(
    val source: String,
    val original: String,
    val line: Int,
    val key: String? = null,
)

@Serializable
data class PropertyItem(
    val key: String,
    @SerialName("value_type") val valueType: String,
    val values: List<String> = emptyList(),
)

@Serializable
data class EmbedInfo(
    val target: String,
    @SerialName("display_text") val displayText: String? = null,
    @SerialName("resolved_path") val resolvedPath: String? = null,
    val kind: String? = null,
    val line: Int,
    @SerialName("embedded_html") val embeddedHtml: String? = null,
)

@Serializable
data class NoteView(
    val path: String,
    val content: String,
    val html: String,
    val words: Int,
    val chars: Int,
    val tags: List<String> = emptyList(),
    val properties: List<PropertyItem> = emptyList(),
    val headings: List<HeadingInfo> = emptyList(),
    val links: List<LinkInfo> = emptyList(),
    val embeds: List<EmbedInfo> = emptyList(),
    val backlinks: List<BacklinkInfo> = emptyList(),
)

@Serializable
data class EditorState(
    val path: String,
    val text: String,
    @SerialName("sel_start_utf16") val selStartUtf16: Int,
    @SerialName("sel_end_utf16") val selEndUtf16: Int,
    @SerialName("can_undo") val canUndo: Boolean,
    @SerialName("can_redo") val canRedo: Boolean,
    val dirty: Boolean,
    val crlf: Boolean,
    val bom: Boolean,
    val words: Int,
    val chars: Int,
)

@Serializable
data class SearchLine(
    val offset: Int,
    val snippet: String,
    val ranges: List<List<Int>> = emptyList(),
)

@Serializable
data class SearchHit(
    val path: String,
    @SerialName("match_count") val matchCount: Int,
    val lines: List<SearchLine> = emptyList(),
)

@Serializable
data class QuickSwitchHit(
    val path: String,
    val kind: String,
    val score: Double,
)

@Serializable
data class CommandItem(
    val id: String,
    val name: String,
    val icon: String? = null,
    val hotkey: String? = null,
    val pinned: Boolean = false,
    @SerialName("executable_on_mobile") val executableOnMobile: Boolean = false,
    val score: Double = 0.0,
)

@Serializable
data class MobileSettings(
    val theme: String = "system",
    @SerialName("css_theme") val cssTheme: String? = null,
    @SerialName("available_themes") val availableThemes: List<String> = emptyList(),
    @SerialName("accent_color") val accentColor: String? = null,
    @SerialName("base_font_size") val baseFontSize: Int = 16,
    @SerialName("enabled_css_snippets") val enabledCssSnippets: List<String> = emptyList(),
    @SerialName("available_snippets") val availableSnippets: List<String> = emptyList(),
    @SerialName("readable_line_length") val readableLineLength: Boolean = true,
    @SerialName("strict_line_breaks") val strictLineBreaks: Boolean = false,
    @SerialName("show_inline_title") val showInlineTitle: Boolean = true,
    @SerialName("properties_in_document") val propertiesInDocument: String = "visible",
    @SerialName("use_tab") val useTab: Boolean = true,
    @SerialName("tab_size") val tabSize: Int = 4,
    @SerialName("smart_indent_list") val smartIndentList: Boolean = true,
    @SerialName("default_view_mode") val defaultViewMode: String = "preview",
)

@Serializable
data class SettingsPatch(
    val theme: String? = null,
    @SerialName("css_theme") val cssTheme: String? = null,
    @SerialName("accent_color") val accentColor: String? = null,
    @SerialName("base_font_size") val baseFontSize: Int? = null,
    @SerialName("enabled_css_snippets") val enabledCssSnippets: List<String>? = null,
    @SerialName("readable_line_length") val readableLineLength: Boolean? = null,
    @SerialName("strict_line_breaks") val strictLineBreaks: Boolean? = null,
    @SerialName("show_inline_title") val showInlineTitle: Boolean? = null,
    @SerialName("properties_in_document") val propertiesInDocument: String? = null,
    @SerialName("use_tab") val useTab: Boolean? = null,
    @SerialName("tab_size") val tabSize: Int? = null,
    @SerialName("smart_indent_list") val smartIndentList: Boolean? = null,
    @SerialName("default_view_mode") val defaultViewMode: String? = null,
)

class ScoriaBridgeException(message: String) : Exception(message)

internal object ScoriaJson {
    val codec = Json {
        ignoreUnknownKeys = true
    }
}

object ScoriaNative {
    init {
        System.loadLibrary("scoria_mobile")
        System.loadLibrary("scoria_android_jni")
    }

    @JvmStatic
    external fun nativeVersion(): String?

    @JvmStatic
    external fun nativeLastError(): String?

    @JvmStatic
    external fun nativeOpen(rootPath: String): Long

    @JvmStatic
    external fun nativeFree(handle: Long)

    @JvmStatic
    external fun nativeInfoJson(handle: Long): String?

    @JvmStatic
    external fun nativeListFilesJson(handle: Long): String?

    @JvmStatic
    external fun nativeReadNoteJson(handle: Long, relPath: String): String?

    @JvmStatic
    external fun nativeResolveLink(handle: Long, linktext: String, sourcePath: String): String?

    @JvmStatic
    external fun nativeEditorOpenJson(handle: Long, relPath: String): String?

    @JvmStatic
    external fun nativeEditorSyncJson(handle: Long, text: String, selStartUtf16: Int, selEndUtf16: Int): String?

    @JvmStatic
    external fun nativeEditorActionJson(handle: Long, action: String, selStartUtf16: Int, selEndUtf16: Int): String?

    @JvmStatic
    external fun nativeEditorSaveJson(handle: Long): String?

    @JvmStatic
    external fun nativeEditorClose(handle: Long)

    @JvmStatic
    external fun nativeSearchJson(handle: Long, query: String, maxResults: Int): String?

    @JvmStatic
    external fun nativeQuickSwitchJson(handle: Long, query: String, maxResults: Int): String?

    @JvmStatic
    external fun nativeCommandsJson(handle: Long, query: String, maxResults: Int): String?

    @JvmStatic
    external fun nativeCreateNote(handle: Long, relPath: String, content: String): Boolean

    @JvmStatic
    external fun nativeSettingsJson(handle: Long): String?

    @JvmStatic
    external fun nativeUpdateSettingsJson(handle: Long, patchJson: String): String?

    @JvmStatic
    external fun nativeThemeCss(handle: Long): String?
}

object ScoriaBridge {
    val version: String
        get() = ScoriaNative.nativeVersion() ?: "unknown"

    internal fun lastErrorOrFallback(fallback: String): ScoriaBridgeException {
        val message = ScoriaNative.nativeLastError()?.takeIf { it.isNotBlank() } ?: fallback
        return ScoriaBridgeException(message)
    }
}

class ScoriaVaultSession(rootPath: String) : Closeable {
    private var handle: Long = ScoriaNative.nativeOpen(rootPath)

    init {
        if (handle == 0L) {
            throw ScoriaBridge.lastErrorOrFallback("Unable to open vault at $rootPath")
        }
    }

    fun info(): VaultInfo {
        check(handle != 0L) { "Vault session has already been closed" }
        val json = ScoriaNative.nativeInfoJson(handle)
            ?: throw ScoriaBridge.lastErrorOrFallback("Unable to read vault metadata")
        return ScoriaJson.codec.decodeFromString(json)
    }

    fun listFiles(): VaultListing {
        check(handle != 0L) { "Vault session has already been closed" }
        val json = ScoriaNative.nativeListFilesJson(handle)
            ?: throw ScoriaBridge.lastErrorOrFallback("Unable to list vault files")
        return ScoriaJson.codec.decodeFromString(json)
    }

    fun readNote(relativePath: String): NoteView {
        check(handle != 0L) { "Vault session has already been closed" }
        val json = ScoriaNative.nativeReadNoteJson(handle, relativePath)
            ?: throw ScoriaBridge.lastErrorOrFallback("Unable to read note $relativePath")
        return ScoriaJson.codec.decodeFromString(json)
    }

    fun resolveLink(linktext: String, sourcePath: String): String? {
        check(handle != 0L) { "Vault session has already been closed" }
        return ScoriaNative.nativeResolveLink(handle, linktext, sourcePath)
    }

    fun openEditor(relativePath: String): EditorState {
        check(handle != 0L) { "Vault session has already been closed" }
        val json = ScoriaNative.nativeEditorOpenJson(handle, relativePath)
            ?: throw ScoriaBridge.lastErrorOrFallback("Unable to open editor for $relativePath")
        return ScoriaJson.codec.decodeFromString(json)
    }

    fun syncEditor(text: String, selStartUtf16: Int, selEndUtf16: Int): EditorState {
        check(handle != 0L) { "Vault session has already been closed" }
        val json = ScoriaNative.nativeEditorSyncJson(handle, text, selStartUtf16, selEndUtf16)
            ?: throw ScoriaBridge.lastErrorOrFallback("Unable to sync editor text")
        return ScoriaJson.codec.decodeFromString(json)
    }

    fun editorAction(action: String, selStartUtf16: Int, selEndUtf16: Int): EditorState {
        check(handle != 0L) { "Vault session has already been closed" }
        val json = ScoriaNative.nativeEditorActionJson(handle, action, selStartUtf16, selEndUtf16)
            ?: throw ScoriaBridge.lastErrorOrFallback("Unable to apply editor action $action")
        return ScoriaJson.codec.decodeFromString(json)
    }

    fun saveEditor(): NoteView {
        check(handle != 0L) { "Vault session has already been closed" }
        val json = ScoriaNative.nativeEditorSaveJson(handle)
            ?: throw ScoriaBridge.lastErrorOrFallback("Unable to save note")
        return ScoriaJson.codec.decodeFromString(json)
    }

    fun closeEditor() {
        if (handle != 0L) {
            ScoriaNative.nativeEditorClose(handle)
        }
    }

    fun search(query: String, maxResults: Int = 50): List<SearchHit> {
        check(handle != 0L) { "Vault session has already been closed" }
        val json = ScoriaNative.nativeSearchJson(handle, query, maxResults)
            ?: throw ScoriaBridge.lastErrorOrFallback("Search failed")
        return ScoriaJson.codec.decodeFromString(json)
    }

    fun quickSwitch(query: String, maxResults: Int = 50): List<QuickSwitchHit> {
        check(handle != 0L) { "Vault session has already been closed" }
        val json = ScoriaNative.nativeQuickSwitchJson(handle, query, maxResults)
            ?: throw ScoriaBridge.lastErrorOrFallback("Quick switcher failed")
        return ScoriaJson.codec.decodeFromString(json)
    }

    fun commands(query: String, maxResults: Int = 80): List<CommandItem> {
        check(handle != 0L) { "Vault session has already been closed" }
        val json = ScoriaNative.nativeCommandsJson(handle, query, maxResults)
            ?: throw ScoriaBridge.lastErrorOrFallback("Command lookup failed")
        return ScoriaJson.codec.decodeFromString(json)
    }

    fun createNote(relativePath: String, content: String = "") {
        check(handle != 0L) { "Vault session has already been closed" }
        if (!ScoriaNative.nativeCreateNote(handle, relativePath, content)) {
            throw ScoriaBridge.lastErrorOrFallback("Unable to create note $relativePath")
        }
    }

    fun settings(): MobileSettings {
        check(handle != 0L) { "Vault session has already been closed" }
        val json = ScoriaNative.nativeSettingsJson(handle)
            ?: throw ScoriaBridge.lastErrorOrFallback("Unable to read settings")
        return ScoriaJson.codec.decodeFromString(json)
    }

    fun updateSettings(patch: SettingsPatch): MobileSettings {
        check(handle != 0L) { "Vault session has already been closed" }
        val patchJson = ScoriaJson.codec.encodeToString(patch)
        val json = ScoriaNative.nativeUpdateSettingsJson(handle, patchJson)
            ?: throw ScoriaBridge.lastErrorOrFallback("Unable to update settings")
        return ScoriaJson.codec.decodeFromString(json)
    }

    fun themeCss(): String {
        check(handle != 0L) { "Vault session has already been closed" }
        return ScoriaNative.nativeThemeCss(handle)
            ?: throw ScoriaBridge.lastErrorOrFallback("Unable to read vault theme CSS")
    }

    override fun close() {
        if (handle != 0L) {
            ScoriaNative.nativeFree(handle)
            handle = 0L
        }
    }
}
