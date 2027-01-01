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

        fun freezeChildren(): List<VaultTreeNode> {
            val childFolders = subfolderOrder.mapNotNull { key -> subfolders[key]?.freeze() }
            return childFolders + files.map { VaultTreeNode.FileNode(it) }
        }

        fun freeze(): VaultTreeNode.FolderNode {
            val childFolders = subfolderOrder.mapNotNull { key -> subfolders[key]?.freeze() }
            val descendantFiles = files.size + childFolders.sumOf { it.totalFiles }
            val children = childFolders + files.map { VaultTreeNode.FileNode(it) }
            return VaultTreeNode.FolderNode(
                path = path,
                name = name,
                children = children,
                totalFiles = descendantFiles,
            )
        }
    }

    fun build(listing: VaultListing): List<VaultTreeNode> {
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

        return root.freezeChildren()
    }
}
