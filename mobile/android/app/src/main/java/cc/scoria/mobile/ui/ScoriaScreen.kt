package cc.scoria.mobile.ui

import android.text.format.Formatter
import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.spring
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Add
import androidx.compose.material.icons.outlined.ArrowBack
import androidx.compose.material.icons.outlined.AudioFile
import androidx.compose.material.icons.outlined.Check
import androidx.compose.material.icons.outlined.CheckCircle
import androidx.compose.material.icons.outlined.ChevronLeft
import androidx.compose.material.icons.outlined.ChevronRight
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material.icons.outlined.Code
import androidx.compose.material.icons.outlined.CreateNewFolder
import androidx.compose.material.icons.outlined.Dashboard
import androidx.compose.material.icons.outlined.Description
import androidx.compose.material.icons.outlined.Edit
import androidx.compose.material.icons.outlined.Folder
import androidx.compose.material.icons.outlined.FormatListBulleted
import androidx.compose.material.icons.outlined.History
import androidx.compose.material.icons.outlined.Image
import androidx.compose.material.icons.outlined.Info
import androidx.compose.material.icons.outlined.InsertDriveFile
import androidx.compose.material.icons.outlined.KeyboardArrowDown
import androidx.compose.material.icons.outlined.KeyboardArrowRight
import androidx.compose.material.icons.outlined.KeyboardCommandKey
import androidx.compose.material.icons.outlined.Language
import androidx.compose.material.icons.outlined.LocalFireDepartment
import androidx.compose.material.icons.outlined.Menu
import androidx.compose.material.icons.outlined.MenuBook
import androidx.compose.material.icons.outlined.MoreHoriz
import androidx.compose.material.icons.outlined.MoreVert
import androidx.compose.material.icons.outlined.NoteAdd
import androidx.compose.material.icons.outlined.PictureAsPdf
import androidx.compose.material.icons.outlined.Refresh
import androidx.compose.material.icons.outlined.Search
import androidx.compose.material.icons.outlined.Settings
import androidx.compose.material.icons.outlined.TableChart
import androidx.compose.material.icons.outlined.VideoFile
import androidx.compose.material.icons.outlined.WarningAmber
import androidx.compose.material3.Button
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
import androidx.compose.material3.ModalDrawerSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SecondaryTabRow
import androidx.compose.material3.Surface
import androidx.compose.material3.Tab
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.util.VelocityTracker
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.abs
import kotlin.math.roundToInt
import cc.scoria.mobile.AppLanguage
import cc.scoria.mobile.CommandItem
import cc.scoria.mobile.DrawerTab
import cc.scoria.mobile.FileEntry
import cc.scoria.mobile.InspectorPanel
import cc.scoria.mobile.MarkdownHtmlBuilder
import cc.scoria.mobile.MobileSettings
import cc.scoria.mobile.NoteTab
import cc.scoria.mobile.NoteView
import cc.scoria.mobile.R
import cc.scoria.mobile.ScoriaBridge
import cc.scoria.mobile.SettingsPatch
import cc.scoria.mobile.VaultInfo
import cc.scoria.mobile.VaultLocationSource
import cc.scoria.mobile.VaultTreeNode
import cc.scoria.mobile.VaultUiState
import kotlinx.coroutines.launch

@Composable
fun ScoriaAppScreen(
    state: VaultUiState,
    onCreateVault: (String) -> Unit,
    onPickVault: () -> Unit,
    onReopenLastVault: () -> Unit,
    onSelectLanguage: (AppLanguage) -> Unit,
    onRefresh: () -> Unit,
    onCloseVault: () -> Unit,
    onSelectDrawerTab: (DrawerTab) -> Unit,
    onSearchQueryChange: (String) -> Unit,
    onVaultSearchQueryChange: (String) -> Unit,
    onToggleFolder: (String) -> Unit,
    onOpenFileEntry: (FileEntry) -> Unit,
    onSelectFile: (FileEntry?) -> Unit,
    onOpenInternalLink: (String) -> Unit,
    onOpenNoteAtPath: (String) -> Unit,
    onSwitchTab: (String) -> Unit,
    onCloseTab: (String) -> Unit,
    onGoBack: () -> Unit,
    onGoForward: () -> Unit,
    onJumpToHeading: (String) -> Unit,
    onConsumedPendingHeading: () -> Unit,
    onToggleEditMode: () -> Unit,
    onSaveEdit: () -> Unit,
    onSyncEditorInput: (String, Int, Int) -> Unit,
    onRunEditorAction: (String) -> Unit,
    onOpenQuickSwitcher: () -> Unit,
    onDismissQuickSwitcher: () -> Unit,
    onQuickSwitchQueryChange: (String) -> Unit,
    onOpenCommandPalette: () -> Unit,
    onDismissCommandPalette: () -> Unit,
    onCommandQueryChange: (String) -> Unit,
    onExecuteCommand: (CommandItem, () -> Unit) -> Unit,
    onOpenInspector: (InspectorPanel) -> Unit,
    onDismissInspector: () -> Unit,
    onSelectInspectorPanel: (InspectorPanel) -> Unit,
    onShowNewNoteDialog: (Boolean) -> Unit,
    onCreateNote: (String) -> Unit,
    onShowSettings: (Boolean) -> Unit,
    onPatchSettings: (SettingsPatch) -> Unit,
) {
    val info = state.sessionInfo
    if (info == null) {
        WelcomeVaultScreen(
            state = state,
            onCreateVault = onCreateVault,
            onPickVault = onPickVault,
            onReopenLastVault = onReopenLastVault,
            onSelectLanguage = onSelectLanguage,
        )
    } else {
        VaultWorkspaceShell(
            state = state,
            info = info,
            onPickAnotherVault = onPickVault,
            onRefresh = onRefresh,
            onCloseVault = onCloseVault,
            onSelectDrawerTab = onSelectDrawerTab,
            onSearchQueryChange = onSearchQueryChange,
            onVaultSearchQueryChange = onVaultSearchQueryChange,
            onToggleFolder = onToggleFolder,
            onOpenFileEntry = onOpenFileEntry,
            onSelectFile = onSelectFile,
            onOpenInternalLink = onOpenInternalLink,
            onOpenNoteAtPath = onOpenNoteAtPath,
            onSwitchTab = onSwitchTab,
            onCloseTab = onCloseTab,
            onGoBack = onGoBack,
            onGoForward = onGoForward,
            onJumpToHeading = onJumpToHeading,
            onConsumedPendingHeading = onConsumedPendingHeading,
            onToggleEditMode = onToggleEditMode,
            onSaveEdit = onSaveEdit,
            onSyncEditorInput = onSyncEditorInput,
            onRunEditorAction = onRunEditorAction,
            onOpenQuickSwitcher = onOpenQuickSwitcher,
            onDismissQuickSwitcher = onDismissQuickSwitcher,
            onQuickSwitchQueryChange = onQuickSwitchQueryChange,
            onOpenCommandPalette = onOpenCommandPalette,
            onDismissCommandPalette = onDismissCommandPalette,
            onCommandQueryChange = onCommandQueryChange,
            onExecuteCommand = onExecuteCommand,
            onOpenInspector = onOpenInspector,
            onDismissInspector = onDismissInspector,
            onSelectInspectorPanel = onSelectInspectorPanel,
            onShowNewNoteDialog = onShowNewNoteDialog,
            onCreateNote = onCreateNote,
            onShowSettings = onShowSettings,
            onPatchSettings = onPatchSettings,
        )
    }

    state.selectedFile?.let { entry ->
        FileMetadataBottomSheet(
            entry = entry,
            onDismiss = { onSelectFile(null) },
        )
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun WelcomeVaultScreen(
    state: VaultUiState,
    onCreateVault: (String) -> Unit,
    onPickVault: () -> Unit,
    onReopenLastVault: () -> Unit,
    onSelectLanguage: (AppLanguage) -> Unit,
) {
    var showingCreateDialog by remember { mutableStateOf(false) }
    var newVaultName by remember { mutableStateOf("") }
    var showingLocationScreen by remember { mutableStateOf(false) }
    var selectedLocationSource by remember { mutableStateOf(VaultLocationSource.ON_THIS_DEVICE) }
    var languageMenuExpanded by remember { mutableStateOf(false) }

    BackHandler(enabled = showingLocationScreen) {
        showingLocationScreen = false
    }

    if (showingLocationScreen) {
        Scaffold(
            topBar = {
                TopAppBar(
                    title = { Text("Where is your vault located?") },
                    navigationIcon = {
                        IconButton(onClick = { showingLocationScreen = false }) {
                            Icon(Icons.Outlined.ArrowBack, contentDescription = "Back")
                        }
                    },
                )
            },
        ) { innerPadding ->
            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(innerPadding)
                    .padding(24.dp),
                verticalArrangement = Arrangement.SpaceBetween,
            ) {
                Column(
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                    modifier = Modifier.widthIn(max = 460.dp),
                ) {
                    Text(
                        text = "Select where your existing Obsidian or Scoria vault is stored.",
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    Spacer(modifier = Modifier.height(4.dp))

                    LocationOptionCard(
                        title = "On this device",
                        subtitle = "Choose an existing folder using Android Storage Access Framework.",
                        icon = Icons.Outlined.Folder,
                        badge = null,
                        selected = selectedLocationSource == VaultLocationSource.ON_THIS_DEVICE,
                        onClick = { selectedLocationSource = VaultLocationSource.ON_THIS_DEVICE },
                    )

                    LocationOptionCard(
                        title = "Github Repo (WIP)",
                        subtitle = "Clone or sync a vault from a GitHub repository. Work in progress.",
                        icon = Icons.Outlined.Code,
                        badge = "WIP",
                        selected = selectedLocationSource == VaultLocationSource.GITHUB_REPO,
                        onClick = { selectedLocationSource = VaultLocationSource.GITHUB_REPO },
                    )

                    LocationOptionCard(
                        title = "Other (WIP)",
                        subtitle = "Import or connect from another vault provider. Work in progress.",
                        icon = Icons.Outlined.MoreHoriz,
                        badge = "WIP",
                        selected = selectedLocationSource == VaultLocationSource.OTHER,
                        onClick = { selectedLocationSource = VaultLocationSource.OTHER },
                    )

                    if (selectedLocationSource == VaultLocationSource.ON_THIS_DEVICE) {
                        state.recentVaultName?.let { recent ->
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
                    } else {
                        Text(
                            text = "This vault source is a work in progress and cannot be opened yet.",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }

                    state.errorMessage?.let { error ->
                        ErrorCallout(error)
                    }
                }

                Button(
                    onClick = onPickVault,
                    enabled = selectedLocationSource == VaultLocationSource.ON_THIS_DEVICE && !state.isLoading,
                    modifier = Modifier
                        .fillMaxWidth()
                        .widthIn(max = 460.dp),
                ) {
                    Text("Continue")
                }
            }
        }
        return
    }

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
                Image(
                    painter = painterResource(id = R.drawable.scoria_mark),
                    contentDescription = "Scoria icon",
                    modifier = Modifier
                        .size(72.dp)
                        .clip(RoundedCornerShape(16.dp)),
                )
                Spacer(modifier = Modifier.height(12.dp))
                Text(
                    text = "Scoria",
                    style = MaterialTheme.typography.headlineLarge,
                    fontWeight = FontWeight.Bold,
                )
                Spacer(modifier = Modifier.height(8.dp))
                Text(
                    text = "Create a vault inside Scoria or open an existing Obsidian or Scoria vault folder to browse, read, search, and edit notes.",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    textAlign = TextAlign.Center,
                )
                Spacer(modifier = Modifier.height(24.dp))
                Button(
                    onClick = {
                        newVaultName = ""
                        showingCreateDialog = true
                    },
                    enabled = !state.isLoading,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Icon(Icons.Outlined.CreateNewFolder, contentDescription = null)
                    Spacer(modifier = Modifier.width(8.dp))
                    Text("Create a vault")
                }

                Spacer(modifier = Modifier.height(12.dp))
                OutlinedButton(
                    onClick = { showingLocationScreen = true },
                    enabled = !state.isLoading,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Icon(Icons.Outlined.Folder, contentDescription = null)
                    Spacer(modifier = Modifier.width(8.dp))
                    Text("Use my existing vault")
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

            Column(
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Box {
                    OutlinedButton(
                        onClick = { languageMenuExpanded = true },
                        shape = RoundedCornerShape(10.dp),
                    ) {
                        Icon(
                            imageVector = Icons.Outlined.Language,
                            contentDescription = null,
                            modifier = Modifier.size(18.dp),
                        )
                        Spacer(modifier = Modifier.width(8.dp))
                        Text("Language: ${state.selectedLanguage.displayName}")
                        Spacer(modifier = Modifier.width(4.dp))
                        Icon(
                            imageVector = Icons.Outlined.KeyboardArrowDown,
                            contentDescription = null,
                            modifier = Modifier.size(18.dp),
                        )
                    }

                    DropdownMenu(
                        expanded = languageMenuExpanded,
                        onDismissRequest = { languageMenuExpanded = false },
                    ) {
                        AppLanguage.entries.forEach { language ->
                            DropdownMenuItem(
                                text = { Text(language.displayName) },
                                trailingIcon = if (state.selectedLanguage == language) {
                                    { Icon(Icons.Outlined.Check, contentDescription = null) }
                                } else {
                                    null
                                },
                                onClick = {
                                    languageMenuExpanded = false
                                    onSelectLanguage(language)
                                },
                            )
                        }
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

    if (showingCreateDialog) {
        androidx.compose.material3.AlertDialog(
            onDismissRequest = { showingCreateDialog = false },
            title = { Text("Create a vault") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(
                        text = "Creates a new vault stored inside Scoria on this device.",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    OutlinedTextField(
                        value = newVaultName,
                        onValueChange = { newVaultName = it },
                        label = { Text("Vault name") },
                        singleLine = true,
                    )
                }
            },
            confirmButton = {
                Button(
                    onClick = {
                        val name = newVaultName
                        showingCreateDialog = false
                        newVaultName = ""
                        onCreateVault(name)
                    },
                ) {
                    Text("Create")
                }
            },
            dismissButton = {
                androidx.compose.material3.TextButton(
                    onClick = {
                        showingCreateDialog = false
                        newVaultName = ""
                    },
                ) {
                    Text("Cancel")
                }
            },
        )
    }
}

@Composable
private fun LocationOptionCard(
    title: String,
    subtitle: String,
    icon: ImageVector,
    badge: String?,
    selected: Boolean,
    onClick: () -> Unit,
) {
    Surface(
        onClick = onClick,
        shape = RoundedCornerShape(12.dp),
        color = if (selected) {
            MaterialTheme.colorScheme.primary.copy(alpha = 0.08f)
        } else {
            MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.35f)
        },
        border = BorderStroke(
            width = if (selected) 1.5.dp else 1.dp,
            color = if (selected) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.outlineVariant,
        ),
        modifier = Modifier.fillMaxWidth(),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(14.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            RadioButton(
                selected = selected,
                onClick = onClick,
            )
            Icon(
                imageVector = icon,
                contentDescription = null,
                tint = MaterialTheme.colorScheme.primary,
            )
            Column(modifier = Modifier.weight(1f)) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text(
                        text = title,
                        style = MaterialTheme.typography.titleSmall,
                        fontWeight = FontWeight.SemiBold,
                    )
                    if (badge != null) {
                        Surface(
                            shape = RoundedCornerShape(999.dp),
                            color = MaterialTheme.colorScheme.surfaceVariant,
                        ) {
                            Text(
                                text = badge,
                                style = MaterialTheme.typography.labelSmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                modifier = Modifier.padding(horizontal = 8.dp, vertical = 2.dp),
                            )
                        }
                    }
                }
                Text(
                    text = subtitle,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun VaultWorkspaceShell(
    state: VaultUiState,
    info: VaultInfo,
    onPickAnotherVault: () -> Unit,
    onRefresh: () -> Unit,
    onCloseVault: () -> Unit,
    onSelectDrawerTab: (DrawerTab) -> Unit,
    onSearchQueryChange: (String) -> Unit,
    onVaultSearchQueryChange: (String) -> Unit,
    onToggleFolder: (String) -> Unit,
    onOpenFileEntry: (FileEntry) -> Unit,
    onSelectFile: (FileEntry?) -> Unit,
    onOpenInternalLink: (String) -> Unit,
    onOpenNoteAtPath: (String) -> Unit,
    onSwitchTab: (String) -> Unit,
    onCloseTab: (String) -> Unit,
    onGoBack: () -> Unit,
    onGoForward: () -> Unit,
    onJumpToHeading: (String) -> Unit,
    onConsumedPendingHeading: () -> Unit,
    onToggleEditMode: () -> Unit,
    onSaveEdit: () -> Unit,
    onSyncEditorInput: (String, Int, Int) -> Unit,
    onRunEditorAction: (String) -> Unit,
    onOpenQuickSwitcher: () -> Unit,
    onDismissQuickSwitcher: () -> Unit,
    onQuickSwitchQueryChange: (String) -> Unit,
    onOpenCommandPalette: () -> Unit,
    onDismissCommandPalette: () -> Unit,
    onCommandQueryChange: (String) -> Unit,
    onExecuteCommand: (CommandItem, () -> Unit) -> Unit,
    onOpenInspector: (InspectorPanel) -> Unit,
    onDismissInspector: () -> Unit,
    onSelectInspectorPanel: (InspectorPanel) -> Unit,
    onShowNewNoteDialog: (Boolean) -> Unit,
    onCreateNote: (String) -> Unit,
    onShowSettings: (Boolean) -> Unit,
    onPatchSettings: (SettingsPatch) -> Unit,
) {
    val scope = rememberCoroutineScope()
    var showTabsSheet by remember { mutableStateOf(false) }

    BoxWithConstraints(modifier = Modifier.fillMaxSize()) {
        val density = LocalDensity.current
        val sidebarWidth = minOf(330.dp, maxOf(270.dp, maxWidth * 0.82f))
        val sidebarWidthPx = with(density) { sidebarWidth.toPx() }
        val hasRightSidebar = state.activeNote != null
        val springSpec = remember {
            spring<Float>(
                dampingRatio = Spring.DampingRatioNoBouncy,
                stiffness = Spring.StiffnessMediumLow,
            )
        }
        val offsetPx = remember {
            Animatable(if (state.activeNote == null) sidebarWidthPx else 0f)
        }

        fun openLeftSidebar() {
            onDismissInspector()
            scope.launch { offsetPx.animateTo(sidebarWidthPx, springSpec) }
        }

        fun closeSidebars() {
            onDismissInspector()
            scope.launch { offsetPx.animateTo(0f, springSpec) }
        }

        fun toggleLeftSidebar() {
            if (offsetPx.value > sidebarWidthPx * 0.5f) {
                closeSidebars()
            } else {
                openLeftSidebar()
            }
        }

        fun toggleRightSidebar() {
            if (!hasRightSidebar) return
            if (offsetPx.value < -sidebarWidthPx * 0.5f) {
                closeSidebars()
            } else {
                onOpenInspector(state.inspectorPanel)
                scope.launch { offsetPx.animateTo(-sidebarWidthPx, springSpec) }
            }
        }

        LaunchedEffect(state.showingInspectorSheet, hasRightSidebar) {
            if (state.showingInspectorSheet && hasRightSidebar) {
                offsetPx.animateTo(-sidebarWidthPx, springSpec)
            } else if (!state.showingInspectorSheet && offsetPx.targetValue < 0f) {
                offsetPx.animateTo(0f, springSpec)
            }
        }

        BackHandler(enabled = abs(offsetPx.value) > 1f) {
            closeSidebars()
        }

        Box(
            modifier = Modifier
                .fillMaxSize()
                .pointerInput(sidebarWidthPx, hasRightSidebar) {
                    awaitEachGesture {
                        val down = awaitFirstDown(requireUnconsumed = false)
                        var horizontalLocked = false
                        var totalDx = 0f
                        var totalDy = 0f
                        val velocityTracker = VelocityTracker()
                        velocityTracker.addPosition(down.uptimeMillis, down.position)
                        val minPx = if (hasRightSidebar) -sidebarWidthPx else 0f

                        while (true) {
                            val event = awaitPointerEvent(PointerEventPass.Initial)
                            val change = event.changes.firstOrNull { it.id == down.id } ?: break
                            if (!change.pressed) break

                            val delta = change.position - change.previousPosition
                            totalDx += delta.x
                            totalDy += delta.y

                            if (!horizontalLocked) {
                                val absDx = abs(totalDx)
                                val absDy = abs(totalDy)
                                if (absDy > viewConfiguration.touchSlop && absDy >= absDx) {
                                    break
                                }
                                if (absDx > viewConfiguration.touchSlop && absDx > absDy * 1.25f) {
                                    horizontalLocked = true
                                }
                            }

                            if (horizontalLocked) {
                                change.consume()
                                velocityTracker.addPosition(change.uptimeMillis, change.position)
                                val next = (offsetPx.value + delta.x).coerceIn(minPx, sidebarWidthPx)
                                scope.launch { offsetPx.snapTo(next) }
                            }
                        }

                        if (horizontalLocked) {
                            val vx = velocityTracker.calculateVelocity().x
                            val current = offsetPx.value
                            val projected = (current + vx * 0.18f).coerceIn(minPx, sidebarWidthPx)
                            val target = when {
                                current > sidebarWidthPx * 0.35f || projected > sidebarWidthPx * 0.45f -> sidebarWidthPx
                                hasRightSidebar && (current < -sidebarWidthPx * 0.35f || projected < -sidebarWidthPx * 0.45f) -> -sidebarWidthPx
                                else -> 0f
                            }
                            scope.launch {
                                offsetPx.animateTo(target, springSpec)
                                if (target < 0f) {
                                    onOpenInspector(state.inspectorPanel)
                                } else {
                                    onDismissInspector()
                                }
                            }
                        }
                    }
                },
        ) {
            Scaffold(
                modifier = Modifier
                    .fillMaxSize()
                    .offset { IntOffset((offsetPx.value * 0.16f).roundToInt(), 0) },
                topBar = {
                    TopAppBar(
                        navigationIcon = {
                            IconButton(onClick = { toggleLeftSidebar() }) {
                                Icon(Icons.Outlined.Menu, contentDescription = "Toggle left sidebar")
                            }
                        },
                        title = {
                            Column {
                                Text(
                                    text = state.activeTab?.title ?: info.name,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                                state.activeNote?.let { note ->
                                    val parent = note.path.substringBeforeLast('/', "")
                                    val subtitle = if (parent.isEmpty()) info.name else "${info.name} / $parent"
                                    Text(
                                        text = subtitle,
                                        style = MaterialTheme.typography.labelSmall,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                }
                            }
                        },
                        actions = {
                            if (state.isEditing && state.editorState?.dirty == true) {
                                IconButton(onClick = onSaveEdit) {
                                    Icon(
                                        Icons.Outlined.CheckCircle,
                                        contentDescription = "Save note",
                                        tint = MaterialTheme.colorScheme.primary,
                                    )
                                }
                            }
                            IconButton(
                                onClick = onToggleEditMode,
                                enabled = state.activeNote != null,
                            ) {
                                Icon(
                                    imageVector = if (state.isEditing) Icons.Outlined.MenuBook else Icons.Outlined.Edit,
                                    contentDescription = if (state.isEditing) "Switch to reading view" else "Edit note",
                                )
                            }
                            IconButton(
                                onClick = { toggleRightSidebar() },
                                enabled = state.activeNote != null,
                            ) {
                                Icon(Icons.Outlined.FormatListBulleted, contentDescription = "Toggle right sidebar")
                            }
                        },
                    )
                },
                bottomBar = {
                    BottomNavigationStrip(
                        canGoBack = state.activeTab?.canGoBack == true,
                        canGoForward = state.activeTab?.canGoForward == true,
                        tabCount = maxOf(state.tabs.size, 1),
                        onGoBack = onGoBack,
                        onGoForward = onGoForward,
                        onQuickSwitch = onOpenQuickSwitcher,
                        onOpenTabs = { showTabsSheet = true },
                        onOpenCommandPalette = onOpenCommandPalette,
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

                    state.errorMessage?.let { error ->
                        ErrorCallout(
                            message = error,
                            modifier = Modifier.padding(horizontal = 12.dp, vertical = 6.dp),
                        )
                    }

                    val activeNote = state.activeNote
                    val editorState = state.editorState
                    if (state.isEditing && editorState != null) {
                        NoteEditorPane(
                            state = editorState,
                            fontSizeSp = state.settings?.baseFontSize ?: 15,
                            selStartUtf16 = state.editorSelectionStartUtf16,
                            selEndUtf16 = state.editorSelectionEndUtf16,
                            programmaticVersion = state.editorProgrammaticVersion,
                            onTextOrSelectionChange = onSyncEditorInput,
                            onAction = onRunEditorAction,
                            modifier = Modifier.fillMaxSize(),
                        )
                    } else if (activeNote != null) {
                        NoteReaderWebView(
                            note = activeNote,
                            info = info,
                            settings = state.settings,
                            themeCss = state.themeCss,
                            vaultRootPath = state.activeRootPath,
                            pendingHeading = state.pendingHeadingScroll,
                            onOpenInternalLink = onOpenInternalLink,
                            onSelectTag = { tag ->
                                onSelectDrawerTab(DrawerTab.SEARCH)
                                onVaultSearchQueryChange("tag:$tag")
                                openLeftSidebar()
                            },
                            onConsumedPendingHeading = onConsumedPendingHeading,
                            modifier = Modifier.fillMaxSize(),
                        )
                    } else {
                        Column(
                            modifier = Modifier.fillMaxSize(),
                            horizontalAlignment = Alignment.CenterHorizontally,
                            verticalArrangement = Arrangement.Center,
                        ) {
                            Icon(
                                imageVector = Icons.Outlined.Description,
                                contentDescription = null,
                                modifier = Modifier.size(48.dp),
                                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                            Spacer(modifier = Modifier.height(12.dp))
                            Text("No note open", style = MaterialTheme.typography.titleMedium)
                            Spacer(modifier = Modifier.height(6.dp))
                            Text(
                                text = "Open the left sidebar or Quick Switcher to pick or create a note.",
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                            Spacer(modifier = Modifier.height(16.dp))
                            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                                OutlinedButton(onClick = { openLeftSidebar() }) {
                                    Text("Files")
                                }
                                Button(onClick = onOpenQuickSwitcher) {
                                    Text("Quick Switcher")
                                }
                            }
                        }
                    }
                }
            }

            val scrimProgress = (abs(offsetPx.value) / sidebarWidthPx).coerceIn(0f, 1f)
            if (scrimProgress > 0.001f) {
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .background(Color.Black.copy(alpha = 0.36f * scrimProgress))
                        .clickable(
                            interactionSource = remember { MutableInteractionSource() },
                            indication = null,
                        ) { closeSidebars() },
                )
            }

            if (offsetPx.value > 0.5f) {
                ModalDrawerSheet(
                    modifier = Modifier
                        .align(Alignment.CenterStart)
                        .width(sidebarWidth)
                        .fillMaxHeight()
                        .offset { IntOffset((offsetPx.value - sidebarWidthPx).roundToInt(), 0) },
                ) {
                    VaultDrawerContent(
                        state = state,
                        info = info,
                        onPickAnotherVault = {
                            closeSidebars()
                            onPickAnotherVault()
                        },
                        onRefresh = onRefresh,
                        onCloseVault = onCloseVault,
                        onNewNote = {
                            closeSidebars()
                            onShowNewNoteDialog(true)
                        },
                        onOpenSettings = {
                            closeSidebars()
                            onShowSettings(true)
                        },
                        onSelectDrawerTab = onSelectDrawerTab,
                        onSearchQueryChange = onSearchQueryChange,
                        onVaultSearchQueryChange = onVaultSearchQueryChange,
                        onToggleFolder = onToggleFolder,
                        onOpenFileEntry = { entry ->
                            onOpenFileEntry(entry)
                            if (entry.kind == "markdown") {
                                closeSidebars()
                            }
                        },
                        onOpenNotePath = { path ->
                            onOpenNoteAtPath(path)
                            closeSidebars()
                        },
                    )
                }
            }

            if (offsetPx.value < -0.5f && state.activeNote != null) {
                ModalDrawerSheet(
                    modifier = Modifier
                        .align(Alignment.CenterEnd)
                        .width(sidebarWidth)
                        .fillMaxHeight()
                        .offset { IntOffset((sidebarWidthPx + offsetPx.value).roundToInt(), 0) },
                ) {
                    RightSidebarContent(
                        note = state.activeNote,
                        selectedPanel = state.inspectorPanel,
                        onSelectPanel = onSelectInspectorPanel,
                        onJumpToHeading = { heading ->
                            closeSidebars()
                            onJumpToHeading(heading)
                        },
                        onOpenInternalLink = { link ->
                            closeSidebars()
                            onOpenInternalLink(link)
                        },
                        onOpenSourceNote = { path ->
                            closeSidebars()
                            onOpenNoteAtPath(path)
                        },
                        onSearchTag = { tag ->
                            onSelectDrawerTab(DrawerTab.SEARCH)
                            onVaultSearchQueryChange("tag:$tag")
                            openLeftSidebar()
                        },
                        onDismiss = { closeSidebars() },
                    )
                }
            }
        }

        if (showTabsSheet) {
            TabsBottomSheet(
                tabs = state.tabs,
                activeTabId = state.activeTabId,
                onSwitchTab = { id ->
                    showTabsSheet = false
                    onSwitchTab(id)
                },
                onCloseTab = onCloseTab,
                onPickNote = {
                    showTabsSheet = false
                    onOpenQuickSwitcher()
                },
                onDismiss = { showTabsSheet = false },
            )
        }

        if (state.showingQuickSwitcher) {
            QuickSwitcherBottomSheet(
                query = state.quickSwitchQuery,
                hits = state.quickSwitchHits,
                allFiles = state.listing?.files.orEmpty(),
                onQueryChange = onQuickSwitchQueryChange,
                onOpenNote = onOpenNoteAtPath,
                onSelectNonMarkdown = { onSelectFile(it) },
                onCreateNote = onCreateNote,
                onDismiss = onDismissQuickSwitcher,
            )
        }

        if (state.showingCommandPalette) {
            CommandPaletteBottomSheet(
                query = state.commandQuery,
                items = state.commandItems,
                onQueryChange = onCommandQueryChange,
                onExecuteCommand = { cmd ->
                    onExecuteCommand(cmd) {
                        openLeftSidebar()
                    }
                },
                onDismiss = onDismissCommandPalette,
            )
        }

        if (state.showingNewNoteDialog) {
            NewNoteAlertDialog(
                onCreate = onCreateNote,
                onDismiss = { onShowNewNoteDialog(false) },
            )
        }

        if (state.showingSettings) {
            SettingsBottomSheet(
                settings = state.settings,
                info = info,
                onPatch = onPatchSettings,
                onDismiss = { onShowSettings(false) },
            )
        }
    }
}

@Composable
private fun BottomNavigationStrip(
    canGoBack: Boolean,
    canGoForward: Boolean,
    tabCount: Int,
    onGoBack: () -> Unit,
    onGoForward: () -> Unit,
    onQuickSwitch: () -> Unit,
    onOpenTabs: () -> Unit,
    onOpenCommandPalette: () -> Unit,
) {
    Surface(tonalElevation = 2.dp) {
        Column {
            HorizontalDivider()
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 8.dp, vertical = 4.dp),
                horizontalArrangement = Arrangement.SpaceEvenly,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                IconButton(onClick = onGoBack, enabled = canGoBack) {
                    Icon(Icons.Outlined.ChevronLeft, contentDescription = "Back")
                }
                IconButton(onClick = onGoForward, enabled = canGoForward) {
                    Icon(Icons.Outlined.ChevronRight, contentDescription = "Forward")
                }
                IconButton(onClick = onQuickSwitch) {
                    Icon(Icons.Outlined.Search, contentDescription = "Quick Switcher")
                }
                IconButton(onClick = onOpenTabs) {
                    Surface(
                        shape = RoundedCornerShape(5.dp),
                        border = BorderStroke(1.5.dp, MaterialTheme.colorScheme.onSurface),
                        modifier = Modifier.size(22.dp),
                    ) {
                        Box(contentAlignment = Alignment.Center) {
                            Text(
                                text = tabCount.toString(),
                                fontSize = 11.sp,
                                fontWeight = FontWeight.Bold,
                            )
                        }
                    }
                }
                IconButton(onClick = onOpenCommandPalette) {
                    Icon(Icons.Outlined.KeyboardCommandKey, contentDescription = "Command Palette")
                }
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun VaultDrawerContent(
    state: VaultUiState,
    info: VaultInfo,
    onPickAnotherVault: () -> Unit,
    onRefresh: () -> Unit,
    onCloseVault: () -> Unit,
    onNewNote: () -> Unit,
    onOpenSettings: () -> Unit,
    onSelectDrawerTab: (DrawerTab) -> Unit,
    onSearchQueryChange: (String) -> Unit,
    onVaultSearchQueryChange: (String) -> Unit,
    onToggleFolder: (String) -> Unit,
    onOpenFileEntry: (FileEntry) -> Unit,
    onOpenNotePath: (String) -> Unit,
) {
    var menuExpanded by remember { mutableStateOf(false) }

    Column(modifier = Modifier.fillMaxHeight()) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            modifier = Modifier
                .fillMaxWidth()
                .padding(start = 16.dp, end = 8.dp, top = 12.dp, bottom = 8.dp),
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = info.name,
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = "${info.noteCount} notes · ${info.fileCount} files",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            IconButton(onClick = onNewNote) {
                Icon(Icons.Outlined.NoteAdd, contentDescription = "New note")
            }
            IconButton(onClick = onOpenSettings) {
                Icon(Icons.Outlined.Settings, contentDescription = "Settings")
            }
            Box {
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
            }
        }

        SecondaryTabRow(selectedTabIndex = state.drawerTab.ordinal) {
            DrawerTab.entries.forEach { tab ->
                Tab(
                    selected = state.drawerTab == tab,
                    onClick = { onSelectDrawerTab(tab) },
                    text = { Text(tab.label) },
                )
            }
        }

        when (state.drawerTab) {
            DrawerTab.FILES -> {
                OutlinedTextField(
                    value = state.searchQuery,
                    onValueChange = onSearchQueryChange,
                    placeholder = { Text("Filter file names") },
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
                        .padding(horizontal = 12.dp, vertical = 6.dp),
                )

                HorizontalDivider(modifier = Modifier.padding(top = 4.dp))

                LazyColumn(
                    modifier = Modifier.fillMaxSize(),
                    contentPadding = PaddingValues(bottom = 24.dp),
                ) {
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
                        items(files, key = { "search-file:${it.path}" }) { entry ->
                            FileRow(
                                entry = entry,
                                subtitle = entry.parentFolder.ifEmpty { "/" },
                                depth = 0,
                                isSelected = entry.path == state.activeNote?.path,
                                onClick = { onOpenFileEntry(entry) },
                            )
                        }
                    } else {
                        val visibleRows = flattenVisibleTree(state.treeNodes, state.expandedFolders, depth = 0)
                        items(visibleRows, key = { it.node.id }) { row ->
                            when (val node = row.node) {
                                is VaultTreeNode.FolderNode -> {
                                    FolderRow(
                                        folder = node,
                                        depth = row.depth,
                                        expanded = node.path in state.expandedFolders,
                                        onToggle = { onToggleFolder(node.path) },
                                    )
                                }
                                is VaultTreeNode.FileNode -> {
                                    FileRow(
                                        entry = node.entry,
                                        subtitle = null,
                                        depth = row.depth,
                                        isSelected = node.entry.path == state.activeNote?.path,
                                        onClick = { onOpenFileEntry(node.entry) },
                                    )
                                }
                            }
                        }
                    }
                }
            }
            DrawerTab.SEARCH -> {
                DrawerSearchPane(
                    query = state.vaultSearchQuery,
                    hits = state.vaultSearchHits,
                    error = state.vaultSearchError,
                    onQueryChange = onVaultSearchQueryChange,
                    onOpenPath = onOpenNotePath,
                )
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun TabsBottomSheet(
    tabs: List<NoteTab>,
    activeTabId: String?,
    onSwitchTab: (String) -> Unit,
    onCloseTab: (String) -> Unit,
    onPickNote: () -> Unit,
    onDismiss: () -> Unit,
) {
    ModalBottomSheet(onDismissRequest = onDismiss) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 20.dp)
                .padding(bottom = 28.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text("Tabs (${tabs.size})", style = MaterialTheme.typography.titleLarge)
                OutlinedButton(onClick = onPickNote) {
                    Icon(Icons.Outlined.Add, contentDescription = null)
                    Spacer(modifier = Modifier.width(6.dp))
                    Text("Pick Note")
                }
            }
            Spacer(modifier = Modifier.height(12.dp))
            if (tabs.isEmpty()) {
                Text("No open tabs.", color = MaterialTheme.colorScheme.onSurfaceVariant)
            } else {
                tabs.forEach { tab ->
                    val isActive = tab.id == activeTabId
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable { onSwitchTab(tab.id) }
                            .padding(vertical = 10.dp),
                    ) {
                        Icon(
                            imageVector = Icons.Outlined.Description,
                            contentDescription = null,
                            tint = if (isActive) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        Spacer(modifier = Modifier.width(12.dp))
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                text = tab.title,
                                fontWeight = if (isActive) FontWeight.SemiBold else FontWeight.Normal,
                                color = if (isActive) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurface,
                            )
                            Text(
                                text = tab.currentPath,
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                        IconButton(onClick = { onCloseTab(tab.id) }) {
                            Icon(Icons.Outlined.Close, contentDescription = "Close tab")
                        }
                    }
                }
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun RightSidebarContent(
    note: NoteView,
    selectedPanel: InspectorPanel,
    onSelectPanel: (InspectorPanel) -> Unit,
    onJumpToHeading: (String) -> Unit,
    onOpenInternalLink: (String) -> Unit,
    onOpenSourceNote: (String) -> Unit,
    onSearchTag: (String) -> Unit,
    onDismiss: () -> Unit,
) {
    Column(
        modifier = Modifier
            .fillMaxSize()
            .windowInsetsPadding(WindowInsets.safeDrawing),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 16.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(
                text = MarkdownHtmlBuilder.displayTitle(note.path),
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.SemiBold,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f),
            )
            IconButton(onClick = onDismiss) {
                Icon(Icons.Outlined.Close, contentDescription = "Close right sidebar")
            }
        }
        SecondaryTabRow(selectedTabIndex = selectedPanel.ordinal) {
            InspectorPanel.entries.forEach { panel ->
                Tab(
                    selected = selectedPanel == panel,
                    onClick = { onSelectPanel(panel) },
                    text = { Text(panel.label) },
                )
            }
        }
        LazyColumn(
            modifier = Modifier
                .fillMaxWidth()
                .weight(1f),
            contentPadding = PaddingValues(16.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            when (selectedPanel) {
                InspectorPanel.OUTLINE -> {
                    if (note.headings.isEmpty()) {
                        item { Text("No headings in this note.", color = MaterialTheme.colorScheme.onSurfaceVariant) }
                    } else {
                        items(note.headings) { heading ->
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clickable { onJumpToHeading(heading.heading) }
                                    .padding(start = ((heading.level - 1).coerceAtLeast(0) * 12).dp, top = 6.dp, bottom = 6.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Text(
                                    text = "H${heading.level}",
                                    style = MaterialTheme.typography.labelSmall.copy(fontFamily = FontFamily.Monospace),
                                    color = MaterialTheme.colorScheme.primary,
                                )
                                Spacer(modifier = Modifier.width(8.dp))
                                Text(heading.heading, style = MaterialTheme.typography.bodyMedium)
                            }
                        }
                    }
                }
                InspectorPanel.BACKLINKS -> {
                    if (note.backlinks.isEmpty()) {
                        item { Text("No backlinks point to this note.", color = MaterialTheme.colorScheme.onSurfaceVariant) }
                    } else {
                        items(note.backlinks) { backlink ->
                            Column(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clickable { onOpenSourceNote(backlink.source) }
                                    .padding(vertical = 6.dp),
                            ) {
                                Text(MarkdownHtmlBuilder.displayTitle(backlink.source), fontWeight = FontWeight.Medium)
                                Text(
                                    text = "${backlink.source}:${backlink.line + 1} · ${backlink.original}",
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                        }
                    }
                }
                InspectorPanel.LINKS -> {
                    if (note.links.isEmpty()) {
                        item { Text("No outgoing links in this note.", color = MaterialTheme.colorScheme.onSurfaceVariant) }
                    } else {
                        items(note.links) { link ->
                            Column(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clickable { onOpenInternalLink(link.link) }
                                    .padding(vertical = 6.dp),
                            ) {
                                Text(
                                    text = link.displayText ?: link.link,
                                    color = if (link.resolvedPath != null) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                                Text(
                                    text = link.resolvedPath ?: "Unresolved link",
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                        }
                    }
                }
                InspectorPanel.INFO -> {
                    item { MetadataLine("Path", note.path) }
                    item { MetadataLine("Words", note.words.toString()) }
                    item { MetadataLine("Characters", note.chars.toString()) }
                    items(note.tags) { tag ->
                        Text(
                            text = tag,
                            style = MaterialTheme.typography.bodyMedium.copy(fontFamily = FontFamily.Monospace),
                            color = MaterialTheme.colorScheme.primary,
                            modifier = Modifier
                                .fillMaxWidth()
                                .clickable { onSearchTag(tag) }
                                .padding(vertical = 4.dp),
                        )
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
    isSelected: Boolean,
    onClick: () -> Unit,
) {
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
            tint = if (isSelected) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.size(20.dp),
        )
        Spacer(modifier = Modifier.width(12.dp))
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = entry.name,
                style = MaterialTheme.typography.bodyLarge,
                fontWeight = if (isSelected) FontWeight.SemiBold else FontWeight.Normal,
                color = if (isSelected) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurface,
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
                    text = "Markdown notes open directly in the reading and editing views.",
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
