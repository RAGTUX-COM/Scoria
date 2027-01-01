package cc.scoria.mobile.ui

import android.text.format.Formatter
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.AudioFile
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material.icons.outlined.CreateNewFolder
import androidx.compose.material.icons.outlined.Dashboard
import androidx.compose.material.icons.outlined.Description
import androidx.compose.material.icons.outlined.Folder
import androidx.compose.material.icons.outlined.History
import androidx.compose.material.icons.outlined.Image
import androidx.compose.material.icons.outlined.Info
import androidx.compose.material.icons.outlined.InsertDriveFile
import androidx.compose.material.icons.outlined.KeyboardArrowDown
import androidx.compose.material.icons.outlined.KeyboardArrowRight
import androidx.compose.material.icons.outlined.LocalFireDepartment
import androidx.compose.material.icons.outlined.MoreVert
import androidx.compose.material.icons.outlined.PictureAsPdf
import androidx.compose.material.icons.outlined.Refresh
import androidx.compose.material.icons.outlined.Search
import androidx.compose.material.icons.outlined.TableChart
import androidx.compose.material.icons.outlined.VideoFile
import androidx.compose.material.icons.outlined.WarningAmber
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import cc.scoria.mobile.FileEntry
import cc.scoria.mobile.ScoriaBridge
import cc.scoria.mobile.VaultInfo
import cc.scoria.mobile.VaultTreeNode
import cc.scoria.mobile.VaultUiState

@Composable
fun ScoriaAppScreen(
    state: VaultUiState,
    onPickVault: () -> Unit,
    onReopenLastVault: () -> Unit,
    onRefresh: () -> Unit,
    onCloseVault: () -> Unit,
    onSearchQueryChange: (String) -> Unit,
    onToggleFolder: (String) -> Unit,
    onSelectFile: (FileEntry?) -> Unit,
) {
    val info = state.sessionInfo
    if (info == null) {
        WelcomeVaultScreen(
            state = state,
            onPickVault = onPickVault,
            onReopenLastVault = onReopenLastVault,
        )
    } else {
        VaultBrowserScreen(
            state = state,
            info = info,
            onPickAnotherVault = onPickVault,
            onRefresh = onRefresh,
            onCloseVault = onCloseVault,
            onSearchQueryChange = onSearchQueryChange,
            onToggleFolder = onToggleFolder,
            onSelectFile = onSelectFile,
        )
    }

    state.selectedFile?.let { entry ->
        FileMetadataBottomSheet(
            entry = entry,
            onDismiss = { onSelectFile(null) },
        )
    }
}

@Composable
private fun WelcomeVaultScreen(
    state: VaultUiState,
    onPickVault: () -> Unit,
    onReopenLastVault: () -> Unit,
) {
    Scaffold { innerPadding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(innerPadding)
                .padding(24.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.SpaceBetween,
        ) {
            Spacer(modifier = Modifier.height(12.dp))

            Column(
                horizontalAlignment = Alignment.CenterHorizontally,
                modifier = Modifier.widthIn(max = 380.dp),
            ) {
                Icon(
                    imageVector = Icons.Outlined.LocalFireDepartment,
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.primary,
                    modifier = Modifier.size(56.dp),
                )
                Spacer(modifier = Modifier.height(12.dp))
                Text(
                    text = "Scoria",
                    style = MaterialTheme.typography.headlineLarge,
                    fontWeight = FontWeight.Bold,
                )
                Spacer(modifier = Modifier.height(8.dp))
                Text(
                    text = "Open an existing Obsidian or Scoria vault folder using Android Storage Access Framework to browse its folders and notes.",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    textAlign = TextAlign.Center,
                )
                Spacer(modifier = Modifier.height(24.dp))
                Button(
                    onClick = onPickVault,
                    enabled = !state.isLoading,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Icon(Icons.Outlined.CreateNewFolder, contentDescription = null)
                    Spacer(modifier = Modifier.width(8.dp))
                    Text("Open Vault Folder")
                }

                state.recentVaultName?.let { recent ->
                    Spacer(modifier = Modifier.height(12.dp))
                    OutlinedButton(
                        onClick = onReopenLastVault,
                        enabled = !state.isLoading,
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Icon(Icons.Outlined.History, contentDescription = null)
                        Spacer(modifier = Modifier.width(8.dp))
                        Text("Reopen \"$recent\"")
                    }
                }

                if (state.isLoading) {
                    Spacer(modifier = Modifier.height(16.dp))
                    CircularProgressIndicator(modifier = Modifier.size(28.dp))
                }

                state.errorMessage?.let { error ->
                    Spacer(modifier = Modifier.height(16.dp))
                    ErrorCallout(error)
                }
            }

            Text(
                text = "scoria-mobile v${ScoriaBridge.version}",
                style = MaterialTheme.typography.labelSmall.copy(fontFamily = FontFamily.Monospace),
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun VaultBrowserScreen(
    state: VaultUiState,
    info: VaultInfo,
    onPickAnotherVault: () -> Unit,
    onRefresh: () -> Unit,
    onCloseVault: () -> Unit,
    onSearchQueryChange: (String) -> Unit,
    onToggleFolder: (String) -> Unit,
    onSelectFile: (FileEntry) -> Unit,
) {
    var menuExpanded by remember { mutableStateOf(false) }

    Scaffold(
        topBar = {
            TopAppBar(
                title = {
                    Text(
                        text = info.name,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                },
                actions = {
                    IconButton(onClick = onRefresh, enabled = !state.isLoading) {
                        Icon(Icons.Outlined.Refresh, contentDescription = "Refresh vault")
                    }
                    IconButton(onClick = { menuExpanded = true }) {
                        Icon(Icons.Outlined.MoreVert, contentDescription = "Vault actions")
                    }
                    DropdownMenu(
                        expanded = menuExpanded,
                        onDismissRequest = { menuExpanded = false },
                    ) {
                        DropdownMenuItem(
                            text = { Text("Open Another Vault...") },
                            leadingIcon = { Icon(Icons.Outlined.CreateNewFolder, null) },
                            onClick = {
                                menuExpanded = false
                                onPickAnotherVault()
                            },
                        )
                        DropdownMenuItem(
                            text = { Text("Refresh Vault") },
                            leadingIcon = { Icon(Icons.Outlined.Refresh, null) },
                            onClick = {
                                menuExpanded = false
                                onRefresh()
                            },
                        )
                        HorizontalDivider()
                        DropdownMenuItem(
                            text = { Text("Close Vault") },
                            leadingIcon = { Icon(Icons.Outlined.Close, null) },
                            onClick = {
                                menuExpanded = false
                                onCloseVault()
                            },
                        )
                    }
                },
            )
        },
    ) { innerPadding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(innerPadding),
        ) {
            if (state.isLoading) {
                LinearProgressIndicator(modifier = Modifier.fillMaxWidth())
            }

            OutlinedTextField(
                value = state.searchQuery,
                onValueChange = onSearchQueryChange,
                placeholder = { Text("Filter files and folders") },
                leadingIcon = { Icon(Icons.Outlined.Search, contentDescription = null) },
                trailingIcon = {
                    if (state.searchQuery.isNotEmpty()) {
                        IconButton(onClick = { onSearchQueryChange("") }) {
                            Icon(Icons.Outlined.Close, contentDescription = "Clear filter")
                        }
                    }
                },
                singleLine = true,
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp, vertical = 8.dp),
            )

            LazyColumn(
                modifier = Modifier.fillMaxSize(),
                contentPadding = PaddingValues(bottom = 24.dp),
            ) {
                state.errorMessage?.let { error ->
                    item(key = "error") {
                        ErrorCallout(
                            message = error,
                            modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
                        )
                    }
                }

                item(key = "summary") {
                    VaultSummaryCard(
                        info = info,
                        isSafSnapshot = state.isSafSnapshot,
                        modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
                    )
                }

                if (state.isSearching) {
                    val folders = state.filteredFolders
                    val files = state.filteredFiles
                    if (folders.isNotEmpty()) {
                        item(key = "matching-folders-header") {
                            SectionHeader("Matching Folders (${folders.size})")
                        }
                        items(folders, key = { "search-folder:$it" }) { folder ->
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(horizontal = 16.dp, vertical = 10.dp),
                            ) {
                                Icon(Icons.Outlined.Folder, contentDescription = null)
                                Spacer(modifier = Modifier.width(12.dp))
                                Text(folder, style = MaterialTheme.typography.bodyMedium)
                            }
                        }
                    }

                    item(key = "matching-files-header") {
                        SectionHeader("Matching Files (${files.size})")
                    }

                    if (files.isEmpty()) {
                        item(key = "no-matches") {
                            Text(
                                text = "No matching files.",
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
                            )
                        }
                    } else {
                        items(files, key = { "search-file:${it.path}" }) { entry ->
                            FileRow(
                                entry = entry,
                                subtitle = entry.parentFolder.ifEmpty { "/" },
                                depth = 0,
                                onClick = { onSelectFile(entry) },
                            )
                        }
                    }
                } else {
                    val visibleRows = flattenVisibleTree(state.treeNodes, state.expandedFolders, depth = 0)
                    item(key = "files-header") {
                        SectionHeader("Files")
                    }
                    if (visibleRows.isEmpty()) {
                        item(key = "empty-vault") {
                            Text(
                                text = "This vault has no visible folders or files.",
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
                            )
                        }
                    } else {
                        items(visibleRows, key = { it.node.id }) { row ->
                            when (val node = row.node) {
                                is VaultTreeNode.FolderNode -> {
                                    val expanded = node.path in state.expandedFolders
                                    FolderRow(
                                        folder = node,
                                        depth = row.depth,
                                        expanded = expanded,
                                        onToggle = { onToggleFolder(node.path) },
                                    )
                                }
                                is VaultTreeNode.FileNode -> {
                                    FileRow(
                                        entry = node.entry,
                                        subtitle = null,
                                        depth = row.depth,
                                        onClick = { onSelectFile(node.entry) },
                                    )
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

private data class FlattenedTreeRow(
    val node: VaultTreeNode,
    val depth: Int,
)

private fun flattenVisibleTree(
    nodes: List<VaultTreeNode>,
    expandedFolders: Set<String>,
    depth: Int,
): List<FlattenedTreeRow> {
    val rows = mutableListOf<FlattenedTreeRow>()
    for (node in nodes) {
        rows.add(FlattenedTreeRow(node = node, depth = depth))
        if (node is VaultTreeNode.FolderNode && node.path in expandedFolders) {
            rows.addAll(flattenVisibleTree(node.children, expandedFolders, depth + 1))
        }
    }
    return rows
}

@Composable
private fun VaultSummaryCard(
    info: VaultInfo,
    isSafSnapshot: Boolean,
    modifier: Modifier = Modifier,
) {
    Card(
        colors = CardDefaults.cardColors(
            containerColor = MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.45f),
        ),
        modifier = modifier.fillMaxWidth(),
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 16.dp, vertical = 12.dp),
        ) {
            MetricColumn("Notes", info.noteCount)
            MetricColumn("Files", info.fileCount)
            MetricColumn("Folders", info.folderCount)
            Column(horizontalAlignment = Alignment.End) {
                Text(
                    text = info.configDir,
                    style = MaterialTheme.typography.labelMedium.copy(fontFamily = FontFamily.Monospace),
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                if (isSafSnapshot) {
                    Text(
                        text = "SAF read-only",
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
        }
    }
}

@Composable
private fun MetricColumn(label: String, value: Int) {
    Column {
        Text(
            text = value.toString(),
            style = MaterialTheme.typography.titleMedium,
            fontWeight = FontWeight.SemiBold,
        )
        Text(
            text = label,
            style = MaterialTheme.typography.labelSmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

@Composable
private fun SectionHeader(title: String) {
    Text(
        text = title,
        style = MaterialTheme.typography.labelLarge,
        color = MaterialTheme.colorScheme.primary,
        modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
    )
}

@Composable
private fun FolderRow(
    folder: VaultTreeNode.FolderNode,
    depth: Int,
    expanded: Boolean,
    onToggle: () -> Unit,
) {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClick = onToggle)
            .padding(start = (16 + depth * 16).dp, end = 16.dp, top = 10.dp, bottom = 10.dp),
    ) {
        Icon(
            imageVector = if (expanded) Icons.Outlined.KeyboardArrowDown else Icons.Outlined.KeyboardArrowRight,
            contentDescription = null,
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.size(18.dp),
        )
        Spacer(modifier = Modifier.width(6.dp))
        Icon(
            imageVector = Icons.Outlined.Folder,
            contentDescription = null,
            tint = MaterialTheme.colorScheme.onSurface,
        )
        Spacer(modifier = Modifier.width(12.dp))
        Text(
            text = folder.name,
            style = MaterialTheme.typography.bodyLarge,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
        if (folder.totalFiles > 0) {
            Text(
                text = folder.totalFiles.toString(),
                style = MaterialTheme.typography.labelMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

@Composable
private fun FileRow(
    entry: FileEntry,
    subtitle: String?,
    depth: Int,
    onClick: () -> Unit,
) {
    val context = LocalContext.current
    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
            .padding(start = (16 + depth * 16).dp, end = 16.dp, top = 10.dp, bottom = 10.dp),
    ) {
        Icon(
            imageVector = iconForKind(entry.kind),
            contentDescription = null,
            tint = MaterialTheme.colorScheme.primary,
            modifier = Modifier.size(20.dp),
        )
        Spacer(modifier = Modifier.width(12.dp))
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = entry.name,
                style = MaterialTheme.typography.bodyLarge,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            subtitle?.let {
                Text(
                    text = it,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        Spacer(modifier = Modifier.width(8.dp))
        Text(
            text = Formatter.formatShortFileSize(context, entry.size),
            style = MaterialTheme.typography.labelSmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun FileMetadataBottomSheet(
    entry: FileEntry,
    onDismiss: () -> Unit,
) {
    val context = LocalContext.current
    ModalBottomSheet(onDismissRequest = onDismiss) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 24.dp)
                .padding(bottom = 32.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text(
                text = entry.name,
                style = MaterialTheme.typography.titleLarge,
                fontWeight = FontWeight.SemiBold,
            )
            MetadataLine("Path", entry.path)
            MetadataLine("Type", entry.kind)
            MetadataLine("Size", Formatter.formatShortFileSize(context, entry.size))
            HorizontalDivider(modifier = Modifier.padding(vertical = 4.dp))
            Row(verticalAlignment = Alignment.Top) {
                Icon(
                    imageVector = Icons.Outlined.Info,
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.size(18.dp),
                )
                Spacer(modifier = Modifier.width(8.dp))
                Text(
                    text = "PR 4c scope: read-only vault opener and file browser. Markdown reading and editing follow in the next incremental PRs.",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
    }
}

@Composable
private fun MetadataLine(label: String, value: String) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Text(
            text = label,
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Spacer(modifier = Modifier.width(16.dp))
        Text(
            text = value,
            style = MaterialTheme.typography.bodyMedium,
            textAlign = TextAlign.End,
        )
    }
}

@Composable
private fun ErrorCallout(
    message: String,
    modifier: Modifier = Modifier,
) {
    Surface(
        color = MaterialTheme.colorScheme.errorContainer,
        shape = RoundedCornerShape(12.dp),
        modifier = modifier.fillMaxWidth(),
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            modifier = Modifier.padding(12.dp),
        ) {
            Icon(
                imageVector = Icons.Outlined.WarningAmber,
                contentDescription = null,
                tint = MaterialTheme.colorScheme.onErrorContainer,
            )
            Spacer(modifier = Modifier.width(10.dp))
            Text(
                text = message,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onErrorContainer,
            )
        }
    }
}

private fun iconForKind(kind: String): ImageVector = when (kind) {
    "markdown" -> Icons.Outlined.Description
    "canvas" -> Icons.Outlined.Dashboard
    "base" -> Icons.Outlined.TableChart
    "image" -> Icons.Outlined.Image
    "pdf" -> Icons.Outlined.PictureAsPdf
    "audio" -> Icons.Outlined.AudioFile
    "video" -> Icons.Outlined.VideoFile
    else -> Icons.Outlined.InsertDriveFile
}
