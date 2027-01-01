package cc.scoria.mobile

import java.io.Closeable
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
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

    override fun close() {
        if (handle != 0L) {
            ScoriaNative.nativeFree(handle)
            handle = 0L
        }
    }
}
