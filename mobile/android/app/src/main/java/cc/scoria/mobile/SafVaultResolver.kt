package cc.scoria.mobile

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Environment
import android.provider.DocumentsContract
import java.io.File
import java.security.MessageDigest

data class ResolvedVaultLocation(
    val rootPath: String,
    val displayName: String,
    val isSafSnapshot: Boolean,
)

/**
 * Resolves a SAF document-tree URI (`ACTION_OPEN_DOCUMENT_TREE`) to a local
 * directory readable by `scoria-mobile`.
 *
 * Uses a direct filesystem path when Android storage permissions allow reading
 * the tree in place, and otherwise creates a read-only local mirror under
 * `filesDir/vault-mirror/` via `DocumentsContract`.
 */
object SafVaultResolver {
    fun resolve(context: Context, treeUri: Uri): ResolvedVaultLocation {
        try {
            context.contentResolver.takePersistableUriPermission(
                treeUri,
                Intent.FLAG_GRANT_READ_URI_PERMISSION,
            )
        } catch (_: SecurityException) {
            // Some OEM or temporary providers do not support persistable grants.
        }

        val treeDocId = DocumentsContract.getTreeDocumentId(treeUri)
        val displayName = inferDisplayName(context, treeUri, treeDocId)

        tryDirectLocalPath(treeDocId)?.let { localDir ->
            return ResolvedVaultLocation(
                rootPath = localDir.absolutePath,
                displayName = localDir.name.ifBlank { displayName },
                isSafSnapshot = false,
            )
        }

        val mirrorRoot = File(context.filesDir, "vault-mirror/${sha256Prefix(treeUri.toString())}")
        mirrorSafTree(context, treeUri, treeDocId, mirrorRoot)
        return ResolvedVaultLocation(
            rootPath = mirrorRoot.absolutePath,
            displayName = displayName,
            isSafSnapshot = true,
        )
    }

    private fun tryDirectLocalPath(treeDocId: String): File? {
        if (!treeDocId.startsWith("primary:")) return null
        val relative = treeDocId.removePrefix("primary:").trimStart('/')
        @Suppress("DEPRECATION")
        val externalRoot = Environment.getExternalStorageDirectory()
        val candidate = if (relative.isEmpty()) externalRoot else File(externalRoot, relative)
        return if (candidate.isDirectory && candidate.canRead() && candidate.list() != null) {
            candidate
        } else {
            null
        }
    }

    private fun inferDisplayName(context: Context, treeUri: Uri, treeDocId: String): String {
        val docUri = DocumentsContract.buildDocumentUriUsingTree(treeUri, treeDocId)
        context.contentResolver.query(
            docUri,
            arrayOf(DocumentsContract.Document.COLUMN_DISPLAY_NAME),
            null,
            null,
            null,
        )?.use { cursor ->
            if (cursor.moveToFirst() && !cursor.isNull(0)) {
                val name = cursor.getString(0)
                if (!name.isNullOrBlank()) return name
            }
        }
        return treeDocId.substringAfter(':').substringAfterLast('/').ifBlank { "Vault" }
    }

    private fun mirrorSafTree(
        context: Context,
        treeUri: Uri,
        rootDocId: String,
        targetRoot: File,
    ) {
        if (targetRoot.exists()) {
            targetRoot.deleteRecursively()
        }
        if (!targetRoot.mkdirs() && !targetRoot.isDirectory) {
            error("Unable to create local vault cache directory: ${targetRoot.absolutePath}")
        }
        copyChildrenRecursive(context, treeUri, rootDocId, targetRoot)
    }

    private fun copyChildrenRecursive(
        context: Context,
        treeUri: Uri,
        parentDocId: String,
        targetDir: File,
    ) {
        val childrenUri = DocumentsContract.buildChildDocumentsUriUsingTree(treeUri, parentDocId)
        val projection = arrayOf(
            DocumentsContract.Document.COLUMN_DOCUMENT_ID,
            DocumentsContract.Document.COLUMN_DISPLAY_NAME,
            DocumentsContract.Document.COLUMN_MIME_TYPE,
        )

        val canonicalDir = targetDir.canonicalFile
        context.contentResolver.query(childrenUri, projection, null, null, null)?.use { cursor ->
            val idIdx = cursor.getColumnIndexOrThrow(DocumentsContract.Document.COLUMN_DOCUMENT_ID)
            val nameIdx = cursor.getColumnIndexOrThrow(DocumentsContract.Document.COLUMN_DISPLAY_NAME)
            val mimeIdx = cursor.getColumnIndexOrThrow(DocumentsContract.Document.COLUMN_MIME_TYPE)

            while (cursor.moveToNext()) {
                val docId = cursor.getString(idIdx) ?: continue
                val rawName = cursor.getString(nameIdx) ?: continue
                val mime = cursor.getString(mimeIdx) ?: ""

                val safeName = sanitizeChildName(rawName) ?: continue
                val childTarget = File(canonicalDir, safeName)
                if (!childTarget.canonicalFile.path.startsWith(canonicalDir.path + File.separator)) {
                    continue
                }

                if (mime == DocumentsContract.Document.MIME_TYPE_DIR) {
                    if (childTarget.mkdirs() || childTarget.isDirectory) {
                        copyChildrenRecursive(context, treeUri, docId, childTarget)
                    }
                } else {
                    val fileUri = DocumentsContract.buildDocumentUriUsingTree(treeUri, docId)
                    context.contentResolver.openInputStream(fileUri)?.use { input ->
                        childTarget.outputStream().use { output ->
                            input.copyTo(output)
                        }
                    }
                }
            }
        }
    }

    private fun sanitizeChildName(name: String): String? {
        if (name == "." || name == ".." || name.isBlank()) return null
        val cleaned = name.replace('/', '_').replace('\\', '_')
        return cleaned.takeIf { it != "." && it != ".." && it.isNotBlank() }
    }

    private fun sha256Prefix(value: String): String {
        val digest = MessageDigest.getInstance("SHA-256").digest(value.toByteArray())
        return digest.take(8).joinToString("") { "%02x".format(it) }
    }
}
