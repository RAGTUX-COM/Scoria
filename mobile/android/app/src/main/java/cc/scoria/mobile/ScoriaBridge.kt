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

    override fun close() {
        if (handle != 0L) {
            ScoriaNative.nativeFree(handle)
            handle = 0L
        }
    }
}
