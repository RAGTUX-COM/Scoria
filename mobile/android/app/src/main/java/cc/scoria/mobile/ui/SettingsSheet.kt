package cc.scoria.mobile.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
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
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.AccountCircle
import androidx.compose.material.icons.outlined.Add
import androidx.compose.material.icons.outlined.ArrowBack
import androidx.compose.material.icons.outlined.CalendarToday
import androidx.compose.material.icons.outlined.CallMerge
import androidx.compose.material.icons.outlined.Check
import androidx.compose.material.icons.outlined.ChevronRight
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material.icons.outlined.ContentCopy
import androidx.compose.material.icons.outlined.CreateNewFolder
import androidx.compose.material.icons.outlined.Dashboard
import androidx.compose.material.icons.outlined.Edit
import androidx.compose.material.icons.outlined.Extension
import androidx.compose.material.icons.outlined.FindInPage
import androidx.compose.material.icons.outlined.History
import androidx.compose.material.icons.outlined.Key
import androidx.compose.material.icons.outlined.Link
import androidx.compose.material.icons.outlined.Palette
import androidx.compose.material.icons.outlined.PhoneAndroid
import androidx.compose.material.icons.outlined.Preview
import androidx.compose.material.icons.outlined.Refresh
import androidx.compose.material.icons.outlined.Remove
import androidx.compose.material.icons.outlined.Search
import androidx.compose.material.icons.outlined.Settings
import androidx.compose.material.icons.outlined.Sync
import androidx.compose.material.icons.outlined.Terminal
import androidx.compose.material.icons.outlined.Timer
import androidx.compose.material.icons.outlined.UnfoldMore
import androidx.compose.material.icons.outlined.Widgets
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import cc.scoria.mobile.AppDateFormat
import cc.scoria.mobile.AppLanguage
import cc.scoria.mobile.MobileSettings
import cc.scoria.mobile.ScoriaBridge
import cc.scoria.mobile.SettingsPatch
import cc.scoria.mobile.VaultInfo
import kotlin.math.roundToInt

private val AccentPresets = listOf(
    "#ff5721" to 0xFFFF5721L,
    "#ca2b27" to 0xFFCA2B27L,
    "#a6462c" to 0xFFA6462CL,
    "#3b82f6" to 0xFF3B82F6L,
    "#8b5cf6" to 0xFF8B5CF6L,
    "#10b981" to 0xFF10B981L,
)

private enum class AndroidSettingsCategory(val title: String) {
    GENERAL("General"),
    APPEARANCE("Appearance"),
    APPEARANCE_SNIPPETS("CSS snippets"),
    INTERFACE("Interface"),
    INTERFACE_NAVIGATION("Navigation"),
    INTERFACE_TOOLBAR("Editor toolbar"),
    INTERFACE_COMMANDS("Editor commands"),
    INTERFACE_PULL_DOWN("Pull-down command"),
    EDITOR("Editor"),
    FILES_AND_LINKS("Files and links"),
    FILES_EXCLUDED("Excluded files"),
    KEYCHAIN("Keychain"),
    CORE_PLUGINS("Core plugins"),
    COMMUNITY_PLUGINS("Community plugins"),
    PLUGIN_BACKLINKS("Backlinks"),
    PLUGIN_CANVAS("Canvas"),
    PLUGIN_COMMAND_PALETTE("Command palette"),
    PLUGIN_DAILY_NOTES("Daily notes"),
    PLUGIN_FILE_RECOVERY("File recovery"),
    PLUGIN_NOTE_COMPOSER("Note composer"),
    PLUGIN_PAGE_PREVIEW("Page preview"),
    PLUGIN_QUICK_SWITCHER("Quick switcher"),
    PLUGIN_SYNC("Sync"),
    PLUGIN_TEMPLATES("Templates"),
}

private data class AndroidSettingsRow(
    val category: AndroidSettingsCategory,
    val title: String,
    val icon: ImageVector,
    val keywords: String,
)

private val OptionRows = listOf(
    AndroidSettingsRow(AndroidSettingsCategory.GENERAL, "General", Icons.Outlined.AccountCircle, "language version vault config about"),
    AndroidSettingsRow(AndroidSettingsCategory.APPEARANCE, "Appearance", Icons.Outlined.Palette, "theme dark light accent font size css snippet"),
    AndroidSettingsRow(AndroidSettingsCategory.INTERFACE, "Interface", Icons.Outlined.PhoneAndroid, "inline title properties readable line"),
    AndroidSettingsRow(AndroidSettingsCategory.EDITOR, "Editor", Icons.Outlined.Edit, "tabs indent tab size strict line breaks default view"),
    AndroidSettingsRow(AndroidSettingsCategory.FILES_AND_LINKS, "Files and links", Icons.Outlined.CreateNewFolder, "files links markdown wikilinks config"),
    AndroidSettingsRow(AndroidSettingsCategory.KEYCHAIN, "Keychain", Icons.Outlined.Key, "credentials secrets passwords"),
    AndroidSettingsRow(AndroidSettingsCategory.CORE_PLUGINS, "Core plugins", Icons.Outlined.Widgets, "plugins built-in core"),
    AndroidSettingsRow(AndroidSettingsCategory.COMMUNITY_PLUGINS, "Community plugins", Icons.Outlined.Extension, "community third party plugins"),
)

private val CorePluginRows = listOf(
    AndroidSettingsRow(AndroidSettingsCategory.PLUGIN_BACKLINKS, "Backlinks", Icons.Outlined.Link, "backlinks linked mentions"),
    AndroidSettingsRow(AndroidSettingsCategory.PLUGIN_CANVAS, "Canvas", Icons.Outlined.Dashboard, "canvas cards"),
    AndroidSettingsRow(AndroidSettingsCategory.PLUGIN_COMMAND_PALETTE, "Command palette", Icons.Outlined.Terminal, "command palette pinned swipe"),
    AndroidSettingsRow(AndroidSettingsCategory.PLUGIN_DAILY_NOTES, "Daily notes", Icons.Outlined.CalendarToday, "daily notes journal"),
    AndroidSettingsRow(AndroidSettingsCategory.PLUGIN_FILE_RECOVERY, "File recovery", Icons.Outlined.History, "history snapshot recovery"),
    AndroidSettingsRow(AndroidSettingsCategory.PLUGIN_NOTE_COMPOSER, "Note composer", Icons.Outlined.CallMerge, "merge notes composer"),
    AndroidSettingsRow(AndroidSettingsCategory.PLUGIN_PAGE_PREVIEW, "Page preview", Icons.Outlined.Preview, "hover preview"),
    AndroidSettingsRow(AndroidSettingsCategory.PLUGIN_QUICK_SWITCHER, "Quick switcher", Icons.Outlined.FindInPage, "quick switcher jump note"),
    AndroidSettingsRow(AndroidSettingsCategory.PLUGIN_SYNC, "Sync", Icons.Outlined.Sync, "sync cloud"),
    AndroidSettingsRow(AndroidSettingsCategory.PLUGIN_TEMPLATES, "Templates", Icons.Outlined.ContentCopy, "templates insert"),
)

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SettingsBottomSheet(
    settings: MobileSettings?,
    info: VaultInfo?,
    selectedLanguage: AppLanguage = AppLanguage.EN,
    dateFormat: AppDateFormat = AppDateFormat.LOCALE_DEFAULT,
    use24HourTime: Boolean = false,
    notifySlowStartup: Boolean = false,
    nativeInterface: Boolean = true,
    fullScreenMode: Boolean = true,
    showEditingModeInStatusBar: Boolean = true,
    pullDownCommandId: String = "command-palette:open",
    pullDownCommandName: String = "Command palette: Open command palette",
    onSelectLanguage: (AppLanguage) -> Unit = {},
    onSelectDateFormat: (AppDateFormat) -> Unit = {},
    onSetUse24HourTime: (Boolean) -> Unit = {},
    onSetNotifySlowStartup: (Boolean) -> Unit = {},
    onSetNativeInterface: (Boolean) -> Unit = {},
    onSetFullScreenMode: (Boolean) -> Unit = {},
    onSetShowEditingModeInStatusBar: (Boolean) -> Unit = {},
    onSelectPullDownCommand: (String, String) -> Unit = { _, _ -> },
    onPatch: (SettingsPatch) -> Unit,
    onDismiss: () -> Unit,
) {
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    var selectedCategory by remember { mutableStateOf<AndroidSettingsCategory?>(null) }
    var searchQuery by remember { mutableStateOf("") }

    BackHandler(enabled = selectedCategory != null) {
        selectedCategory = null
    }

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        dragHandle = null,
        containerColor = MaterialTheme.colorScheme.background,
    ) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .windowInsetsPadding(WindowInsets.safeDrawing),
        ) {
            val activeCategory = selectedCategory
            if (activeCategory == null) {
                val q = searchQuery.trim()
                val filteredOptions = if (q.isEmpty()) {
                    OptionRows
                } else {
                    OptionRows.filter {
                        it.title.contains(q, ignoreCase = true) || it.keywords.contains(q, ignoreCase = true)
                    }
                }
                val filteredCore = if (q.isEmpty()) {
                    CorePluginRows
                } else {
                    CorePluginRows.filter {
                        it.title.contains(q, ignoreCase = true) || it.keywords.contains(q, ignoreCase = true)
                    }
                }

                LazyColumn(
                    modifier = Modifier.fillMaxSize(),
                    contentPadding = PaddingValues(start = 16.dp, top = 66.dp, end = 16.dp, bottom = 92.dp),
                    verticalArrangement = Arrangement.spacedBy(20.dp),
                ) {
                    if (filteredOptions.isNotEmpty()) {
                        item(key = "options-section") {
                            SettingsGroupCard(
                                title = "Options",
                                rows = filteredOptions,
                                onSelect = { selectedCategory = it },
                            )
                        }
                    }
                    if (filteredCore.isNotEmpty()) {
                        item(key = "core-section") {
                            SettingsGroupCard(
                                title = "Core plugins",
                                rows = filteredCore,
                                onSelect = { selectedCategory = it },
                            )
                        }
                    }
                    if (filteredOptions.isEmpty() && filteredCore.isEmpty()) {
                        item(key = "empty") {
                            Text(
                                text = "No matching settings.",
                                style = MaterialTheme.typography.bodyMedium,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                modifier = Modifier.padding(top = 24.dp, start = 8.dp),
                            )
                        }
                    }
                }

                Box(
                    modifier = Modifier
                        .align(Alignment.TopCenter)
                        .fillMaxWidth()
                        .background(
                            Brush.verticalGradient(
                                0.0f to MaterialTheme.colorScheme.background,
                                0.72f to MaterialTheme.colorScheme.background.copy(alpha = 0.92f),
                                1.0f to Color.Transparent,
                            ),
                        )
                        .padding(start = 16.dp, top = 10.dp, end = 16.dp, bottom = 14.dp),
                ) {
                    Text(
                        text = "Settings",
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.SemiBold,
                        modifier = Modifier.align(Alignment.Center),
                    )
                    Surface(
                        shape = CircleShape,
                        color = MaterialTheme.colorScheme.surfaceContainerHigh.copy(alpha = 0.92f),
                        border = BorderStroke(0.75.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.45f)),
                        modifier = Modifier
                            .align(Alignment.CenterEnd)
                            .size(38.dp)
                            .clip(CircleShape)
                            .clickable(onClick = onDismiss),
                    ) {
                        Box(contentAlignment = Alignment.Center) {
                            Icon(
                                Icons.Outlined.Close,
                                contentDescription = "Close settings",
                                modifier = Modifier.size(18.dp),
                            )
                        }
                    }
                }

                Surface(
                    shape = CircleShape,
                    color = MaterialTheme.colorScheme.surfaceContainerHigh.copy(alpha = 0.96f),
                    border = BorderStroke(0.75.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.5f)),
                    modifier = Modifier
                        .align(Alignment.BottomCenter)
                        .fillMaxWidth()
                        .padding(horizontal = 16.dp, vertical = 12.dp)
                        .height(46.dp),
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
                            if (searchQuery.isEmpty()) {
                                Text(
                                    text = "Search settings...",
                                    style = MaterialTheme.typography.bodyLarge,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                            BasicTextField(
                                value = searchQuery,
                                onValueChange = { searchQuery = it },
                                singleLine = true,
                                textStyle = TextStyle(
                                    color = MaterialTheme.colorScheme.onSurface,
                                    fontSize = 16.sp,
                                ),
                                cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
                                modifier = Modifier.fillMaxWidth(),
                            )
                        }
                        if (searchQuery.isNotEmpty()) {
                            IconButton(
                                onClick = { searchQuery = "" },
                                modifier = Modifier.size(28.dp),
                            ) {
                                Icon(
                                    Icons.Outlined.Close,
                                    contentDescription = "Clear search",
                                    modifier = Modifier.size(16.dp),
                                )
                            }
                        }
                    }
                }
            } else {
                val uriHandler = LocalUriHandler.current
                Box(modifier = Modifier.fillMaxSize()) {
                    LazyColumn(
                        modifier = Modifier.fillMaxSize(),
                        contentPadding = PaddingValues(start = 16.dp, top = 66.dp, end = 16.dp, bottom = 32.dp),
                        verticalArrangement = Arrangement.spacedBy(20.dp),
                    ) {
                        settingsDetailItems(
                            category = activeCategory,
                            settings = settings,
                            info = info,
                            selectedLanguage = selectedLanguage,
                            dateFormat = dateFormat,
                            use24HourTime = use24HourTime,
                            notifySlowStartup = notifySlowStartup,
                            nativeInterface = nativeInterface,
                            fullScreenMode = fullScreenMode,
                            showEditingModeInStatusBar = showEditingModeInStatusBar,
                            pullDownCommandId = pullDownCommandId,
                            pullDownCommandName = pullDownCommandName,
                            onSelectLanguage = onSelectLanguage,
                            onSelectDateFormat = onSelectDateFormat,
                            onSetUse24HourTime = onSetUse24HourTime,
                            onSetNotifySlowStartup = onSetNotifySlowStartup,
                            onSetNativeInterface = onSetNativeInterface,
                            onSetFullScreenMode = onSetFullScreenMode,
                            onSetShowEditingModeInStatusBar = onSetShowEditingModeInStatusBar,
                            onSelectPullDownCommand = { id, name ->
                                onSelectPullDownCommand(id, name)
                                selectedCategory = AndroidSettingsCategory.INTERFACE
                            },
                            onOpenHelp = {
                                runCatching { uriHandler.openUri("https://github.com/MarsLuay/Scoria") }
                            },
                            onPatch = onPatch,
                            onSelectCategory = { cat: AndroidSettingsCategory -> selectedCategory = cat },
                        )
                    }

                    Box(
                        modifier = Modifier
                            .align(Alignment.TopCenter)
                            .fillMaxWidth()
                            .background(
                                Brush.verticalGradient(
                                    0.0f to MaterialTheme.colorScheme.background,
                                    0.72f to MaterialTheme.colorScheme.background.copy(alpha = 0.92f),
                                    1.0f to Color.Transparent,
                                ),
                            )
                            .padding(start = 16.dp, top = 10.dp, end = 16.dp, bottom = 14.dp),
                    ) {
                        Surface(
                            shape = CircleShape,
                            color = MaterialTheme.colorScheme.surfaceContainerHigh.copy(alpha = 0.92f),
                            border = BorderStroke(0.75.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.45f)),
                            modifier = Modifier
                                .align(Alignment.CenterStart)
                                .size(38.dp)
                                .clip(CircleShape)
                                .clickable { selectedCategory = null },
                        ) {
                            Box(contentAlignment = Alignment.Center) {
                                Icon(
                                    Icons.Outlined.ArrowBack,
                                    contentDescription = "Back",
                                    modifier = Modifier.size(18.dp),
                                )
                            }
                        }

                        Text(
                            text = activeCategory.title,
                            style = MaterialTheme.typography.titleMedium,
                            fontWeight = FontWeight.SemiBold,
                            modifier = Modifier.align(Alignment.Center),
                        )

                        Surface(
                            shape = CircleShape,
                            color = MaterialTheme.colorScheme.surfaceContainerHigh.copy(alpha = 0.92f),
                            border = BorderStroke(0.75.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.45f)),
                            modifier = Modifier
                                .align(Alignment.CenterEnd)
                                .size(38.dp)
                                .clip(CircleShape)
                                .clickable(onClick = onDismiss),
                        ) {
                            Box(contentAlignment = Alignment.Center) {
                                Icon(
                                    Icons.Outlined.Close,
                                    contentDescription = "Close settings",
                                    modifier = Modifier.size(18.dp),
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun SettingsGroupCard(
    title: String,
    rows: List<AndroidSettingsRow>,
    onSelect: (AndroidSettingsCategory) -> Unit,
) {
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Text(
            text = title,
            style = MaterialTheme.typography.bodyMedium,
            fontWeight = FontWeight.Medium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(horizontal = 8.dp),
        )
        Surface(
            shape = RoundedCornerShape(22.dp),
            color = MaterialTheme.colorScheme.surfaceContainer,
            border = BorderStroke(0.75.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.35f)),
            modifier = Modifier.fillMaxWidth(),
        ) {
            Column {
                rows.forEachIndexed { index, row ->
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable { onSelect(row.category) }
                            .padding(horizontal = 16.dp, vertical = 14.dp),
                    ) {
                        Icon(
                            imageVector = row.icon,
                            contentDescription = null,
                            tint = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier.size(20.dp),
                        )
                        Spacer(modifier = Modifier.width(14.dp))
                        Text(
                            text = row.title,
                            style = MaterialTheme.typography.bodyLarge,
                            modifier = Modifier.weight(1f),
                        )
                        Icon(
                            imageVector = Icons.Outlined.ChevronRight,
                            contentDescription = null,
                            tint = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.65f),
                            modifier = Modifier.size(18.dp),
                        )
                    }
                    if (index < rows.lastIndex) {
                        HorizontalDivider(
                            modifier = Modifier.padding(start = 50.dp),
                            color = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.35f),
                        )
                    }
                }
            }
        }
    }
}

private fun androidx.compose.foundation.lazy.LazyListScope.settingsDetailItems(
    category: AndroidSettingsCategory,
    settings: MobileSettings?,
    info: VaultInfo?,
    selectedLanguage: AppLanguage,
    dateFormat: AppDateFormat,
    use24HourTime: Boolean,
    notifySlowStartup: Boolean,
    nativeInterface: Boolean,
    fullScreenMode: Boolean,
    showEditingModeInStatusBar: Boolean,
    pullDownCommandId: String,
    pullDownCommandName: String,
    onSelectLanguage: (AppLanguage) -> Unit,
    onSelectDateFormat: (AppDateFormat) -> Unit,
    onSetUse24HourTime: (Boolean) -> Unit,
    onSetNotifySlowStartup: (Boolean) -> Unit,
    onSetNativeInterface: (Boolean) -> Unit,
    onSetFullScreenMode: (Boolean) -> Unit,
    onSetShowEditingModeInStatusBar: (Boolean) -> Unit,
    onSelectPullDownCommand: (String, String) -> Unit,
    onOpenHelp: () -> Unit,
    onPatch: (SettingsPatch) -> Unit,
    onSelectCategory: (AndroidSettingsCategory) -> Unit,
) {
    when (category) {
        AndroidSettingsCategory.GENERAL -> {
            item(key = "general-primary") {
                Surface(
                    shape = RoundedCornerShape(22.dp),
                    color = MaterialTheme.colorScheme.surfaceContainer,
                    border = BorderStroke(0.75.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.35f)),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Column {
                        Text(
                            text = "Version ${ScoriaBridge.version}",
                            style = MaterialTheme.typography.bodyLarge,
                            modifier = Modifier.padding(16.dp),
                        )
                        HorizontalDivider(
                            modifier = Modifier.padding(horizontal = 16.dp),
                            color = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.35f),
                        )
                        Column(
                            verticalArrangement = Arrangement.spacedBy(12.dp),
                            modifier = Modifier.padding(16.dp),
                        ) {
                            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                Text("Language", style = MaterialTheme.typography.bodyLarge)
                                Text(
                                    "Change the display language.",
                                    style = MaterialTheme.typography.bodyMedium,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                            SettingsDropdownButton(
                                selectedLabel = selectedLanguage.displayName,
                                options = AppLanguage.entries.map { it to it.displayName },
                                onSelect = onSelectLanguage,
                            )
                        }
                        HorizontalDivider(
                            modifier = Modifier.padding(horizontal = 16.dp),
                            color = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.35f),
                        )
                        Column(
                            verticalArrangement = Arrangement.spacedBy(12.dp),
                            modifier = Modifier.padding(16.dp),
                        ) {
                            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                Text("Help", style = MaterialTheme.typography.bodyLarge)
                                Text(
                                    "Learn how to use Scoria and get help from the community.",
                                    style = MaterialTheme.typography.bodyMedium,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                            Surface(
                                shape = RoundedCornerShape(14.dp),
                                color = MaterialTheme.colorScheme.surfaceContainerHigh,
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .height(44.dp)
                                    .clip(RoundedCornerShape(14.dp))
                                    .clickable(onClick = onOpenHelp),
                            ) {
                                Box(contentAlignment = Alignment.Center) {
                                    Text("Open", style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.Medium)
                                }
                            }
                        }
                    }
                }
            }
            item(key = "general-formats") {
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Text(
                        text = "Formats",
                        style = MaterialTheme.typography.bodyMedium,
                        fontWeight = FontWeight.Medium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.padding(horizontal = 8.dp),
                    )
                    Surface(
                        shape = RoundedCornerShape(22.dp),
                        color = MaterialTheme.colorScheme.surfaceContainer,
                        border = BorderStroke(0.75.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.35f)),
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Column {
                            Column(
                                verticalArrangement = Arrangement.spacedBy(12.dp),
                                modifier = Modifier.padding(16.dp),
                            ) {
                                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                    Text("Date format", style = MaterialTheme.typography.bodyLarge)
                                    Text(
                                        "Choose how dates are displayed throughout the app.",
                                        style = MaterialTheme.typography.bodyMedium,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    )
                                }
                                SettingsDropdownButton(
                                    selectedLabel = dateFormat.displayName,
                                    options = AppDateFormat.entries.map { it to it.displayName },
                                    onSelect = onSelectDateFormat,
                                )
                            }
                            HorizontalDivider(
                                modifier = Modifier.padding(horizontal = 16.dp),
                                color = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.35f),
                            )
                            Box(modifier = Modifier.padding(horizontal = 16.dp, vertical = 10.dp)) {
                                SwitchRow(
                                    label = "24-hour time",
                                    checked = use24HourTime,
                                    onCheckedChange = onSetUse24HourTime,
                                )
                            }
                        }
                    }
                }
            }
            item(key = "general-advanced") {
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Text(
                        text = "Advanced",
                        style = MaterialTheme.typography.bodyMedium,
                        fontWeight = FontWeight.Medium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.padding(horizontal = 8.dp),
                    )
                    Surface(
                        shape = RoundedCornerShape(22.dp),
                        color = MaterialTheme.colorScheme.surfaceContainer,
                        border = BorderStroke(0.75.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.35f)),
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(12.dp),
                            modifier = Modifier.padding(16.dp),
                        ) {
                            Column(
                                verticalArrangement = Arrangement.spacedBy(4.dp),
                                modifier = Modifier.weight(1f),
                            ) {
                                Text("Notify if startup takes longer than expected", style = MaterialTheme.typography.bodyLarge)
                                Text(
                                    "Diagnose issues with your app by seeing what is causing the app to load slowly.",
                                    style = MaterialTheme.typography.bodyMedium,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                            Icon(
                                Icons.Outlined.Timer,
                                contentDescription = null,
                                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                                modifier = Modifier.size(18.dp),
                            )
                            Switch(
                                checked = notifySlowStartup,
                                onCheckedChange = onSetNotifySlowStartup,
                            )
                        }
                    }
                }
            }
        }

        AndroidSettingsCategory.APPEARANCE -> {
            if (settings == null) {
                item { SettingsEmptyCard("Open a vault to configure appearance settings.") }
            } else {
                item(key = "appearance-main") {
                    var editingFontLabel by remember { mutableStateOf<Pair<String, String?>?>(null) }
                    var fontDraft by remember { mutableStateOf("") }
                    var showManageThemes by remember { mutableStateOf(false) }

                    if (showManageThemes) {
                        androidx.compose.material3.AlertDialog(
                            onDismissRequest = { showManageThemes = false },
                            title = { Text("Manage themes") },
                            text = {
                                Text(
                                    if (settings.availableThemes.isNotEmpty()) {
                                        "Installed themes appear in the dropdown menu. Place Obsidian theme folders under .obsidian/themes/."
                                    } else {
                                        "No community themes installed yet. Place Obsidian theme folders under .obsidian/themes/."
                                    },
                                )
                            },
                            confirmButton = { TextButton(onClick = { showManageThemes = false }) { Text("OK") } },
                        )
                    }

                    editingFontLabel?.let { (label, _) ->
                        androidx.compose.material3.AlertDialog(
                            onDismissRequest = { editingFontLabel = null },
                            title = { Text(label) },
                            text = {
                                OutlinedTextField(
                                    value = fontDraft,
                                    onValueChange = { fontDraft = it },
                                    singleLine = true,
                                    placeholder = { Text("Font family name(s)") },
                                )
                            },
                            confirmButton = {
                                TextButton(onClick = {
                                    when (label) {
                                        "Interface font" -> onPatch(SettingsPatch(interfaceFontFamily = fontDraft))
                                        "Text font" -> onPatch(SettingsPatch(textFontFamily = fontDraft))
                                        "Monospace font" -> onPatch(SettingsPatch(monospaceFontFamily = fontDraft))
                                    }
                                    editingFontLabel = null
                                }) { Text("Save") }
                            },
                            dismissButton = {
                                TextButton(onClick = {
                                    when (label) {
                                        "Interface font" -> onPatch(SettingsPatch(interfaceFontFamily = ""))
                                        "Text font" -> onPatch(SettingsPatch(textFontFamily = ""))
                                        "Monospace font" -> onPatch(SettingsPatch(monospaceFontFamily = ""))
                                    }
                                    editingFontLabel = null
                                }) { Text("Reset") }
                            },
                        )
                    }

                    Column(verticalArrangement = Arrangement.spacedBy(20.dp)) {
                        Surface(
                            shape = RoundedCornerShape(22.dp),
                            color = MaterialTheme.colorScheme.surfaceContainer,
                            border = BorderStroke(0.75.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.35f)),
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Column {
                                Column(verticalArrangement = Arrangement.spacedBy(12.dp), modifier = Modifier.padding(16.dp)) {
                                    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                        Text("Base color scheme", style = MaterialTheme.typography.bodyLarge)
                                        Text(
                                            "Choose Scoria's default color scheme.",
                                            style = MaterialTheme.typography.bodyMedium,
                                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                                        )
                                    }
                                    val schemeLabel = when (settings.theme) {
                                        "moonstone" -> "Light"
                                        "obsidian" -> "Dark"
                                        else -> "Adapt to system"
                                    }
                                    SettingsDropdownButton(
                                        selectedLabel = schemeLabel,
                                        options = listOf("system" to "Adapt to system", "moonstone" to "Light", "obsidian" to "Dark"),
                                        onSelect = { onPatch(SettingsPatch(theme = it)) },
                                    )
                                }
                                SettingsCardDivider()
                                Column(verticalArrangement = Arrangement.spacedBy(10.dp), modifier = Modifier.padding(16.dp)) {
                                    Row(
                                        verticalAlignment = Alignment.CenterVertically,
                                        modifier = Modifier.fillMaxWidth(),
                                    ) {
                                        Column(verticalArrangement = Arrangement.spacedBy(4.dp), modifier = Modifier.weight(1f)) {
                                            Text("Accent color", style = MaterialTheme.typography.bodyLarge)
                                            Text(
                                                "Choose the accent color used throughout the app.",
                                                style = MaterialTheme.typography.bodyMedium,
                                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                            )
                                        }
                                        IconButton(onClick = { onPatch(SettingsPatch(accentColor = "")) }) {
                                            Icon(Icons.Outlined.Refresh, contentDescription = "Reset accent color")
                                        }
                                    }
                                    Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                                        AccentPresets.forEach { (hex, argb) ->
                                            val selected = settings.accentColor.equals(hex, ignoreCase = true)
                                            Surface(
                                                shape = CircleShape,
                                                color = Color(argb),
                                                border = if (selected) BorderStroke(2.dp, MaterialTheme.colorScheme.onSurface) else null,
                                                modifier = Modifier
                                                    .size(30.dp)
                                                    .clickable { onPatch(SettingsPatch(accentColor = hex)) },
                                            ) {}
                                        }
                                    }
                                }
                                SettingsCardDivider()
                                Column(verticalArrangement = Arrangement.spacedBy(12.dp), modifier = Modifier.padding(16.dp)) {
                                    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                        Text("Themes", style = MaterialTheme.typography.bodyLarge)
                                        Text(
                                            "Manage installed themes and browse community themes.",
                                            style = MaterialTheme.typography.bodyMedium,
                                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                                        )
                                    }
                                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp), modifier = Modifier.fillMaxWidth()) {
                                        Box(modifier = Modifier.weight(1f)) {
                                            SettingsDropdownButton(
                                                selectedLabel = settings.cssTheme ?: "Default",
                                                options = listOf("" to "Default") + settings.availableThemes.map { it to it },
                                                onSelect = { onPatch(SettingsPatch(cssTheme = it)) },
                                            )
                                        }
                                        Surface(
                                            shape = RoundedCornerShape(14.dp),
                                            color = MaterialTheme.colorScheme.surfaceContainerHigh,
                                            modifier = Modifier
                                                .weight(1f)
                                                .height(44.dp)
                                                .clip(RoundedCornerShape(14.dp))
                                                .clickable { showManageThemes = true },
                                        ) {
                                            Box(contentAlignment = Alignment.Center) {
                                                Text("Manage", style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.Medium)
                                            }
                                        }
                                    }
                                }
                                SettingsCardDivider()
                                Column(verticalArrangement = Arrangement.spacedBy(4.dp), modifier = Modifier.padding(16.dp)) {
                                    Text("Current community themes", style = MaterialTheme.typography.bodyLarge)
                                    Text(
                                        if (settings.availableThemes.size == 1) {
                                            "You currently have 1 theme installed."
                                        } else {
                                            "You currently have ${settings.availableThemes.size} themes installed."
                                        },
                                        style = MaterialTheme.typography.bodyMedium,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    )
                                }
                                SettingsCardDivider()
                                Row(
                                    verticalAlignment = Alignment.CenterVertically,
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .clickable { onSelectCategory(AndroidSettingsCategory.APPEARANCE_SNIPPETS) }
                                        .padding(16.dp),
                                ) {
                                    Column(verticalArrangement = Arrangement.spacedBy(4.dp), modifier = Modifier.weight(1f)) {
                                        Text("CSS snippets", style = MaterialTheme.typography.bodyLarge)
                                        Text(
                                            "Manage your collection of CSS files for tweaking the app's appearance.",
                                            style = MaterialTheme.typography.bodyMedium,
                                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                                        )
                                    }
                                    Text(
                                        "${settings.enabledCssSnippets.size} enabled",
                                        style = MaterialTheme.typography.bodyMedium,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    )
                                    Spacer(modifier = Modifier.width(6.dp))
                                    Icon(Icons.Outlined.ChevronRight, contentDescription = null, modifier = Modifier.size(18.dp))
                                }
                            }
                        }

                        Text(
                            text = "Font",
                            style = MaterialTheme.typography.bodyMedium,
                            fontWeight = FontWeight.Medium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier.padding(horizontal = 8.dp),
                        )

                        Surface(
                            shape = RoundedCornerShape(22.dp),
                            color = MaterialTheme.colorScheme.surfaceContainer,
                            border = BorderStroke(0.75.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.35f)),
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Column {
                                SettingsDisclosureItem(
                                    title = "Interface font",
                                    subtitle = settings.interfaceFontFamily ?: "Set base font for all of Scoria.",
                                ) {
                                    fontDraft = settings.interfaceFontFamily ?: ""
                                    editingFontLabel = "Interface font" to settings.interfaceFontFamily
                                }
                                SettingsCardDivider()
                                SettingsDisclosureItem(
                                    title = "Text font",
                                    subtitle = settings.textFontFamily ?: "Set font for editing and reading views.",
                                ) {
                                    fontDraft = settings.textFontFamily ?: ""
                                    editingFontLabel = "Text font" to settings.textFontFamily
                                }
                                SettingsCardDivider()
                                SettingsDisclosureItem(
                                    title = "Monospace font",
                                    subtitle = settings.monospaceFontFamily ?: "Set font for places like code blocks and frontmatter.",
                                ) {
                                    fontDraft = settings.monospaceFontFamily ?: ""
                                    editingFontLabel = "Monospace font" to settings.monospaceFontFamily
                                }
                                SettingsCardDivider()
                                SettingsCapsuleStepperRow(
                                    title = "Font size",
                                    subtitle = "Font size in pixels that affects editing and reading views.",
                                    value = settings.baseFontSize,
                                    canDecrement = settings.baseFontSize > 12,
                                    canIncrement = settings.baseFontSize < 28,
                                    onReset = { onPatch(SettingsPatch(baseFontSize = 16)) },
                                    onDecrement = { onPatch(SettingsPatch(baseFontSize = settings.baseFontSize - 1)) },
                                    onIncrement = { onPatch(SettingsPatch(baseFontSize = settings.baseFontSize + 1)) },
                                )
                                SettingsCardDivider()
                                SettingsDescriptionToggleRow(
                                    title = "Quick font size adjustment",
                                    subtitle = "Adjust the font size using Ctrl + Scroll, or using the trackpad pinch-zoom gesture.",
                                    checked = settings.baseFontSizeAction,
                                    onCheckedChange = { onPatch(SettingsPatch(baseFontSizeAction = it)) },
                                )
                            }
                        }
                    }
                }
            }
        }

        AndroidSettingsCategory.APPEARANCE_SNIPPETS -> {
            if (settings == null || settings.availableSnippets.isEmpty()) {
                item { SettingsEmptyCard("No CSS snippets found. Add .css files to .obsidian/snippets/ to toggle them here.") }
            } else {
                item {
                    Surface(
                        shape = RoundedCornerShape(22.dp),
                        color = MaterialTheme.colorScheme.surfaceContainer,
                        border = BorderStroke(0.75.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.35f)),
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Column {
                            settings.availableSnippets.forEachIndexed { idx, snippet ->
                                Box(modifier = Modifier.padding(horizontal = 16.dp, vertical = 10.dp)) {
                                    SwitchRow(
                                        label = snippet,
                                        checked = snippet in settings.enabledCssSnippets,
                                        onCheckedChange = { on ->
                                            val next = settings.enabledCssSnippets.toMutableList()
                                            if (on && snippet !in next) next.add(snippet) else next.remove(snippet)
                                            onPatch(SettingsPatch(enabledCssSnippets = next))
                                        },
                                    )
                                }
                                if (idx < settings.availableSnippets.lastIndex) SettingsCardDivider()
                            }
                        }
                    }
                }
            }
        }

        AndroidSettingsCategory.INTERFACE -> {
            item(key = "interface-main") {
                Column(verticalArrangement = Arrangement.spacedBy(20.dp)) {
                    Surface(
                        shape = RoundedCornerShape(22.dp),
                        color = MaterialTheme.colorScheme.surfaceContainer,
                        border = BorderStroke(0.75.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.35f)),
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Column {
                            SettingsDescriptionToggleRow(
                                title = "Native interface",
                                subtitle = "Use native buttons, menus, and search fields. They will not be affected by your theme.",
                                checked = nativeInterface,
                                onCheckedChange = onSetNativeInterface,
                            )
                            SettingsCardDivider()
                            SettingsDescriptionToggleRow(
                                title = "Full screen",
                                subtitle = "Automatically hide interface elements while reading.",
                                checked = fullScreenMode,
                                onCheckedChange = onSetFullScreenMode,
                            )
                        }
                    }

                    Text(
                        text = "Controls",
                        style = MaterialTheme.typography.bodyMedium,
                        fontWeight = FontWeight.Medium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.padding(horizontal = 8.dp),
                    )

                    Surface(
                        shape = RoundedCornerShape(22.dp),
                        color = MaterialTheme.colorScheme.surfaceContainer,
                        border = BorderStroke(0.75.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.35f)),
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Column {
                            SettingsDisclosureItem(
                                title = "Navigation",
                                subtitle = "Choose the buttons along the bottom of the screen.",
                            ) { onSelectCategory(AndroidSettingsCategory.INTERFACE_NAVIGATION) }
                            SettingsCardDivider()
                            SettingsDisclosureItem(
                                title = "Editor toolbar",
                                subtitle = "Choose the buttons above the keyboard.",
                            ) { onSelectCategory(AndroidSettingsCategory.INTERFACE_TOOLBAR) }
                            SettingsCardDivider()
                            SettingsDisclosureItem(
                                title = "Editor commands",
                                subtitle = "Manage toolbar options",
                            ) { onSelectCategory(AndroidSettingsCategory.INTERFACE_COMMANDS) }
                            SettingsCardDivider()
                            Column(verticalArrangement = Arrangement.spacedBy(12.dp), modifier = Modifier.padding(16.dp)) {
                                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                    Text("Pull-down command", style = MaterialTheme.typography.bodyLarge)
                                    Text(
                                        "Configure which command to trigger when pulling down from the top. The current command is set to \"$pullDownCommandName\".",
                                        style = MaterialTheme.typography.bodyMedium,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    )
                                }
                                Surface(
                                    shape = RoundedCornerShape(14.dp),
                                    color = MaterialTheme.colorScheme.surfaceContainerHigh,
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .height(44.dp)
                                        .clip(RoundedCornerShape(14.dp))
                                        .clickable { onSelectCategory(AndroidSettingsCategory.INTERFACE_PULL_DOWN) },
                                ) {
                                    Box(contentAlignment = Alignment.Center) {
                                        Text("Configure", style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.Medium)
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        AndroidSettingsCategory.INTERFACE_PULL_DOWN -> {
            val presets = listOf(
                "command-palette:open" to "Command palette: Open command palette",
                "switcher:open" to "Quick switcher: Open quick switcher",
                "file-explorer:new-file" to "Create new note",
                "global-search:open" to "Search: Search in all files",
                "app:open-settings" to "Open settings",
                "markdown:toggle-preview" to "Toggle reading view",
            )
            item {
                Surface(
                    shape = RoundedCornerShape(22.dp),
                    color = MaterialTheme.colorScheme.surfaceContainer,
                    border = BorderStroke(0.75.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.35f)),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Column {
                        presets.forEachIndexed { idx, (id, name) ->
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clickable { onSelectPullDownCommand(id, name) }
                                    .padding(16.dp),
                            ) {
                                Text(name, style = MaterialTheme.typography.bodyLarge, modifier = Modifier.weight(1f))
                                if (pullDownCommandId == id) {
                                    Icon(
                                        Icons.Outlined.Check,
                                        contentDescription = "Selected",
                                        tint = MaterialTheme.colorScheme.primary,
                                        modifier = Modifier.size(18.dp),
                                    )
                                }
                            }
                            if (idx < presets.lastIndex) SettingsCardDivider()
                        }
                    }
                }
            }
        }

        AndroidSettingsCategory.INTERFACE_NAVIGATION -> {
            item { SettingsEmptyCard("Bottom navigation includes Open tabs, Quick switcher, and New note.") }
        }

        AndroidSettingsCategory.INTERFACE_TOOLBAR, AndroidSettingsCategory.INTERFACE_COMMANDS -> {
            item { SettingsEmptyCard("The mobile editor toolbar includes Embed, Command palette, Wikilink, Undo, Redo, Formatting strip, Lists, and Indentation actions.") }
        }

        AndroidSettingsCategory.EDITOR -> {
            if (settings == null) {
                item { SettingsEmptyCard("Open a vault to configure editor settings.") }
            } else {
                item(key = "editor-all") {
                    Column(verticalArrangement = Arrangement.spacedBy(20.dp)) {
                        Surface(
                            shape = RoundedCornerShape(22.dp),
                            color = MaterialTheme.colorScheme.surfaceContainer,
                            border = BorderStroke(0.75.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.35f)),
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Column {
                                Column(verticalArrangement = Arrangement.spacedBy(12.dp), modifier = Modifier.padding(16.dp)) {
                                    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                        Text("Default view for new tabs", style = MaterialTheme.typography.bodyLarge)
                                        Text(
                                            "The default view that a new Markdown tab gets opened in.",
                                            style = MaterialTheme.typography.bodyMedium,
                                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                                        )
                                    }
                                    SettingsDropdownButton(
                                        selectedLabel = if (settings.defaultViewMode == "source") "Edit" else "Reading",
                                        options = listOf("source" to "Edit", "preview" to "Reading"),
                                        onSelect = { onPatch(SettingsPatch(defaultViewMode = it)) },
                                    )
                                }
                                SettingsCardDivider()
                                SettingsDescriptionToggleRow(
                                    title = "Show editing mode in status bar",
                                    subtitle = "Show the editing mode toggle in the status bar.",
                                    checked = showEditingModeInStatusBar,
                                    onCheckedChange = onSetShowEditingModeInStatusBar,
                                )
                            }
                        }

                        Text(
                            text = "Display",
                            style = MaterialTheme.typography.bodyMedium,
                            fontWeight = FontWeight.Medium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier.padding(horizontal = 8.dp),
                        )

                        Surface(
                            shape = RoundedCornerShape(22.dp),
                            color = MaterialTheme.colorScheme.surfaceContainer,
                            border = BorderStroke(0.75.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.35f)),
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Column {
                                SettingsDescriptionToggleRow(
                                    title = "Inline title",
                                    subtitle = "Display the filename as an editable title inline with the file contents.",
                                    checked = settings.showInlineTitle,
                                    onCheckedChange = { onPatch(SettingsPatch(showInlineTitle = it)) },
                                )
                                SettingsCardDivider()
                                SettingsDescriptionToggleRow(
                                    title = "Readable line length",
                                    subtitle = "Limit maximum line length. Less content fits onscreen, but long blocks of text are more readable.",
                                    checked = settings.readableLineLength,
                                    onCheckedChange = { onPatch(SettingsPatch(readableLineLength = it)) },
                                )
                                SettingsCardDivider()
                                SettingsDescriptionToggleRow(
                                    title = "Strict line breaks",
                                    subtitle = "Markdown specs ignore single line breaks in reading view. Turn this off to make single line breaks visible.",
                                    checked = settings.strictLineBreaks,
                                    onCheckedChange = { onPatch(SettingsPatch(strictLineBreaks = it)) },
                                )
                                SettingsCardDivider()
                                Column(verticalArrangement = Arrangement.spacedBy(12.dp), modifier = Modifier.padding(16.dp)) {
                                    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                        Text("Properties in document", style = MaterialTheme.typography.bodyLarge)
                                        Text(
                                            "Choose how properties are displayed at the top of notes. Select \"source\" to show properties as raw YAML.",
                                            style = MaterialTheme.typography.bodyMedium,
                                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                                        )
                                    }
                                    SettingsDropdownButton(
                                        selectedLabel = settings.propertiesInDocument.replaceFirstChar { it.uppercase() },
                                        options = listOf("visible" to "Visible", "hidden" to "Hidden", "source" to "Source"),
                                        onSelect = { onPatch(SettingsPatch(propertiesInDocument = it)) },
                                    )
                                }
                                SettingsCardDivider()
                                SettingsDescriptionToggleRow(
                                    title = "Fold heading",
                                    subtitle = "Lets you fold all content under a heading.",
                                    checked = settings.foldHeading,
                                    onCheckedChange = { onPatch(SettingsPatch(foldHeading = it)) },
                                )
                                SettingsCardDivider()
                                SettingsDescriptionToggleRow(
                                    title = "Fold indent",
                                    subtitle = "Lets you fold part of an indentation, such as lists.",
                                    checked = settings.foldIndent,
                                    onCheckedChange = { onPatch(SettingsPatch(foldIndent = it)) },
                                )
                                SettingsCardDivider()
                                SettingsDescriptionToggleRow(
                                    title = "Line numbers",
                                    subtitle = "Show line numbers in the gutter.",
                                    checked = settings.showLineNumber,
                                    onCheckedChange = { onPatch(SettingsPatch(showLineNumber = it)) },
                                )
                                SettingsCardDivider()
                                SettingsDescriptionToggleRow(
                                    title = "Indentation guides",
                                    subtitle = "Show vertical relationship lines between list items.",
                                    checked = settings.showIndentGuide,
                                    onCheckedChange = { onPatch(SettingsPatch(showIndentGuide = it)) },
                                )
                                SettingsCardDivider()
                                SettingsDescriptionToggleRow(
                                    title = "Right-to-left (RTL)",
                                    subtitle = "Sets the default text direction of notes to right-to-left.",
                                    checked = settings.rightToLeft,
                                    onCheckedChange = { onPatch(SettingsPatch(rightToLeft = it)) },
                                )
                            }
                        }

                        Text(
                            text = "Behavior",
                            style = MaterialTheme.typography.bodyMedium,
                            fontWeight = FontWeight.Medium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier.padding(horizontal = 8.dp),
                        )

                        Surface(
                            shape = RoundedCornerShape(22.dp),
                            color = MaterialTheme.colorScheme.surfaceContainer,
                            border = BorderStroke(0.75.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.35f)),
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Column {
                                SettingsDescriptionToggleRow(
                                    title = "Spellcheck",
                                    subtitle = "Turn on the spellchecker.",
                                    checked = settings.spellcheck,
                                    onCheckedChange = { onPatch(SettingsPatch(spellcheck = it)) },
                                )
                                SettingsCardDivider()
                                SettingsDescriptionToggleRow(
                                    title = "Auto-pair brackets",
                                    subtitle = "Pair brackets and quotes automatically.",
                                    checked = settings.autoPairBrackets,
                                    onCheckedChange = { onPatch(SettingsPatch(autoPairBrackets = it)) },
                                )
                                SettingsCardDivider()
                                SettingsDescriptionToggleRow(
                                    title = "Auto-pair Markdown syntax",
                                    subtitle = "Pair symbols automatically for bold, italic, code, and more.",
                                    checked = settings.autoPairMarkdown,
                                    onCheckedChange = { onPatch(SettingsPatch(autoPairMarkdown = it)) },
                                )
                                SettingsCardDivider()
                                SettingsDescriptionToggleRow(
                                    title = "Smart lists",
                                    subtitle = "Automatically set indentation and place list items correctly.",
                                    checked = settings.smartIndentList,
                                    onCheckedChange = { onPatch(SettingsPatch(smartIndentList = it)) },
                                )
                                SettingsCardDivider()
                                SettingsDescriptionToggleRow(
                                    title = "Indent using tabs",
                                    subtitle = "Use tabs to indent by pressing the \"Tab\" key. Turn this off to indent using 4 spaces.",
                                    checked = settings.useTab,
                                    onCheckedChange = { onPatch(SettingsPatch(useTab = it)) },
                                )
                                SettingsCardDivider()
                                SettingsCapsuleStepperRow(
                                    title = "Indent visual width",
                                    subtitle = "Number of spaces a tab character will render as.",
                                    value = settings.tabSize,
                                    canDecrement = settings.tabSize > 1,
                                    canIncrement = settings.tabSize < 8,
                                    onReset = { onPatch(SettingsPatch(tabSize = 4)) },
                                    onDecrement = { onPatch(SettingsPatch(tabSize = settings.tabSize - 1)) },
                                    onIncrement = { onPatch(SettingsPatch(tabSize = settings.tabSize + 1)) },
                                )
                            }
                        }

                        Text(
                            text = "Advanced",
                            style = MaterialTheme.typography.bodyMedium,
                            fontWeight = FontWeight.Medium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier.padding(horizontal = 8.dp),
                        )

                        Surface(
                            shape = RoundedCornerShape(22.dp),
                            color = MaterialTheme.colorScheme.surfaceContainer,
                            border = BorderStroke(0.75.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.35f)),
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Column {
                                SettingsDescriptionToggleRow(
                                    title = "Convert pasted HTML to Markdown",
                                    subtitle = "Automatically convert HTML to Markdown when pasting and drag-and-drop from web pages. Use Ctrl/Cmd+Shift+V to paste HTML without converting.",
                                    checked = settings.autoConvertHtml,
                                    onCheckedChange = { onPatch(SettingsPatch(autoConvertHtml = it)) },
                                )
                                SettingsCardDivider()
                                SettingsDescriptionToggleRow(
                                    title = "Vim key bindings",
                                    subtitle = "Use Vim key bindings when editing. On mobile devices, this setting is per-device and is not synchronized through the config file.",
                                    checked = settings.vimMode,
                                    onCheckedChange = { onPatch(SettingsPatch(vimMode = it)) },
                                )
                            }
                        }
                    }
                }
            }
        }

        AndroidSettingsCategory.FILES_AND_LINKS -> {
            if (settings == null) {
                item { SettingsEmptyCard("Open a vault to configure file and link settings.") }
            } else {
                item(key = "files-all") {
                    val context = androidx.compose.ui.platform.LocalContext.current
                    val prefs = remember { context.getSharedPreferences(cc.scoria.mobile.VaultViewModel.PREFS_NAME, android.content.Context.MODE_PRIVATE) }
                    var defaultFileMode by remember { mutableStateOf(prefs.getString("default_file_to_open", "last") ?: "last") }
                    var deleteAttMode by remember { mutableStateOf(prefs.getString("delete_attachments_mode", "ask") ?: "ask") }
                    var allowUriCallbacks by remember { mutableStateOf(prefs.getBoolean("allow_uri_callbacks", false)) }

                    Column(verticalArrangement = Arrangement.spacedBy(20.dp)) {
                        Surface(
                            shape = RoundedCornerShape(22.dp),
                            color = MaterialTheme.colorScheme.surfaceContainer,
                            border = BorderStroke(0.75.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.35f)),
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Column {
                                Column(verticalArrangement = Arrangement.spacedBy(12.dp), modifier = Modifier.padding(16.dp)) {
                                    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                        Text("Default file to open", style = MaterialTheme.typography.bodyLarge)
                                        Text("Choose which file to open when the app starts.", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                                    }
                                    SettingsDropdownButton(
                                        selectedLabel = when (defaultFileMode) {
                                            "new_tab" -> "New tab"
                                            "specific" -> "Specific file"
                                            else -> "Last opened"
                                        },
                                        options = listOf("last" to "Last opened", "new_tab" to "New tab", "specific" to "Specific file"),
                                        onSelect = {
                                            defaultFileMode = it
                                            prefs.edit().putString("default_file_to_open", it).apply()
                                        },
                                    )
                                }
                                SettingsCardDivider()
                                SettingsDescriptionToggleRow(
                                    title = "Always focus new tabs",
                                    subtitle = "When you open a link in a new tab, switch to it immediately.",
                                    checked = settings.focusNewTab,
                                    onCheckedChange = { onPatch(SettingsPatch(focusNewTab = it)) },
                                )
                                SettingsCardDivider()
                                Column(verticalArrangement = Arrangement.spacedBy(12.dp), modifier = Modifier.padding(16.dp)) {
                                    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                        Text("Default location for new notes", style = MaterialTheme.typography.bodyLarge)
                                        Text("Where newly created notes are placed.", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                                    }
                                    SettingsDropdownButton(
                                        selectedLabel = when (settings.newFileLocation) {
                                            "current" -> "Same folder as current file"
                                            "folder" -> "In the folder specified below"
                                            else -> "Vault folder"
                                        },
                                        options = listOf("root" to "Vault folder", "current" to "Same folder as current file", "folder" to "In the folder specified below"),
                                        onSelect = { onPatch(SettingsPatch(newFileLocation = it)) },
                                    )
                                }
                                SettingsCardDivider()
                                Column(verticalArrangement = Arrangement.spacedBy(12.dp), modifier = Modifier.padding(16.dp)) {
                                    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                        Text("Default location for new attachments", style = MaterialTheme.typography.bodyLarge)
                                        Text("Where newly added attachments are placed.", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                                    }
                                    SettingsDropdownButton(
                                        selectedLabel = when (settings.attachmentFolderPath) {
                                            null, "" -> "Vault folder"
                                            "./" -> "Same folder as current file"
                                            else -> settings.attachmentFolderPath
                                        },
                                        options = listOf("" to "Vault folder", "./" to "Same folder as current file", "attachments" to "attachments"),
                                        onSelect = { onPatch(SettingsPatch(attachmentFolderPath = it)) },
                                    )
                                }
                            }
                        }

                        Text("Links", style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.Medium, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(horizontal = 8.dp))

                        Surface(
                            shape = RoundedCornerShape(22.dp),
                            color = MaterialTheme.colorScheme.surfaceContainer,
                            border = BorderStroke(0.75.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.35f)),
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Column {
                                Column(verticalArrangement = Arrangement.spacedBy(12.dp), modifier = Modifier.padding(16.dp)) {
                                    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                        Text("New link format", style = MaterialTheme.typography.bodyLarge)
                                        Text("What links to insert when auto-generating internal links.", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                                    }
                                    SettingsDropdownButton(
                                        selectedLabel = when (settings.newLinkFormat) {
                                            "relative" -> "Relative path to file"
                                            "absolute" -> "Absolute path in vault"
                                            else -> "Shortest path when possible"
                                        },
                                        options = listOf("shortest" to "Shortest path when possible", "relative" to "Relative path to file", "absolute" to "Absolute path in vault"),
                                        onSelect = { onPatch(SettingsPatch(newLinkFormat = it)) },
                                    )
                                }
                                SettingsCardDivider()
                                SettingsDescriptionToggleRow(
                                    title = "Automatically update internal links",
                                    subtitle = "Turn off to be prompted to update links after renaming a file.",
                                    checked = settings.alwaysUpdateLinks,
                                    onCheckedChange = { onPatch(SettingsPatch(alwaysUpdateLinks = it)) },
                                )
                                SettingsCardDivider()
                                SettingsDescriptionToggleRow(
                                    title = "Use [[Wikilinks]]",
                                    subtitle = "Auto-generate Wikilinks for [[links]] and ![[images]] instead of Markdown links and images. Disable this option to generate Markdown links instead.",
                                    checked = !settings.useMarkdownLinks,
                                    onCheckedChange = { onPatch(SettingsPatch(useMarkdownLinks = !it)) },
                                )
                                SettingsCardDivider()
                                SettingsDescriptionToggleRow(
                                    title = "Show all file types",
                                    subtitle = "Show files with any extension even if Scoria can't open them natively, so you can link to them and see them in File Explorer and Quick Switcher.",
                                    checked = settings.showUnsupportedFiles,
                                    onCheckedChange = { onPatch(SettingsPatch(showUnsupportedFiles = it)) },
                                )
                            }
                        }

                        Text("Trash", style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.Medium, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(horizontal = 8.dp))

                        Surface(
                            shape = RoundedCornerShape(22.dp),
                            color = MaterialTheme.colorScheme.surfaceContainer,
                            border = BorderStroke(0.75.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.35f)),
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Column {
                                SettingsDescriptionToggleRow(
                                    title = "Confirm before deleting files",
                                    subtitle = "Avoid accidentally deleting files.",
                                    checked = settings.promptDelete,
                                    onCheckedChange = { onPatch(SettingsPatch(promptDelete = it)) },
                                )
                                SettingsCardDivider()
                                Column(verticalArrangement = Arrangement.spacedBy(12.dp), modifier = Modifier.padding(16.dp)) {
                                    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                        Text("Delete attachments when deleting files", style = MaterialTheme.typography.bodyLarge)
                                        Text("Automatically remove attachments linked to the deleted file if they're not used elsewhere.", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                                    }
                                    SettingsDropdownButton(
                                        selectedLabel = when (deleteAttMode) {
                                            "always" -> "Always delete"
                                            "never" -> "Never delete"
                                            else -> "Ask each time"
                                        },
                                        options = listOf("ask" to "Ask each time", "always" to "Always delete", "never" to "Never delete"),
                                        onSelect = {
                                            deleteAttMode = it
                                            prefs.edit().putString("delete_attachments_mode", it).apply()
                                        },
                                    )
                                }
                                SettingsCardDivider()
                                Column(verticalArrangement = Arrangement.spacedBy(12.dp), modifier = Modifier.padding(16.dp)) {
                                    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                        Text("Deleted files", style = MaterialTheme.typography.bodyLarge)
                                        Text("What happens to a file after you delete it.", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                                    }
                                    SettingsDropdownButton(
                                        selectedLabel = when (settings.trashOption) {
                                            "local" -> "Move to Obsidian trash (.trash folder)"
                                            "none" -> "Permanently delete"
                                            else -> "Move to system trash"
                                        },
                                        options = listOf("system" to "Move to system trash", "local" to "Move to Obsidian trash (.trash folder)", "none" to "Permanently delete"),
                                        onSelect = { onPatch(SettingsPatch(trashOption = it)) },
                                    )
                                }
                            }
                        }

                        Text("Advanced", style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.Medium, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(horizontal = 8.dp))

                        Surface(
                            shape = RoundedCornerShape(22.dp),
                            color = MaterialTheme.colorScheme.surfaceContainer,
                            border = BorderStroke(0.75.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.35f)),
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Column {
                                SettingsDisclosureItem(
                                    title = "Excluded files",
                                    subtitle = "Excluded files will be hidden in Search, Graph View, and Unlinked Mentions, less noticeable in Quick Switcher and link suggestions.",
                                ) { onSelectCategory(AndroidSettingsCategory.FILES_EXCLUDED) }
                                SettingsCardDivider()
                                Column(verticalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.padding(16.dp)) {
                                    Text("Override config folder", style = MaterialTheme.typography.bodyLarge)
                                    Text(
                                        info?.configDir ?: ".obsidian",
                                        style = MaterialTheme.typography.bodyMedium,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    )
                                }
                                SettingsCardDivider()
                                SettingsDescriptionToggleRow(
                                    title = "Allow URI callbacks",
                                    subtitle = "Enable the use of x-callback-url through x-success or x-error when handling Obsidian URIs.",
                                    checked = allowUriCallbacks,
                                    onCheckedChange = {
                                        allowUriCallbacks = it
                                        prefs.edit().putBoolean("allow_uri_callbacks", it).apply()
                                    },
                                )
                            }
                        }
                    }
                }
            }
        }

        AndroidSettingsCategory.FILES_EXCLUDED -> {
            if (settings == null) {
                item { SettingsEmptyCard("Open a vault to manage excluded files.") }
            } else {
                item {
                    var draftFilter by remember { mutableStateOf("") }
                    Surface(
                        shape = RoundedCornerShape(22.dp),
                        color = MaterialTheme.colorScheme.surfaceContainer,
                        border = BorderStroke(0.75.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.35f)),
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Column {
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                                modifier = Modifier.padding(16.dp),
                            ) {
                                OutlinedTextField(
                                    value = draftFilter,
                                    onValueChange = { draftFilter = it },
                                    singleLine = true,
                                    placeholder = { Text("Add filter...") },
                                    modifier = Modifier.weight(1f),
                                )
                                TextButton(onClick = {
                                    val t = draftFilter.trim()
                                    if (t.isNotEmpty() && t !in settings.userIgnoreFilters) {
                                        onPatch(SettingsPatch(userIgnoreFilters = settings.userIgnoreFilters + t))
                                        draftFilter = ""
                                    }
                                }) {
                                    Text("Add")
                                }
                            }
                            if (settings.userIgnoreFilters.isEmpty()) {
                                SettingsCardDivider()
                                Text("No excluded file filters configured.", color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(16.dp))
                            } else {
                                settings.userIgnoreFilters.forEach { pattern ->
                                    SettingsCardDivider()
                                    Row(
                                        verticalAlignment = Alignment.CenterVertically,
                                        modifier = Modifier
                                            .fillMaxWidth()
                                            .padding(horizontal = 16.dp, vertical = 10.dp),
                                    ) {
                                        Text(pattern, modifier = Modifier.weight(1f))
                                        TextButton(onClick = {
                                            onPatch(SettingsPatch(userIgnoreFilters = settings.userIgnoreFilters.filter { it != pattern }))
                                        }) {
                                            Text("Remove", color = MaterialTheme.colorScheme.error)
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        AndroidSettingsCategory.CORE_PLUGINS -> {
            if (settings == null) {
                item { SettingsEmptyCard("Open a vault to manage core plugins.") }
            } else {
                item(key = "core-plugins-list") {
                    var pluginQuery by remember { mutableStateOf("") }
                    val q = pluginQuery.trim()
                    val visible = if (q.isEmpty()) {
                        settings.corePlugins
                    } else {
                        settings.corePlugins.filter {
                            it.name.contains(q, ignoreCase = true) || it.description.contains(q, ignoreCase = true)
                        }
                    }
                    Column(verticalArrangement = Arrangement.spacedBy(14.dp)) {
                        OutlinedTextField(
                            value = pluginQuery,
                            onValueChange = { pluginQuery = it },
                            singleLine = true,
                            placeholder = { Text("Search plugins...") },
                            leadingIcon = { Icon(Icons.Outlined.Search, contentDescription = null) },
                            modifier = Modifier.fillMaxWidth(),
                        )
                        Surface(
                            shape = RoundedCornerShape(22.dp),
                            color = MaterialTheme.colorScheme.surfaceContainer,
                            border = BorderStroke(0.75.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.35f)),
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Column {
                                visible.forEachIndexed { idx, plugin ->
                                    Row(
                                        verticalAlignment = Alignment.CenterVertically,
                                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                                        modifier = Modifier
                                            .fillMaxWidth()
                                            .padding(16.dp),
                                    ) {
                                        Column(verticalArrangement = Arrangement.spacedBy(4.dp), modifier = Modifier.weight(1f)) {
                                            Text(plugin.name, style = MaterialTheme.typography.bodyLarge)
                                            Text(plugin.description, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                                        }
                                        androidCategoryForCorePlugin(plugin.id)?.let { target ->
                                            IconButton(onClick = { onSelectCategory(target) }, modifier = Modifier.size(32.dp)) {
                                                Icon(Icons.Outlined.Settings, contentDescription = "Configure ${plugin.name}", modifier = Modifier.size(18.dp))
                                            }
                                        }
                                        Switch(
                                            checked = plugin.enabled,
                                            onCheckedChange = { enabled ->
                                                onPatch(SettingsPatch(corePlugins = mapOf(plugin.id to enabled)))
                                            },
                                        )
                                    }
                                    if (idx < visible.lastIndex) SettingsCardDivider()
                                }
                            }
                        }
                    }
                }
            }
        }

        AndroidSettingsCategory.PLUGIN_BACKLINKS -> {
            item {
                val context = androidx.compose.ui.platform.LocalContext.current
                val prefs = remember { context.getSharedPreferences(cc.scoria.mobile.VaultViewModel.PREFS_NAME, android.content.Context.MODE_PRIVATE) }
                var backlinksInDoc by remember { mutableStateOf(prefs.getBoolean("backlinks_in_doc", false)) }
                Surface(
                    shape = RoundedCornerShape(22.dp),
                    color = MaterialTheme.colorScheme.surfaceContainer,
                    border = BorderStroke(0.75.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.35f)),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    SettingsDescriptionToggleRow(
                        title = "Show backlinks at the bottom of notes",
                        subtitle = "Changing this setting shows or hides backlinks in all open note tabs and sets the default for new tabs.",
                        checked = backlinksInDoc,
                        onCheckedChange = {
                            backlinksInDoc = it
                            prefs.edit().putBoolean("backlinks_in_doc", it).apply()
                        },
                    )
                }
            }
        }

        AndroidSettingsCategory.PLUGIN_CANVAS -> {
            item {
                val context = androidx.compose.ui.platform.LocalContext.current
                val prefs = remember { context.getSharedPreferences(cc.scoria.mobile.VaultViewModel.PREFS_NAME, android.content.Context.MODE_PRIVATE) }
                var snapGrid by remember { mutableStateOf(prefs.getBoolean("canvas_snap_grid", true)) }
                var snapObjects by remember { mutableStateOf(prefs.getBoolean("canvas_snap_objects", true)) }
                var hideThreshold by remember { mutableStateOf(prefs.getFloat("canvas_hide_threshold", 100f)) }

                Surface(
                    shape = RoundedCornerShape(22.dp),
                    color = MaterialTheme.colorScheme.surfaceContainer,
                    border = BorderStroke(0.75.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.35f)),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Column {
                        SettingsDescriptionToggleRow(
                            title = "Snap to grid",
                            subtitle = "Snap cards to the background grid when moving and resizing.",
                            checked = snapGrid,
                            onCheckedChange = {
                                snapGrid = it
                                prefs.edit().putBoolean("canvas_snap_grid", it).apply()
                            },
                        )
                        SettingsCardDivider()
                        SettingsDescriptionToggleRow(
                            title = "Snap to objects",
                            subtitle = "Snap cards to nearby objects when moving and resizing.",
                            checked = snapObjects,
                            onCheckedChange = {
                                snapObjects = it
                                prefs.edit().putBoolean("canvas_snap_objects", it).apply()
                            },
                        )
                        SettingsCardDivider()
                        Column(verticalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.padding(16.dp)) {
                            Text("Zoom threshold for hiding card content", style = MaterialTheme.typography.bodyLarge)
                            Text("Lower values will increase performance but hide card content sooner when zooming out.", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                                Text("${hideThreshold.roundToInt()}%", style = MaterialTheme.typography.bodyMedium)
                                Slider(
                                    value = hideThreshold,
                                    onValueChange = {
                                        hideThreshold = it
                                        prefs.edit().putFloat("canvas_hide_threshold", it).apply()
                                    },
                                    valueRange = 10f..150f,
                                    modifier = Modifier.weight(1f),
                                )
                            }
                        }
                    }
                }
            }
        }

        AndroidSettingsCategory.KEYCHAIN -> {
            item {
                Text(
                    text = "Keychain stores saved credentials and tokens used by mobile vault integrations.",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }

        AndroidSettingsCategory.COMMUNITY_PLUGINS -> {
            item {
                Text(
                    text = "Community JavaScript plugins are disabled in Scoria Mobile.",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }

        AndroidSettingsCategory.PLUGIN_COMMAND_PALETTE -> {
            item {
                if (settings == null) {
                    SettingsEmptyCard("Open a vault to configure pinned commands.")
                } else {
                    var menuExpanded by remember { mutableStateOf(false) }
                    val candidates = listOf(
                        "markdown:toggle-preview" to "Toggle reading view",
                        "switcher:open" to "Quick switcher: Open quick switcher",
                        "file-explorer:new-file" to "Create new note",
                        "global-search:open" to "Search: Search in all files",
                        "backlink:open" to "Backlinks: Show backlinks",
                        "outline:open" to "Outline: Show outline",
                        "editor:toggle-bold" to "Toggle bold",
                        "editor:save-file" to "Save current file",
                    )
                    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        Text("Pinned commands", style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.Medium, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(horizontal = 8.dp))
                        Surface(
                            shape = RoundedCornerShape(22.dp),
                            color = MaterialTheme.colorScheme.surfaceContainer,
                            border = BorderStroke(0.75.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.35f)),
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Column {
                                if (settings.pinnedCommands.isEmpty()) {
                                    Text("No commands found.", color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(16.dp))
                                } else {
                                    settings.pinnedCommands.forEachIndexed { idx, cmdId ->
                                        Row(
                                            verticalAlignment = Alignment.CenterVertically,
                                            modifier = Modifier
                                                .fillMaxWidth()
                                                .padding(horizontal = 16.dp, vertical = 12.dp),
                                        ) {
                                            Text(cmdId, modifier = Modifier.weight(1f))
                                            TextButton(onClick = {
                                                onPatch(SettingsPatch(pinnedCommands = settings.pinnedCommands.filter { it != cmdId }))
                                            }) {
                                                Text("Remove", color = MaterialTheme.colorScheme.error)
                                            }
                                        }
                                        if (idx < settings.pinnedCommands.lastIndex) SettingsCardDivider()
                                    }
                                }
                                SettingsCardDivider()
                                Box {
                                    Row(
                                        verticalAlignment = Alignment.CenterVertically,
                                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                                        modifier = Modifier
                                            .fillMaxWidth()
                                            .clickable { menuExpanded = true }
                                            .padding(16.dp),
                                    ) {
                                        Icon(Icons.Outlined.Add, contentDescription = null, tint = MaterialTheme.colorScheme.primary)
                                        Text("Add a command...", color = MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.bodyLarge)
                                    }
                                    DropdownMenu(expanded = menuExpanded, onDismissRequest = { menuExpanded = false }) {
                                        candidates.filter { it.first !in settings.pinnedCommands }.forEach { (id, label) ->
                                            DropdownMenuItem(
                                                text = { Text(label) },
                                                onClick = {
                                                    menuExpanded = false
                                                    onPatch(SettingsPatch(pinnedCommands = settings.pinnedCommands + id))
                                                },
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

        AndroidSettingsCategory.PLUGIN_QUICK_SWITCHER -> {
            item {
                val context = androidx.compose.ui.platform.LocalContext.current
                val prefs = remember { context.getSharedPreferences(cc.scoria.mobile.VaultViewModel.PREFS_NAME, android.content.Context.MODE_PRIVATE) }
                var existingOnly by remember { mutableStateOf(prefs.getBoolean("qs_existing_only", false)) }
                var showAttachments by remember { mutableStateOf(prefs.getBoolean("qs_show_attachments", true)) }
                Surface(
                    shape = RoundedCornerShape(22.dp),
                    color = MaterialTheme.colorScheme.surfaceContainer,
                    border = BorderStroke(0.75.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.35f)),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Column {
                        SettingsDescriptionToggleRow(
                            title = "Show existing only",
                            subtitle = "Only show results from existing files. Links to files that are not yet created will be hidden.",
                            checked = existingOnly,
                            onCheckedChange = {
                                existingOnly = it
                                prefs.edit().putBoolean("qs_existing_only", it).apply()
                            },
                        )
                        SettingsCardDivider()
                        SettingsDescriptionToggleRow(
                            title = "Show attachments",
                            subtitle = "Show attachment files like images, videos, and PDFs.",
                            checked = showAttachments,
                            onCheckedChange = {
                                showAttachments = it
                                prefs.edit().putBoolean("qs_show_attachments", it).apply()
                            },
                        )
                    }
                }
            }
        }

        AndroidSettingsCategory.PLUGIN_DAILY_NOTES -> {
            item {
                val context = androidx.compose.ui.platform.LocalContext.current
                val prefs = remember { context.getSharedPreferences(cc.scoria.mobile.VaultViewModel.PREFS_NAME, android.content.Context.MODE_PRIVATE) }
                var format by remember { mutableStateOf(prefs.getString("daily_note_format", "YYYY-MM-DD") ?: "YYYY-MM-DD") }
                Surface(
                    shape = RoundedCornerShape(22.dp),
                    color = MaterialTheme.colorScheme.surfaceContainer,
                    border = BorderStroke(0.75.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.35f)),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Column(verticalArrangement = Arrangement.spacedBy(12.dp), modifier = Modifier.padding(16.dp)) {
                        Text("Custom format", style = MaterialTheme.typography.bodyLarge)
                        Text("Current syntax: $format", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                        OutlinedTextField(
                            value = format,
                            onValueChange = {
                                format = it
                                prefs.edit().putString("daily_note_format", it).apply()
                            },
                            singleLine = true,
                            modifier = Modifier.fillMaxWidth(),
                        )
                    }
                }
            }
        }

        AndroidSettingsCategory.PLUGIN_TEMPLATES -> {
            item {
                val context = androidx.compose.ui.platform.LocalContext.current
                val prefs = remember { context.getSharedPreferences(cc.scoria.mobile.VaultViewModel.PREFS_NAME, android.content.Context.MODE_PRIVATE) }
                var tplFolder by remember { mutableStateOf(prefs.getString("templates_folder", "") ?: "") }
                var tplDate by remember { mutableStateOf(prefs.getString("templates_date_format", "YYYY-MM-DD") ?: "YYYY-MM-DD") }
                var tplTime by remember { mutableStateOf(prefs.getString("templates_time_format", "HH:mm") ?: "HH:mm") }
                Surface(
                    shape = RoundedCornerShape(22.dp),
                    color = MaterialTheme.colorScheme.surfaceContainer,
                    border = BorderStroke(0.75.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.35f)),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Column {
                        Column(verticalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.padding(16.dp)) {
                            Text("Template folder location", style = MaterialTheme.typography.bodyLarge)
                            Text("Files in this folder will be available as templates.", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                            OutlinedTextField(
                                value = tplFolder,
                                onValueChange = {
                                    tplFolder = it
                                    prefs.edit().putString("templates_folder", it).apply()
                                },
                                placeholder = { Text("Example: folder 1/folder 2") },
                                singleLine = true,
                                modifier = Modifier.fillMaxWidth(),
                            )
                        }
                        SettingsCardDivider()
                        Column(verticalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.padding(16.dp)) {
                            Text("Date format", style = MaterialTheme.typography.bodyLarge)
                            Text("{{date}} in the template file will be replaced with this value.", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                            OutlinedTextField(
                                value = tplDate,
                                onValueChange = {
                                    tplDate = it
                                    prefs.edit().putString("templates_date_format", it).apply()
                                },
                                placeholder = { Text("YYYY-MM-DD") },
                                singleLine = true,
                                modifier = Modifier.fillMaxWidth(),
                            )
                        }
                        SettingsCardDivider()
                        Column(verticalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.padding(16.dp)) {
                            Text("Time format", style = MaterialTheme.typography.bodyLarge)
                            Text("{{time}} in the template file will be replaced with this value.", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                            OutlinedTextField(
                                value = tplTime,
                                onValueChange = {
                                    tplTime = it
                                    prefs.edit().putString("templates_time_format", it).apply()
                                },
                                placeholder = { Text("HH:mm") },
                                singleLine = true,
                                modifier = Modifier.fillMaxWidth(),
                            )
                        }
                    }
                }
            }
        }

        else -> {
            item {
                SettingsEmptyCard("${category.title} respects your vault configuration. Additional mobile controls will appear in incremental updates.")
            }
        }
    }
}

private fun androidCategoryForCorePlugin(id: String): AndroidSettingsCategory? = when (id) {
    "backlink" -> AndroidSettingsCategory.PLUGIN_BACKLINKS
    "canvas" -> AndroidSettingsCategory.PLUGIN_CANVAS
    "command-palette" -> AndroidSettingsCategory.PLUGIN_COMMAND_PALETTE
    "daily-notes" -> AndroidSettingsCategory.PLUGIN_DAILY_NOTES
    "file-recovery" -> AndroidSettingsCategory.PLUGIN_FILE_RECOVERY
    "note-composer" -> AndroidSettingsCategory.PLUGIN_NOTE_COMPOSER
    "page-preview" -> AndroidSettingsCategory.PLUGIN_PAGE_PREVIEW
    "switcher" -> AndroidSettingsCategory.PLUGIN_QUICK_SWITCHER
    "sync" -> AndroidSettingsCategory.PLUGIN_SYNC
    "templates" -> AndroidSettingsCategory.PLUGIN_TEMPLATES
    else -> null
}

@Composable
private fun SettingsCardDivider() {
    HorizontalDivider(
        modifier = Modifier.padding(horizontal = 16.dp),
        color = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.35f),
    )
}

@Composable
private fun SettingsEmptyCard(message: String) {
    Surface(
        shape = RoundedCornerShape(22.dp),
        color = MaterialTheme.colorScheme.surfaceContainer,
        border = BorderStroke(0.75.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.35f)),
        modifier = Modifier.fillMaxWidth(),
    ) {
        Text(
            text = message,
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(16.dp),
        )
    }
}

@Composable
private fun SettingsDescriptionToggleRow(
    title: String,
    subtitle: String,
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
) {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        modifier = Modifier
            .fillMaxWidth()
            .padding(16.dp),
    ) {
        Column(verticalArrangement = Arrangement.spacedBy(4.dp), modifier = Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.bodyLarge)
            Text(subtitle, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        Switch(checked = checked, onCheckedChange = onCheckedChange)
    }
}

@Composable
private fun SettingsDisclosureItem(
    title: String,
    subtitle: String,
    onClick: () -> Unit,
) {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
            .padding(16.dp),
    ) {
        Column(verticalArrangement = Arrangement.spacedBy(4.dp), modifier = Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.bodyLarge)
            Text(subtitle, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        Icon(
            Icons.Outlined.ChevronRight,
            contentDescription = null,
            tint = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.65f),
            modifier = Modifier.size(18.dp),
        )
    }
}

@Composable
private fun SettingsCapsuleStepperRow(
    title: String,
    subtitle: String,
    value: Int,
    canDecrement: Boolean,
    canIncrement: Boolean,
    onReset: () -> Unit,
    onDecrement: () -> Unit,
    onIncrement: () -> Unit,
) {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        modifier = Modifier
            .fillMaxWidth()
            .padding(16.dp),
    ) {
        Column(verticalArrangement = Arrangement.spacedBy(4.dp), modifier = Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.bodyLarge)
            Text(subtitle, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        IconButton(onClick = onReset, modifier = Modifier.size(30.dp)) {
            Icon(Icons.Outlined.Refresh, contentDescription = "Reset $title", modifier = Modifier.size(16.dp))
        }
        Text("$value", style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.Medium)
        Surface(
            shape = CircleShape,
            color = MaterialTheme.colorScheme.surfaceContainerHigh,
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                IconButton(onClick = onDecrement, enabled = canDecrement, modifier = Modifier.size(width = 38.dp, height = 34.dp)) {
                    Icon(Icons.Outlined.Remove, contentDescription = "Decrease", modifier = Modifier.size(16.dp))
                }
                IconButton(onClick = onIncrement, enabled = canIncrement, modifier = Modifier.size(width = 38.dp, height = 34.dp)) {
                    Icon(Icons.Outlined.Add, contentDescription = "Increase", modifier = Modifier.size(16.dp))
                }
            }
        }
    }
}

@Composable
private fun <T> SettingsDropdownButton(
    selectedLabel: String,
    options: List<Pair<T, String>>,
    onSelect: (T) -> Unit,
) {
    var expanded by remember { mutableStateOf(false) }
    Box(modifier = Modifier.fillMaxWidth()) {
        Surface(
            shape = RoundedCornerShape(14.dp),
            color = MaterialTheme.colorScheme.surfaceContainerHigh,
            modifier = Modifier
                .fillMaxWidth()
                .height(44.dp)
                .clip(RoundedCornerShape(14.dp))
                .clickable { expanded = true },
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier
                    .fillMaxSize()
                    .padding(horizontal = 14.dp),
            ) {
                Text(
                    text = selectedLabel,
                    style = MaterialTheme.typography.bodyLarge,
                    modifier = Modifier.weight(1f),
                )
                Icon(
                    Icons.Outlined.UnfoldMore,
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.size(16.dp),
                )
            }
        }
        DropdownMenu(
            expanded = expanded,
            onDismissRequest = { expanded = false },
        ) {
            options.forEach { (value, label) ->
                DropdownMenuItem(
                    text = { Text(label) },
                    onClick = {
                        expanded = false
                        onSelect(value)
                    },
                )
            }
        }
    }
}

@Composable
private fun SwitchRow(
    label: String,
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
) {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
        modifier = Modifier.fillMaxWidth(),
    ) {
        Text(label, style = MaterialTheme.typography.bodyMedium)
        Switch(checked = checked, onCheckedChange = onCheckedChange)
    }
}

@Composable
private fun StepperRow(
    label: String,
    valueText: String,
    canDecrement: Boolean,
    canIncrement: Boolean,
    onDecrement: () -> Unit,
    onIncrement: () -> Unit,
) {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
        modifier = Modifier.fillMaxWidth(),
    ) {
        Text(label, style = MaterialTheme.typography.bodyMedium)
        Row(verticalAlignment = Alignment.CenterVertically) {
            IconButton(onClick = onDecrement, enabled = canDecrement) {
                Icon(Icons.Outlined.Remove, contentDescription = "Decrease")
            }
            Text(valueText, style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.SemiBold)
            IconButton(onClick = onIncrement, enabled = canIncrement) {
                Icon(Icons.Outlined.Add, contentDescription = "Increase")
            }
        }
    }
}
