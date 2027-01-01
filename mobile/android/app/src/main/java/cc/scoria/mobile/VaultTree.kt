package cc.scoria.mobile

sealed interface VaultTreeNode {
    val id: String

    data class FolderNode(
        val path: String,
        val name: String,
        val children: List<VaultTreeNode>,
        val totalFiles: Int,
    ) : VaultTreeNode {
        override val id: String = "folder:$path"
    }

    data class FileNode(
        val entry: FileEntry,
    ) : VaultTreeNode {
        override val id: String = "file:${entry.path}"
    }
}

object VaultTreeBuilder {
    private class MutableFolder(
        val path: String,
        val name: String,
    ) {
        val subfolderOrder = mutableListOf<String>()
        val subfolders = linkedMapOf<String, MutableFolder>()
        val files = mutableListOf<FileEntry>()

        fun freezeChildren(sortOrder: FileSortOrder): List<VaultTreeNode> {
            val childFolders = sortedSubfolders(sortOrder)
            val sortedFiles = sortFiles(files, sortOrder)
            return childFolders + sortedFiles.map { VaultTreeNode.FileNode(it) }
        }

        fun freeze(sortOrder: FileSortOrder): VaultTreeNode.FolderNode {
            val childFolders = sortedSubfolders(sortOrder)
            val sortedFiles = sortFiles(files, sortOrder)
            val descendantFiles = sortedFiles.size + childFolders.sumOf { it.totalFiles }
            val children = childFolders + sortedFiles.map { VaultTreeNode.FileNode(it) }
            return VaultTreeNode.FolderNode(
                path = path,
                name = name,
                children = children,
                totalFiles = descendantFiles,
            )
        }

        private fun sortedSubfolders(sortOrder: FileSortOrder): List<VaultTreeNode.FolderNode> {
            val mapped = subfolderOrder.mapNotNull { key -> subfolders[key]?.freeze(sortOrder) }
            return when (sortOrder) {
                FileSortOrder.NAME_DESC -> mapped.sortedByDescending { it.name.lowercase() }
                else -> mapped.sortedBy { it.name.lowercase() }
            }
        }

        private fun sortFiles(items: List<FileEntry>, sortOrder: FileSortOrder): List<FileEntry> {
            return when (sortOrder) {
                FileSortOrder.NAME_ASC -> items.sortedBy { it.name.lowercase() }
                FileSortOrder.NAME_DESC -> items.sortedByDescending { it.name.lowercase() }
                FileSortOrder.MODIFIED_DESC -> items.sortedWith(
                    compareByDescending<FileEntry> { it.mtimeMs }.thenBy { it.name.lowercase() },
                )
                FileSortOrder.MODIFIED_ASC -> items.sortedWith(
                    compareBy<FileEntry> { it.mtimeMs }.thenBy { it.name.lowercase() },
                )
            }
        }
    }

    fun build(
        listing: VaultListing,
        sortOrder: FileSortOrder = FileSortOrder.NAME_ASC,
    ): List<VaultTreeNode> {
        val root = MutableFolder(path = "", name = "")

        fun ensureFolder(path: String): MutableFolder {
            val trimmed = path.trim('/')
            if (trimmed.isEmpty()) return root

            var current = root
            var accumulated = ""
            for (component in trimmed.split('/')) {
                if (component.isEmpty()) continue
                accumulated = if (accumulated.isEmpty()) component else "$accumulated/$component"
                val existing = current.subfolders[accumulated]
                if (existing != null) {
                    current = existing
                } else {
                    val created = MutableFolder(path = accumulated, name = component)
                    current.subfolderOrder.add(accumulated)
                    current.subfolders[accumulated] = created
                    current = created
                }
            }
            return current
        }

        for (folder in listing.folders) {
            ensureFolder(folder)
        }

        for (entry in listing.files) {
            ensureFolder(entry.parentFolder).files.add(entry)
        }

        return root.freezeChildren(sortOrder)
    }
}
