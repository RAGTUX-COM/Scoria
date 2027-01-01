package cc.scoria.mobile.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.AddCircleOutline
import androidx.compose.material.icons.outlined.ArrowBack
import androidx.compose.material.icons.outlined.Bookmark
import androidx.compose.material.icons.outlined.BookmarkBorder
import androidx.compose.material.icons.outlined.CallMerge
import androidx.compose.material.icons.outlined.CheckBox
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material.icons.outlined.ContentCopy
import androidx.compose.material.icons.outlined.DeleteOutline
import androidx.compose.material.icons.outlined.Description
import androidx.compose.material.icons.outlined.Edit
import androidx.compose.material.icons.outlined.Event
import androidx.compose.material.icons.outlined.FileCopy
import androidx.compose.material.icons.outlined.Folder
import androidx.compose.material.icons.outlined.FormatListBulleted
import androidx.compose.material.icons.outlined.HelpOutline
import androidx.compose.material.icons.outlined.History
import androidx.compose.material.icons.outlined.Hub
import androidx.compose.material.icons.outlined.KeyboardArrowDown
import androidx.compose.material.icons.outlined.KeyboardArrowRight
import androidx.compose.material.icons.outlined.Language
import androidx.compose.material.icons.outlined.Link
import androidx.compose.material.icons.outlined.NoteAdd
import androidx.compose.material.icons.outlined.Notes
import androidx.compose.material.icons.outlined.Numbers
import androidx.compose.material.icons.outlined.PushPin
import androidx.compose.material.icons.outlined.Schedule
import androidx.compose.material.icons.outlined.Search
import androidx.compose.material.icons.outlined.Share
import androidx.compose.material.icons.outlined.Tag
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.sp
import kotlin.math.roundToInt
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import cc.scoria.mobile.BookmarkEntry
import cc.scoria.mobile.CommandItem
import cc.scoria.mobile.FileEntry
import cc.scoria.mobile.MarkdownHtmlBuilder
import cc.scoria.mobile.QuickSwitchHit
import cc.scoria.mobile.SearchHit
import cc.scoria.mobile.VaultPropertyEntry
import cc.scoria.mobile.VaultTagEntry

@Composable
fun DrawerSearchPane(
    query: String,
    hits: List<SearchHit>,
    error: String?,
    onQueryChange: (String) -> Unit,
    onOpenPath: (String) -> Unit,
) {
    Column(modifier = Modifier.fillMaxSize()) {
        OutlinedTextField(
            value = query,
            onValueChange = onQueryChange,
            placeholder = { Text("Search vault (tag:#x, path:dir)") },
            leadingIcon = { Icon(Icons.Outlined.Search, contentDescription = null) },
            trailingIcon = {
                if (query.isNotEmpty()) {
                    IconButton(onClick = { onQueryChange("") }) {
                        Icon(Icons.Outlined.Close, contentDescription = "Clear search")
                    }
                }
            },
            singleLine = true,
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 12.dp, vertical = 6.dp),
        )

        HorizontalDivider(modifier = Modifier.padding(top = 4.dp))

        error?.let {
            Text(
                text = it,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.error,
                modifier = Modifier.padding(12.dp),
            )
        }

        LazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(12.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            if (query.trim().isEmpty()) {
                item {
                    Text(
                        text = "Supports Obsidian search grammar: tag:, path:, file:, line:, -exclude, and /regex/.",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            } else if (hits.isEmpty() && error == null) {
                item {
                    Text(
                        text = "No matches found.",
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            } else {
                items(hits, key = { it.path }) { hit ->
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable { onOpenPath(hit.path) }
                            .padding(vertical = 4.dp),
                    ) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.SpaceBetween,
                        ) {
                            Text(
                                text = MarkdownHtmlBuilder.displayTitle(hit.path),
                                style = MaterialTheme.typography.titleSmall,
                                fontWeight = FontWeight.SemiBold,
                            )
                            Text(
                                text = hit.matchCount.toString(),
                                style = MaterialTheme.typography.labelSmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                        Spacer(modifier = Modifier.height(4.dp))
                        hit.lines.forEach { line ->
                            HighlightedSnippet(
                                snippet = line.snippet,
                                ranges = line.ranges,
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(vertical = 2.dp),
                            )
                        }
                        HorizontalDivider(modifier = Modifier.padding(top = 8.dp))
                    }
                }
            }
        }
    }
}

@Composable
private fun HighlightedSnippet(
    snippet: String,
    ranges: List<List<Int>>,
    modifier: Modifier = Modifier,
) {
    val highlightColor = MaterialTheme.colorScheme.primary.copy(alpha = 0.24f)
    val bytes = remember(snippet) { snippet.encodeToByteArray() }
    val annotated = remember(snippet, ranges, highlightColor) {
        buildAnnotatedString {
            append(snippet)
            for (pair in ranges) {
                if (pair.size != 2) continue
                val startByte = pair[0].coerceIn(0, bytes.size)
                val endByte = pair[1].coerceIn(startByte, bytes.size)
                if (startByte < endByte) {
                    val startChar = bytes.copyOfRange(0, startByte).decodeToString().length
                    val matchChars = bytes.copyOfRange(startByte, endByte).decodeToString().length
                    addStyle(
                        SpanStyle(background = highlightColor, fontWeight = FontWeight.SemiBold),
                        startChar.coerceIn(0, snippet.length),
                        (startChar + matchChars).coerceIn(0, snippet.length),
                    )
                }
            }
        }
    }
    Text(
        text = annotated,
        style = MaterialTheme.typography.bodySmall,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = modifier,
    )
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun QuickSwitcherBottomSheet(
    query: String,
    hits: List<QuickSwitchHit>,
    allFiles: List<FileEntry>,
    onQueryChange: (String) -> Unit,
    onOpenNote: (String) -> Unit,
    onSelectNonMarkdown: (FileEntry) -> Unit,
    onCreateNote: (String) -> Unit,
    onDismiss: () -> Unit,
) {
    val trimmed = query.trim()
    val targetPath = if (trimmed.endsWith(".md")) trimmed else "$trimmed.md"
    val hasExact = trimmed.isEmpty() || hits.any { it.path.equals(targetPath, ignoreCase = true) }

    ModalBottomSheet(onDismissRequest = onDismiss) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 16.dp)
                .padding(bottom = 24.dp),
        ) {
            Text(
                text = "Quick Switcher",
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.SemiBold,
            )
            Spacer(modifier = Modifier.height(8.dp))
            OutlinedTextField(
                value = query,
                onValueChange = onQueryChange,
                placeholder = { Text("Find or create a note...") },
                leadingIcon = { Icon(Icons.Outlined.Search, contentDescription = null) },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
            Spacer(modifier = Modifier.height(8.dp))
            LazyColumn(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(340.dp),
            ) {
                if (trimmed.isNotEmpty() && !hasExact) {
                    item(key = "create-note") {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            modifier = Modifier
                                .fillMaxWidth()
                                .clickable { onCreateNote(trimmed) }
                                .padding(vertical = 12.dp),
                        ) {
                            Icon(
                                Icons.Outlined.AddCircleOutline,
                                contentDescription = null,
                                tint = MaterialTheme.colorScheme.primary,
                            )
                            Spacer(modifier = Modifier.width(10.dp))
                            Text(
                                text = "Create \"$trimmed\"",
                                color = MaterialTheme.colorScheme.primary,
                                fontWeight = FontWeight.Medium,
                            )
                        }
                    }
                }
                items(hits, key = { it.path }) { hit ->
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable {
                                if (hit.kind == "markdown") {
                                    onOpenNote(hit.path)
                                    onDismiss()
                                } else {
                                    allFiles.firstOrNull { it.path == hit.path }?.let {
                                        onSelectNonMarkdown(it)
                                        onDismiss()
                                    }
                                }
                            }
                            .padding(vertical = 10.dp),
                    ) {
                        Text(
                            text = MarkdownHtmlBuilder.displayTitle(hit.path),
                            style = MaterialTheme.typography.bodyLarge,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Text(
                            text = hit.path,
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }
        }
    }
}

@Composable
fun CommandPaletteOverlay(
    query: String,
    items: List<CommandItem>,
    onQueryChange: (String) -> Unit,
    onExecuteCommand: (CommandItem) -> Unit,
    onDismiss: () -> Unit,
) {
    val focusRequester = remember { FocusRequester() }
    val keyboardController = LocalSoftwareKeyboardController.current
    val listState = rememberLazyListState()

    BackHandler(onBack = onDismiss)

    LaunchedEffect(Unit) {
        focusRequester.requestFocus()
        keyboardController?.show()
    }

    LaunchedEffect(items.firstOrNull()?.id) {
        if (items.isNotEmpty()) {
            listState.scrollToItem(0)
        }
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(Color.Black.copy(alpha = 0.45f))
            .clickable(
                interactionSource = remember { MutableInteractionSource() },
                indication = null,
            ) {
                keyboardController?.hide()
                onDismiss()
            },
    ) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .windowInsetsPadding(WindowInsets.safeDrawing)
                .imePadding()
                .padding(start = 14.dp, top = 58.dp, end = 14.dp, bottom = 10.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Surface(
                shape = RoundedCornerShape(24.dp),
                color = MaterialTheme.colorScheme.surfaceContainerHigh.copy(alpha = 0.96f),
                border = BorderStroke(
                    0.75.dp,
                    MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.5f),
                ),
                shadowElevation = 12.dp,
                modifier = Modifier
                    .fillMaxWidth()
                    .weight(1f)
                    .clickable(
                        interactionSource = remember { MutableInteractionSource() },
                        indication = null,
                        onClick = {},
                    ),
            ) {
                LazyColumn(
                    state = listState,
                    contentPadding = PaddingValues(8.dp),
                    verticalArrangement = Arrangement.spacedBy(2.dp),
                    modifier = Modifier.fillMaxSize(),
                ) {
                    if (items.isEmpty()) {
                        item(key = "empty") {
                            Text(
                                text = "No matching commands.",
                                style = MaterialTheme.typography.bodyMedium,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                modifier = Modifier.padding(horizontal = 14.dp, vertical = 12.dp),
                            )
                        }
                    } else {
                        itemsIndexed(items, key = { _, cmd -> cmd.id }) { index, cmd ->
                            val highlighted = index == 0
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(14.dp))
                                    .background(
                                        if (highlighted) {
                                            MaterialTheme.colorScheme.onSurface.copy(alpha = 0.10f)
                                        } else {
                                            Color.Transparent
                                        },
                                    )
                                    .clickable {
                                        keyboardController?.hide()
                                        onExecuteCommand(cmd)
                                    }
                                    .padding(horizontal = 14.dp, vertical = 12.dp),
                            ) {
                                if (cmd.pinned) {
                                    Icon(
                                        Icons.Outlined.PushPin,
                                        contentDescription = "Pinned",
                                        tint = MaterialTheme.colorScheme.primary,
                                        modifier = Modifier.size(15.dp),
                                    )
                                    Spacer(modifier = Modifier.width(8.dp))
                                }
                                Text(
                                    text = cmd.name,
                                    style = MaterialTheme.typography.bodyLarge,
                                    color = MaterialTheme.colorScheme.onSurface,
                                    modifier = Modifier.weight(1f),
                                )
                                cmd.hotkey?.let { hotkey ->
                                    Spacer(modifier = Modifier.width(8.dp))
                                    Surface(
                                        shape = RoundedCornerShape(6.dp),
                                        color = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.08f),
                                    ) {
                                        Text(
                                            text = hotkey,
                                            style = MaterialTheme.typography.labelSmall.copy(
                                                fontFamily = FontFamily.Monospace,
                                            ),
                                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                                            modifier = Modifier.padding(horizontal = 6.dp, vertical = 3.dp),
                                        )
                                    }
                                }
                            }
                        }
                    }
                }
            }

            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
                modifier = Modifier.fillMaxWidth(),
            ) {
                Surface(
                    shape = CircleShape,
                    color = MaterialTheme.colorScheme.surfaceContainerHigh.copy(alpha = 0.96f),
                    border = BorderStroke(
                        0.75.dp,
                        MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.55f),
                    ),
                    modifier = Modifier
                        .weight(1f)
                        .height(48.dp),
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier
                            .fillMaxSize()
                            .padding(horizontal = 14.dp),
                    ) {
                        Icon(
                            Icons.Outlined.Search,
                            contentDescription = null,
                            tint = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier.size(18.dp),
                        )
                        Spacer(modifier = Modifier.width(8.dp))
                        Box(
                            contentAlignment = Alignment.CenterStart,
                            modifier = Modifier.weight(1f),
                        ) {
                            if (query.isEmpty()) {
                                Text(
                                    text = "Select a command...",
                                    style = MaterialTheme.typography.bodyLarge,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                            BasicTextField(
                                value = query,
                                onValueChange = onQueryChange,
                                singleLine = true,
                                textStyle = TextStyle(
                                    color = MaterialTheme.colorScheme.onSurface,
                                    fontSize = 16.sp,
                                ),
                                cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
                                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Go),
                                keyboardActions = KeyboardActions(
                                    onGo = {
                                        items.firstOrNull()?.let {
                                            keyboardController?.hide()
                                            onExecuteCommand(it)
                                        }
                                    },
                                ),
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .focusRequester(focusRequester),
                            )
                        }
                        if (query.isNotEmpty()) {
                            IconButton(
                                onClick = { onQueryChange("") },
                                modifier = Modifier.size(28.dp),
                            ) {
                                Icon(
                                    Icons.Outlined.Close,
                                    contentDescription = "Clear command search",
                                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                                    modifier = Modifier.size(16.dp),
                                )
                            }
                        }
                    }
                }

                Surface(
                    shape = CircleShape,
                    color = MaterialTheme.colorScheme.surfaceContainerHigh.copy(alpha = 0.96f),
                    border = BorderStroke(
                        0.75.dp,
                        MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.55f),
                    ),
                    modifier = Modifier
                        .size(48.dp)
                        .clip(CircleShape)
                        .clickable {
                            keyboardController?.hide()
                            onDismiss()
                        },
                ) {
                    Box(contentAlignment = Alignment.Center) {
                        Icon(
                            Icons.Outlined.Close,
                            contentDescription = "Close command palette",
                            tint = MaterialTheme.colorScheme.onSurface,
                            modifier = Modifier.size(18.dp),
                        )
                    }
                }
            }
        }
    }
}

@Composable
fun NewNoteAlertDialog(
    onCreate: (String) -> Unit,
    onDismiss: () -> Unit,
) {
    var title by remember { mutableStateOf("") }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("New Note") },
        text = {
            OutlinedTextField(
                value = title,
                onValueChange = { title = it },
                placeholder = { Text("Note title or path") },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
        },
        confirmButton = {
            TextButton(
                onClick = { onCreate(title) },
                enabled = title.trim().isNotEmpty(),
            ) {
                Text("Create")
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text("Cancel")
            }
        },
    )
}

@Composable
fun NewFolderAlertDialog(
    onCreate: (String) -> Unit,
    onDismiss: () -> Unit,
) {
    var path by remember { mutableStateOf("") }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("New Folder") },
        text = {
            OutlinedTextField(
                value = path,
                onValueChange = { path = it },
                placeholder = { Text("Folder name or path") },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
        },
        confirmButton = {
            TextButton(
                onClick = { onCreate(path) },
                enabled = path.trim().isNotEmpty(),
            ) {
                Text("Create")
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text("Cancel")
            }
        },
    )
}

@Composable
fun DrawerBookmarksPane(
    bookmarks: List<BookmarkEntry>,
    activeNotePath: String?,
    onToggleActiveNoteBookmark: () -> Unit,
    onOpenNoteWithHeading: (String, String?) -> Unit,
    onExpandAndOpenFolder: (String) -> Unit,
    onRunSearchQuery: (String) -> Unit,
) {
    val uriHandler = LocalUriHandler.current
    val isActiveBookmarked = activeNotePath != null && bookmarks.any {
        it.kind == "file" &&
            it.subpath == null &&
            it.path.equals(activeNotePath, ignoreCase = true)
    }

    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(12.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        if (activeNotePath != null) {
            item(key = "toggle-active-bookmark") {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier
                        .fillMaxWidth()
                        .clickable(onClick = onToggleActiveNoteBookmark)
                        .padding(horizontal = 8.dp, vertical = 10.dp),
                ) {
                    Icon(
                        imageVector = if (isActiveBookmarked) Icons.Outlined.Bookmark else Icons.Outlined.BookmarkBorder,
                        contentDescription = null,
                        tint = MaterialTheme.colorScheme.primary,
                        modifier = Modifier.size(18.dp),
                    )
                    Spacer(modifier = Modifier.width(10.dp))
                    Text(
                        text = if (isActiveBookmarked) "Remove current note bookmark" else "Bookmark current note",
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.primary,
                    )
                }
                HorizontalDivider(modifier = Modifier.padding(vertical = 4.dp))
            }
        }

        if (bookmarks.isEmpty()) {
            item(key = "empty-bookmarks") {
                Column(modifier = Modifier.padding(horizontal = 8.dp, vertical = 10.dp)) {
                    Text(
                        text = "No bookmarks",
                        style = MaterialTheme.typography.bodyMedium,
                        fontWeight = FontWeight.Medium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    Spacer(modifier = Modifier.height(4.dp))
                    Text(
                        text = "Bookmark the active note above or add bookmarks in .obsidian/bookmarks.json.",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
        } else {
            items(bookmarks.indices.toList(), key = { idx -> "bm-root-$idx" }) { idx ->
                BookmarkTreeItem(
                    item = bookmarks[idx],
                    depth = 0,
                    onClickBookmark = { entry ->
                        when (entry.kind) {
                            "file" -> {
                                val path = entry.path ?: return@BookmarkTreeItem
                                val heading = entry.subpath?.let { sub ->
                                    if (sub.startsWith("#") && !sub.startsWith("#^")) sub.drop(1) else null
                                }
                                onOpenNoteWithHeading(path, heading)
                            }
                            "folder" -> entry.path?.let(onExpandAndOpenFolder)
                            "search" -> entry.query?.let(onRunSearchQuery)
                            "url" -> entry.url?.let { raw -> runCatching { uriHandler.openUri(raw) } }
                        }
                    },
                )
            }
        }
    }
}

@Composable
private fun BookmarkTreeItem(
    item: BookmarkEntry,
    depth: Int,
    onClickBookmark: (BookmarkEntry) -> Unit,
) {
    var expanded by remember { mutableStateOf(true) }
    val indent = (depth * 14).dp

    if (item.kind == "group") {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            modifier = Modifier
                .fillMaxWidth()
                .clickable { expanded = !expanded }
                .padding(start = 8.dp + indent, end = 8.dp, top = 8.dp, bottom = 8.dp),
        ) {
            Icon(
                imageVector = if (expanded) Icons.Outlined.KeyboardArrowDown else Icons.Outlined.KeyboardArrowRight,
                contentDescription = null,
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.size(16.dp),
            )
            Spacer(modifier = Modifier.width(6.dp))
            Icon(
                imageVector = Icons.Outlined.Folder,
                contentDescription = null,
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.size(18.dp),
            )
            Spacer(modifier = Modifier.width(10.dp))
            Text(
                text = item.title.ifEmpty { "Group" },
                style = MaterialTheme.typography.bodyMedium,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        if (expanded) {
            item.items.forEach { child ->
                BookmarkTreeItem(
                    item = child,
                    depth = depth + 1,
                    onClickBookmark = onClickBookmark,
                )
            }
        }
    } else {
        val icon = when (item.kind) {
            "file" -> Icons.Outlined.Description
            "folder" -> Icons.Outlined.Folder
            "search" -> Icons.Outlined.Search
            "url" -> Icons.Outlined.Language
            "graph" -> Icons.Outlined.Hub
            else -> Icons.Outlined.BookmarkBorder
        }
        val detail = when (item.kind) {
            "file" -> item.path?.let { "$it${item.subpath ?: ""}" }
            "search" -> item.query
            "url" -> item.url
            else -> null
        }

        Row(
            verticalAlignment = Alignment.CenterVertically,
            modifier = Modifier
                .fillMaxWidth()
                .clickable { onClickBookmark(item) }
                .padding(start = 8.dp + indent, end = 8.dp, top = 8.dp, bottom = 8.dp),
        ) {
            Icon(
                imageVector = icon,
                contentDescription = null,
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.size(18.dp),
            )
            Spacer(modifier = Modifier.width(10.dp))
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = item.title,
                    style = MaterialTheme.typography.bodyMedium,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                if (!detail.isNullOrEmpty()) {
                    Text(
                        text = detail,
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        }
    }
}

@Composable
fun DrawerPropertiesPane(
    properties: List<VaultPropertyEntry>,
    onSelectProperty: (String) -> Unit,
) {
    var filter by remember { mutableStateOf("") }
    val filtered = remember(properties, filter) {
        val trimmed = filter.trim()
        if (trimmed.isEmpty()) properties else properties.filter { it.name.contains(trimmed, ignoreCase = true) }
    }

    Column(modifier = Modifier.fillMaxSize()) {
        OutlinedTextField(
            value = filter,
            onValueChange = { filter = it },
            placeholder = { Text("Filter properties") },
            leadingIcon = { Icon(Icons.Outlined.Search, contentDescription = null) },
            trailingIcon = {
                if (filter.isNotEmpty()) {
                    IconButton(onClick = { filter = "" }) {
                        Icon(Icons.Outlined.Close, contentDescription = "Clear filter")
                    }
                }
            },
            singleLine = true,
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 12.dp, vertical = 6.dp),
        )

        LazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp),
        ) {
            if (filtered.isEmpty()) {
                item(key = "empty-props") {
                    Text(
                        text = if (properties.isEmpty()) "No properties found in this vault." else "No matching properties.",
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.padding(12.dp),
                    )
                }
            } else {
                items(filtered, key = { it.name.lowercase() }) { prop ->
                    val icon = when (prop.valueType) {
                        "tags" -> Icons.Outlined.Tag
                        "number" -> Icons.Outlined.Numbers
                        "checkbox" -> Icons.Outlined.CheckBox
                        "date" -> Icons.Outlined.Event
                        "datetime" -> Icons.Outlined.Schedule
                        "multitext" -> Icons.Outlined.FormatListBulleted
                        "text", "aliases" -> Icons.Outlined.Notes
                        else -> Icons.Outlined.HelpOutline
                    }
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable { onSelectProperty(prop.name) }
                            .padding(horizontal = 10.dp, vertical = 10.dp),
                    ) {
                        Icon(
                            imageVector = icon,
                            contentDescription = null,
                            tint = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier.size(18.dp),
                        )
                        Spacer(modifier = Modifier.width(10.dp))
                        Text(
                            text = prop.name,
                            style = MaterialTheme.typography.bodyMedium,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f),
                        )
                        Text(
                            text = prop.count.toString(),
                            style = MaterialTheme.typography.labelMedium.copy(fontFamily = FontFamily.Monospace),
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
            }
        }
    }
}

@Composable
fun DrawerTagsPane(
    tags: List<VaultTagEntry>,
    onSelectTag: (String) -> Unit,
) {
    var filter by remember { mutableStateOf("") }
    val filtered = remember(tags, filter) {
        val trimmed = filter.trim()
        if (trimmed.isEmpty()) tags else tags.filter { it.name.contains(trimmed, ignoreCase = true) }
    }

    Column(modifier = Modifier.fillMaxSize()) {
        OutlinedTextField(
            value = filter,
            onValueChange = { filter = it },
            placeholder = { Text("Filter tags") },
            leadingIcon = { Icon(Icons.Outlined.Search, contentDescription = null) },
            trailingIcon = {
                if (filter.isNotEmpty()) {
                    IconButton(onClick = { filter = "" }) {
                        Icon(Icons.Outlined.Close, contentDescription = "Clear filter")
                    }
                }
            },
            singleLine = true,
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 12.dp, vertical = 6.dp),
        )

        LazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp),
        ) {
            if (filtered.isEmpty()) {
                item(key = "empty-tags") {
                    Text(
                        text = if (tags.isEmpty()) "No tags found in this vault." else "No matching tags.",
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.padding(12.dp),
                    )
                }
            } else {
                items(filtered, key = { it.name.lowercase() }) { tag ->
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable { onSelectTag(tag.name) }
                            .padding(horizontal = 10.dp, vertical = 10.dp),
                    ) {
                        Icon(
                            imageVector = Icons.Outlined.Tag,
                            contentDescription = null,
                            tint = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier.size(18.dp),
                        )
                        Spacer(modifier = Modifier.width(10.dp))
                        Text(
                            text = tag.name,
                            style = MaterialTheme.typography.bodyMedium,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f),
                        )
                        Text(
                            text = tag.count.toString(),
                            style = MaterialTheme.typography.labelMedium.copy(fontFamily = FontFamily.Monospace),
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
            }
        }
    }
}

@Composable
fun FileHoldMenuOverlay(
    entry: FileEntry,
    anchorBounds: Rect?,
    containerSize: IntSize,
    isBookmarked: Boolean,
    obsidianUrl: String,
    fullPath: String,
    onDismiss: () -> Unit,
    onRename: () -> Unit,
    onMove: () -> Unit,
    onDelete: () -> Unit,
    onOpenInNewTab: () -> Unit,
    onDuplicate: () -> Unit,
    onToggleBookmark: () -> Unit,
    onMergeWith: () -> Unit,
    onVersionHistory: () -> Unit,
    onShare: () -> Unit,
) {
    var showingCopySubmenu by remember { mutableStateOf(false) }
    var cardSize by remember { mutableStateOf(IntSize.Zero) }
    val clipboard = LocalClipboardManager.current
    val density = LocalDensity.current
    val cardWidthDp = 252.dp
    val cardWidthPx = with(density) { cardWidthDp.toPx() }
    val marginPx = with(density) { 12.dp.toPx() }
    val offsetXShiftPx = with(density) { 64.dp.toPx() }
    val gapPx = with(density) { 4.dp.toPx() }

    val menuOffset = remember(anchorBounds, containerSize, cardSize) {
        val maxX = (containerSize.width - cardWidthPx - marginPx).coerceAtLeast(marginPx)
        val rawX = anchorBounds?.let { it.right - cardWidthPx + offsetXShiftPx } ?: maxX
        val x = rawX.coerceIn(marginPx, maxX)

        val estHeight = if (cardSize.height > 0) cardSize.height.toFloat() else cardWidthPx * 1.55f
        val maxBottom = (containerSize.height - marginPx).coerceAtLeast(marginPx)
        val y = if (anchorBounds == null) {
            ((containerSize.height - estHeight) * 0.5f).coerceAtLeast(marginPx)
        } else {
            val belowY = anchorBounds.bottom + gapPx
            if (belowY + estHeight <= maxBottom) {
                belowY
            } else {
                val aboveY = anchorBounds.top - estHeight - gapPx
                if (aboveY >= marginPx) {
                    aboveY
                } else {
                    (maxBottom - estHeight).coerceAtLeast(marginPx)
                }
            }
        }
        IntOffset(x.roundToInt(), y.roundToInt())
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(Color.Black.copy(alpha = 0.06f))
            .clickable(
                interactionSource = remember { MutableInteractionSource() },
                indication = null,
                onClick = onDismiss,
            ),
    ) {
        Surface(
            shape = RoundedCornerShape(20.dp),
            color = MaterialTheme.colorScheme.surfaceContainerHigh,
            border = BorderStroke(0.75.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.5f)),
            shadowElevation = 16.dp,
            modifier = Modifier
                .offset { menuOffset }
                .width(cardWidthDp)
                .onSizeChanged { cardSize = it }
                .clickable(
                    interactionSource = remember { MutableInteractionSource() },
                    indication = null,
                    onClick = {},
                ),
        ) {
            Column(modifier = Modifier.padding(vertical = 8.dp)) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 16.dp, vertical = 8.dp),
                ) {
                    if (showingCopySubmenu) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            modifier = Modifier.clickable { showingCopySubmenu = false },
                        ) {
                            Icon(
                                imageVector = Icons.Outlined.ArrowBack,
                                contentDescription = "Back",
                                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                                modifier = Modifier.size(16.dp),
                            )
                            Spacer(modifier = Modifier.width(6.dp))
                            Text(
                                text = "Copy path",
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    } else {
                        Text(
                            text = entry.name,
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }

                if (showingCopySubmenu) {
                    HorizontalDivider(modifier = Modifier.padding(vertical = 2.dp))
                    HoldMenuRow(
                        icon = Icons.Outlined.Link,
                        title = "Copy Obsidian URL",
                        onClick = {
                            clipboard.setText(AnnotatedString(obsidianUrl))
                            onDismiss()
                        },
                    )
                    HoldMenuRow(
                        icon = Icons.Outlined.ContentCopy,
                        title = "Copy vault path",
                        onClick = {
                            clipboard.setText(AnnotatedString(entry.path))
                            onDismiss()
                        },
                    )
                    HoldMenuRow(
                        icon = Icons.Outlined.Folder,
                        title = "Copy full path",
                        onClick = {
                            clipboard.setText(AnnotatedString(fullPath))
                            onDismiss()
                        },
                    )
                } else {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 8.dp, vertical = 4.dp),
                    ) {
                        HoldMenuTopAction(
                            icon = Icons.Outlined.Edit,
                            label = "Rename",
                            tint = MaterialTheme.colorScheme.onSurface,
                            onClick = onRename,
                            modifier = Modifier.weight(1f),
                        )
                        HoldMenuTopAction(
                            icon = Icons.Outlined.Folder,
                            label = "Move",
                            tint = MaterialTheme.colorScheme.onSurface,
                            onClick = onMove,
                            modifier = Modifier.weight(1f),
                        )
                        HoldMenuTopAction(
                            icon = Icons.Outlined.DeleteOutline,
                            label = "Delete",
                            tint = MaterialTheme.colorScheme.error,
                            onClick = onDelete,
                            modifier = Modifier.weight(1f),
                        )
                    }

                    HorizontalDivider(modifier = Modifier.padding(vertical = 2.dp))

                    HoldMenuRow(
                        icon = Icons.Outlined.NoteAdd,
                        title = "Open in new tab",
                        onClick = onOpenInNewTab,
                    )

                    HorizontalDivider(modifier = Modifier.padding(vertical = 2.dp))

                    HoldMenuRow(
                        icon = Icons.Outlined.FileCopy,
                        title = "Duplicate",
                        onClick = onDuplicate,
                    )
                    HoldMenuRow(
                        icon = if (isBookmarked) Icons.Outlined.Bookmark else Icons.Outlined.BookmarkBorder,
                        title = if (isBookmarked) "Remove bookmark" else "Bookmark...",
                        onClick = onToggleBookmark,
                    )
                    if (entry.kind == "markdown") {
                        HoldMenuRow(
                            icon = Icons.Outlined.CallMerge,
                            title = "Merge file with...",
                            onClick = onMergeWith,
                        )
                    }

                    HorizontalDivider(modifier = Modifier.padding(vertical = 2.dp))

                    HoldMenuRow(
                        icon = Icons.Outlined.History,
                        title = "Open version history",
                        onClick = onVersionHistory,
                    )
                    HoldMenuRow(
                        icon = Icons.Outlined.ContentCopy,
                        title = "Copy path",
                        trailingIcon = Icons.Outlined.KeyboardArrowRight,
                        onClick = { showingCopySubmenu = true },
                    )

                    HorizontalDivider(modifier = Modifier.padding(vertical = 2.dp))

                    HoldMenuRow(
                        icon = Icons.Outlined.Share,
                        title = "Share",
                        onClick = onShare,
                    )
                }
            }
        }
    }
}

@Composable
private fun HoldMenuTopAction(
    icon: ImageVector,
    label: String,
    tint: Color,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Column(
        horizontalAlignment = Alignment.CenterHorizontally,
        modifier = modifier
            .clickable(onClick = onClick)
            .padding(vertical = 6.dp),
    ) {
        Icon(imageVector = icon, contentDescription = null, tint = tint, modifier = Modifier.size(18.dp))
        Spacer(modifier = Modifier.height(4.dp))
        Text(text = label, style = MaterialTheme.typography.labelMedium, color = tint)
    }
}

@Composable
private fun HoldMenuRow(
    icon: ImageVector,
    title: String,
    trailingIcon: ImageVector? = null,
    onClick: () -> Unit,
) {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 10.dp),
    ) {
        Icon(
            imageVector = icon,
            contentDescription = null,
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.size(18.dp),
        )
        Spacer(modifier = Modifier.width(12.dp))
        Text(
            text = title,
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurface,
            modifier = Modifier.weight(1f),
        )
        if (trailingIcon != null) {
            Icon(
                imageVector = trailingIcon,
                contentDescription = null,
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.size(18.dp),
            )
        }
    }
}

@Composable
fun RenameFileAlertDialog(
    entry: FileEntry,
    onRename: (String) -> Unit,
    onDismiss: () -> Unit,
) {
    val initial = if (entry.kind == "markdown") MarkdownHtmlBuilder.displayTitle(entry.path) else entry.name
    var name by remember(entry.path) { mutableStateOf(initial) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Rename File") },
        text = {
            OutlinedTextField(
                value = name,
                onValueChange = { name = it },
                placeholder = { Text("New name") },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
        },
        confirmButton = {
            TextButton(onClick = { onRename(name) }, enabled = name.trim().isNotEmpty()) {
                Text("Rename")
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text("Cancel")
            }
        },
    )
}

@Composable
fun DeleteFileAlertDialog(
    entry: FileEntry,
    onDelete: () -> Unit,
    onDismiss: () -> Unit,
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Delete File?") },
        text = { Text("Are you sure you want to delete \"${entry.name}\"?") },
        confirmButton = {
            TextButton(onClick = onDelete) {
                Text("Delete", color = MaterialTheme.colorScheme.error)
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text("Cancel")
            }
        },
    )
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun MoveFileBottomSheet(
    entry: FileEntry,
    folders: List<String>,
    onMoveToFolder: (String) -> Unit,
    onDismiss: () -> Unit,
) {
    var filter by remember { mutableStateOf("") }
    val destinations = remember(folders, filter) {
        val trimmed = filter.trim()
        val filtered = if (trimmed.isEmpty()) folders else folders.filter { it.contains(trimmed, ignoreCase = true) }
        listOf("") + filtered
    }
    ModalBottomSheet(onDismissRequest = onDismiss) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 16.dp)
                .padding(bottom = 24.dp),
        ) {
            Text("Move \"${entry.name}\"", style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
            Spacer(modifier = Modifier.height(8.dp))
            OutlinedTextField(
                value = filter,
                onValueChange = { filter = it },
                placeholder = { Text("Filter folders...") },
                leadingIcon = { Icon(Icons.Outlined.Search, contentDescription = null) },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
            Spacer(modifier = Modifier.height(8.dp))
            LazyColumn(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(300.dp),
            ) {
                items(destinations, key = { "dest:$it" }) { folder ->
                    val isCurrent = folder.equals(entry.parentFolder, ignoreCase = true)
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable(enabled = !isCurrent) { onMoveToFolder(folder) }
                            .padding(vertical = 12.dp),
                    ) {
                        Icon(Icons.Outlined.Folder, contentDescription = null, tint = MaterialTheme.colorScheme.onSurfaceVariant)
                        Spacer(modifier = Modifier.width(12.dp))
                        Text(
                            text = if (folder.isEmpty()) "/ (Vault root)" else folder,
                            modifier = Modifier.weight(1f),
                            color = if (isCurrent) MaterialTheme.colorScheme.onSurfaceVariant else MaterialTheme.colorScheme.onSurface,
                        )
                        if (isCurrent) {
                            Text("Current", style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                        }
                    }
                }
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun MergeNoteBottomSheet(
    sourceEntry: FileEntry,
    files: List<FileEntry>,
    onMergeInto: (String) -> Unit,
    onDismiss: () -> Unit,
) {
    var filter by remember { mutableStateOf("") }
    val candidates = remember(files, sourceEntry.path, filter) {
        val mdFiles = files.filter {
            it.kind == "markdown" && !it.path.equals(sourceEntry.path, ignoreCase = true)
        }
        val trimmed = filter.trim()
        if (trimmed.isEmpty()) mdFiles else mdFiles.filter { it.path.contains(trimmed, ignoreCase = true) }
    }
    ModalBottomSheet(onDismissRequest = onDismiss) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 16.dp)
                .padding(bottom = 24.dp),
        ) {
            Text("Merge into note", style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
            Spacer(modifier = Modifier.height(8.dp))
            OutlinedTextField(
                value = filter,
                onValueChange = { filter = it },
                placeholder = { Text("Choose target note...") },
                leadingIcon = { Icon(Icons.Outlined.Search, contentDescription = null) },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
            Spacer(modifier = Modifier.height(8.dp))
            LazyColumn(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(300.dp),
            ) {
                if (candidates.isEmpty()) {
                    item(key = "no-merge-targets") {
                        Text(
                            "No other notes available to merge into.",
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier.padding(12.dp),
                        )
                    }
                } else {
                    items(candidates, key = { it.path }) { target ->
                        Column(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clickable { onMergeInto(target.path) }
                                .padding(vertical = 10.dp),
                        ) {
                            Text(MarkdownHtmlBuilder.displayTitle(target.path), fontWeight = FontWeight.Medium)
                            Text(
                                target.path,
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                }
            }
        }
    }
}
