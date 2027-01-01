package cc.scoria.mobile

import android.app.Application
import android.net.Uri
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import java.io.File
import java.util.UUID
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

enum class AppLanguage(val code: String, val displayName: String) {
    EN("en", "English"),
    ES("es", "Español"),
    FR("fr", "Français"),
    DE("de", "Deutsch"),
    IT("it", "Italiano"),
    PT("pt", "Português"),
    JA("ja", "日本語"),
    KO("ko", "한국어"),
    ZH_HANS("zh-Hans", "中文 (简体)"),
    ZH_HANT("zh-Hant", "中文 (繁體)"),
    AR("ar", "العربية");

    companion object {
        fun fromCode(code: String?): AppLanguage =
            entries.firstOrNull { it.code == code } ?: EN
    }
}

enum class AppDateFormat(val code: String, val displayName: String) {
    LOCALE_DEFAULT("default", "Default (based on locale)"),
    ISO("YYYY-MM-DD", "YYYY-MM-DD"),
    MDY("MMM D, YYYY", "MMM D, YYYY"),
    DMY("DD/MM/YYYY", "DD/MM/YYYY"),
    US_NUMERIC("MM/DD/YYYY", "MM/DD/YYYY");

    companion object {
        fun fromCode(code: String?): AppDateFormat =
            entries.firstOrNull { it.code == code } ?: LOCALE_DEFAULT
    }
}

enum class VaultLocationSource {
    ON_THIS_DEVICE,
    GITHUB_REPO,
    OTHER,
}

enum class DrawerTab(val label: String) {
    BOOKMARKS("Bookmarks"),
    ALL_PROPERTIES("All properties"),
    TAGS("Tags"),
    SEARCH("Search"),
    FILES("Files"),
}

enum class FileSortOrder(val label: String) {
    NAME_ASC("File name (A to Z)"),
    NAME_DESC("File name (Z to A)"),
    MODIFIED_DESC("Modified time (new to old)"),
    MODIFIED_ASC("Modified time (old to new)"),
}

enum class InspectorPanel(val label: String) {
    BACKLINKS("Backlinks"),
    OUTLINE("Outline"),
    LINKS("Links"),
    INFO("Info"),
}

data class NoteTab(
    val id: String = UUID.randomUUID().toString(),
    val history: List<String>,
    val historyIndex: Int = 0,
) {
    val currentPath: String
        get() = history[historyIndex]

    val title: String
        get() = MarkdownHtmlBuilder.displayTitle(currentPath)

    val canGoBack: Boolean
        get() = historyIndex > 0

    val canGoForward: Boolean
        get() = historyIndex + 1 < history.size

    fun navigatedTo(path: String): NoteTab {
        if (currentPath.equals(path, ignoreCase = true)) return this
        val prefix = history.subList(0, historyIndex + 1)
        return copy(history = prefix + path, historyIndex = prefix.size)
    }

    fun steppedBack(): NoteTab? = if (canGoBack) copy(historyIndex = historyIndex - 1) else null

    fun steppedForward(): NoteTab? = if (canGoForward) copy(historyIndex = historyIndex + 1) else null
}

data class VaultUiState(
    val sessionInfo: VaultInfo? = null,
    val listing: VaultListing? = null,
    val treeNodes: List<VaultTreeNode> = emptyList(),
    val expandedFolders: Set<String> = emptySet(),
    val drawerTab: DrawerTab = DrawerTab.FILES,
    val fileSortOrder: FileSortOrder = FileSortOrder.NAME_ASC,
    val autoRevealActiveFile: Boolean = false,
    val showingNewFolderDialog: Boolean = false,
    val bookmarks: List<BookmarkEntry> = emptyList(),
    val vaultProperties: List<VaultPropertyEntry> = emptyList(),
    val vaultTags: List<VaultTagEntry> = emptyList(),
    val tabs: List<NoteTab> = emptyList(),
    val activeTabId: String? = null,
    val activeNote: NoteView? = null,
    val activeRootPath: String? = null,
    val isEditing: Boolean = false,
    val editorState: EditorState? = null,
    val editorSelectionStartUtf16: Int = 0,
    val editorSelectionEndUtf16: Int = 0,
    val editorProgrammaticVersion: Int = 0,
    val editorFocusVersion: Int = 0,
    val pendingHeadingScroll: String? = null,
    val recentVaultName: String? = null,
    val isSafSnapshot: Boolean = false,
    val isLoading: Boolean = false,
    val errorMessage: String? = null,
    val searchQuery: String = "",
    val vaultSearchQuery: String = "",
    val vaultSearchHits: List<SearchHit> = emptyList(),
    val vaultSearchError: String? = null,
    val showingQuickSwitcher: Boolean = false,
    val quickSwitchQuery: String = "",
    val quickSwitchHits: List<QuickSwitchHit> = emptyList(),
    val showingCommandPalette: Boolean = false,
    val commandQuery: String = "",
    val commandItems: List<CommandItem> = emptyList(),
    val showingInspectorSheet: Boolean = false,
    val inspectorPanel: InspectorPanel = InspectorPanel.BACKLINKS,
    val showingNewNoteDialog: Boolean = false,
    val showingSettings: Boolean = false,
    val selectedLanguage: AppLanguage = AppLanguage.EN,
    val dateFormat: AppDateFormat = AppDateFormat.LOCALE_DEFAULT,
    val use24HourTime: Boolean = false,
    val notifySlowStartup: Boolean = false,
    val nativeInterface: Boolean = true,
    val fullScreenMode: Boolean = true,
    val showEditingModeInStatusBar: Boolean = true,
    val pullDownCommandId: String = "command-palette:open",
    val pullDownCommandName: String = "Command palette: Open command palette",
    val settings: MobileSettings? = null,
    val themeCss: String = "",
    val selectedFile: FileEntry? = null,
    val contextMenuFile: FileEntry? = null,
    val pendingRenameFile: FileEntry? = null,
    val pendingMoveFile: FileEntry? = null,
    val pendingDeleteFile: FileEntry? = null,
    val pendingMergeSourceFile: FileEntry? = null,
) {
    val activeTab: NoteTab?
        get() = activeTabId?.let { id -> tabs.firstOrNull { it.id == id } }

    val isSearching: Boolean
        get() = searchQuery.trim().isNotEmpty()

    val filteredFiles: List<FileEntry>
        get() {
            val files = listing?.files ?: return emptyList()
            val query = searchQuery.trim()
            if (query.isEmpty()) return files
            return files.filter { it.path.contains(query, ignoreCase = true) }
        }

    val filteredFolders: List<String>
        get() {
            val folders = listing?.folders ?: return emptyList()
            val query = searchQuery.trim()
            if (query.isEmpty()) return folders
            return folders.filter { it.contains(query, ignoreCase = true) }
        }
}

class VaultViewModel(application: Application) : AndroidViewModel(application) {
    private val prefs = application.getSharedPreferences(PREFS_NAME, Application.MODE_PRIVATE)
    private val sessionMutex = Mutex()
    private var activeSession: ScoriaVaultSession? = null
    private var activeTreeUri: Uri? = null
    private var activeLocalPath: String? = null
    private var latestSyncToken: Long = 0L
    private var autoSaveJob: Job? = null

    private val _uiState = MutableStateFlow(
        VaultUiState(
            recentVaultName = resolveInitialRecentVaultName(),
            selectedLanguage = AppLanguage.fromCode(prefs.getString(KEY_APP_LANGUAGE, null)),
            dateFormat = AppDateFormat.fromCode(prefs.getString(KEY_DATE_FORMAT, null)),
            use24HourTime = prefs.getBoolean(KEY_USE_24H_TIME, false),
            notifySlowStartup = prefs.getBoolean(KEY_NOTIFY_SLOW_STARTUP, false),
            nativeInterface = prefs.getBoolean(KEY_NATIVE_INTERFACE, true),
            fullScreenMode = prefs.getBoolean(KEY_FULL_SCREEN_MODE, true),
            showEditingModeInStatusBar = prefs.getBoolean(KEY_SHOW_EDITING_STATUS_BAR, true),
            pullDownCommandId = prefs.getString(KEY_PULL_DOWN_CMD_ID, null) ?: "command-palette:open",
            pullDownCommandName = prefs.getString(KEY_PULL_DOWN_CMD_NAME, null) ?: "Command palette: Open command palette",
        )
    )
    val uiState: StateFlow<VaultUiState> = _uiState.asStateFlow()

    init {
        restoreLastVaultOnLaunch()
    }

    private fun inAppVaultsRoot(): File = File(getApplication<Application>().filesDir, "vaults")

    private fun resolveInitialRecentVaultName(): String? {
        val savedName = prefs.getString(KEY_RECENT_NAME, null)
        if (savedName != null &&
            (prefs.getString(KEY_RECENT_URI, null) != null ||
                prefs.getString(KEY_RECENT_LOCAL_PATH, null) != null)
        ) {
            return savedName
        }
        return findMostRecentInAppVault(inAppVaultsRoot())?.name
    }

    private fun restoreLastVaultOnLaunch() {
        val rawUri = prefs.getString(KEY_RECENT_URI, null)
        if (rawUri != null) {
            loadVault(Uri.parse(rawUri), persistSelection = false, suppressErrorOnFailure = true)
            return
        }
        val localPath = prefs.getString(KEY_RECENT_LOCAL_PATH, null)
        if (localPath != null) {
            val localDir = File(localPath)
            if (localDir.isDirectory) {
                loadLocalDirectory(localDir, persistSelection = false, suppressErrorOnFailure = true)
                return
            }
            prefs.edit().remove(KEY_RECENT_LOCAL_PATH).apply()
        }
        findMostRecentInAppVault(inAppVaultsRoot())?.let { fallbackDir ->
            loadLocalDirectory(fallbackDir, persistSelection = false, suppressErrorOnFailure = true)
        }
    }

    override fun onCleared() {
        super.onCleared()
        activeSession?.close()
        activeSession = null
    }

    fun setLanguage(language: AppLanguage) {
        prefs.edit().putString(KEY_APP_LANGUAGE, language.code).apply()
        _uiState.update { it.copy(selectedLanguage = language) }
    }

    fun setDateFormat(format: AppDateFormat) {
        prefs.edit().putString(KEY_DATE_FORMAT, format.code).apply()
        _uiState.update { it.copy(dateFormat = format) }
    }

    fun setUse24HourTime(enabled: Boolean) {
        prefs.edit().putBoolean(KEY_USE_24H_TIME, enabled).apply()
        _uiState.update { it.copy(use24HourTime = enabled) }
    }

    fun setNotifySlowStartup(enabled: Boolean) {
        prefs.edit().putBoolean(KEY_NOTIFY_SLOW_STARTUP, enabled).apply()
        _uiState.update { it.copy(notifySlowStartup = enabled) }
    }

    fun setNativeInterface(enabled: Boolean) {
        prefs.edit().putBoolean(KEY_NATIVE_INTERFACE, enabled).apply()
        _uiState.update { it.copy(nativeInterface = enabled) }
    }

    fun setFullScreenMode(enabled: Boolean) {
        prefs.edit().putBoolean(KEY_FULL_SCREEN_MODE, enabled).apply()
        _uiState.update { it.copy(fullScreenMode = enabled) }
    }

    fun setShowEditingModeInStatusBar(enabled: Boolean) {
        prefs.edit().putBoolean(KEY_SHOW_EDITING_STATUS_BAR, enabled).apply()
        _uiState.update { it.copy(showEditingModeInStatusBar = enabled) }
    }

    fun setPullDownCommand(id: String, name: String) {
        prefs.edit()
            .putString(KEY_PULL_DOWN_CMD_ID, id)
            .putString(KEY_PULL_DOWN_CMD_NAME, name)
            .apply()
        _uiState.update { it.copy(pullDownCommandId = id, pullDownCommandName = name) }
    }

    fun triggerPullDownCommand(onOpenSearchDrawer: () -> Unit) {
        val state = _uiState.value
        val cmd = state.commandItems.firstOrNull { it.id == state.pullDownCommandId }
            ?: CommandItem(
                id = state.pullDownCommandId,
                name = state.pullDownCommandName,
                icon = null,
                hotkey = null,
                pinned = false,
                executableOnMobile = true,
                score = 0.0,
            )
        executeCommand(cmd, onOpenSearchDrawer)
    }

    fun createInAppVault(rawName: String) {
        val vaultName = sanitizeVaultName(rawName)
        if (vaultName == null) {
            _uiState.update { it.copy(errorMessage = "Enter a valid vault name without / or \\ characters.") }
            return
        }
        val vaultsRoot = File(getApplication<Application>().filesDir, "vaults")
        val vaultDir = File(vaultsRoot, vaultName)
        if (vaultDir.exists()) {
            _uiState.update { it.copy(errorMessage = "A vault named \"$vaultName\" already exists in the app.") }
            return
        }
        val configDir = File(vaultDir, ".obsidian")
        if (!configDir.mkdirs() && !configDir.isDirectory) {
            _uiState.update { it.copy(errorMessage = "Unable to create vault folder inside the app.") }
            return
        }
        loadLocalDirectory(vaultDir, persistSelection = true)
    }

    fun openTreeUri(uri: Uri) {
        loadVault(uri, persistSelection = true)
    }

    fun reopenLastVault() {
        val rawUri = prefs.getString(KEY_RECENT_URI, null)
        if (rawUri != null) {
            loadVault(Uri.parse(rawUri), persistSelection = true)
            return
        }
        val localPath = prefs.getString(KEY_RECENT_LOCAL_PATH, null)
        if (localPath != null) {
            val localDir = File(localPath)
            if (localDir.isDirectory) {
                loadLocalDirectory(localDir, persistSelection = true)
                return
            }
        }
        val fallback = findMostRecentInAppVault(inAppVaultsRoot())
        if (fallback != null) {
            loadLocalDirectory(fallback, persistSelection = true)
            return
        }
        _uiState.update { it.copy(errorMessage = "No saved vault folder found.") }
    }

    fun refresh() {
        activeTreeUri?.let {
            loadVault(it, persistSelection = false)
            return
        }
        activeLocalPath?.let {
            loadLocalDirectory(File(it), persistSelection = false)
        }
    }

    fun closeVault() {
        activeTreeUri = null
        activeLocalPath = null
        viewModelScope.launch(Dispatchers.IO) {
            sessionMutex.withLock {
                activeSession?.close()
                activeSession = null
            }
        }
        _uiState.update {
            it.copy(
                sessionInfo = null,
                listing = null,
                treeNodes = emptyList(),
                expandedFolders = emptySet(),
                bookmarks = emptyList(),
                vaultProperties = emptyList(),
                vaultTags = emptyList(),
                tabs = emptyList(),
                activeTabId = null,
                activeNote = null,
                activeRootPath = null,
                isEditing = false,
                editorState = null,
                pendingHeadingScroll = null,
                isSafSnapshot = false,
                isLoading = false,
                errorMessage = null,
                searchQuery = "",
                vaultSearchQuery = "",
                vaultSearchHits = emptyList(),
                vaultSearchError = null,
                showingQuickSwitcher = false,
                quickSwitchQuery = "",
                quickSwitchHits = emptyList(),
                showingCommandPalette = false,
                commandQuery = "",
                commandItems = emptyList(),
                showingInspectorSheet = false,
                showingNewNoteDialog = false,
                showingSettings = false,
                settings = null,
                themeCss = "",
                selectedFile = null,
                contextMenuFile = null,
                pendingRenameFile = null,
                pendingMoveFile = null,
                pendingDeleteFile = null,
                pendingMergeSourceFile = null,
            )
        }
    }

    fun selectDrawerTab(tab: DrawerTab) {
        _uiState.update { it.copy(drawerTab = tab) }
    }

    fun expandFolderBranch(folderPath: String) {
        val parts = folderPath.trim('/').split('/').filter { it.isNotEmpty() }
        if (parts.isEmpty()) return
        val ancestors = mutableSetOf<String>()
        var current = ""
        for (part in parts) {
            current = if (current.isEmpty()) part else "$current/$part"
            ancestors.add(current)
        }
        _uiState.update { it.copy(expandedFolders = it.expandedFolders + ancestors) }
    }

    fun toggleBookmarkForActiveNote() {
        val path = _uiState.value.activeNote?.path ?: return
        toggleBookmark(path)
    }

    fun toggleBookmark(path: String) {
        viewModelScope.launch {
            val result = withContext(Dispatchers.IO) {
                sessionMutex.withLock {
                    runCatching {
                        val session = activeSession ?: error("No vault is currently open.")
                        session.toggleFileBookmark(path)
                    }
                }
            }
            result.onSuccess { updated ->
                _uiState.update { it.copy(bookmarks = updated, errorMessage = null) }
            }.onFailure { err ->
                _uiState.update { it.copy(errorMessage = err.message ?: "Unable to update bookmark.") }
            }
        }
    }

    fun isFileBookmarked(path: String): Boolean = _uiState.value.bookmarks.any {
        it.kind == "file" && it.subpath == null && it.path.equals(path, ignoreCase = true)
    }

    fun obsidianUrlFor(path: String): String {
        val vault = Uri.encode(_uiState.value.sessionInfo?.name ?: "Vault")
        val file = Uri.encode(path)
        return "obsidian://open?vault=$vault&file=$file"
    }

    fun fullPathFor(path: String): String {
        val root = _uiState.value.activeRootPath?.trimEnd('/') ?: return path
        return "$root/$path"
    }

    fun showFileContextMenu(entry: FileEntry?) {
        _uiState.update { it.copy(contextMenuFile = entry) }
    }

    fun setPendingRenameFile(entry: FileEntry?) {
        _uiState.update { it.copy(pendingRenameFile = entry) }
    }

    fun setPendingMoveFile(entry: FileEntry?) {
        _uiState.update { it.copy(pendingMoveFile = entry) }
    }

    fun setPendingDeleteFile(entry: FileEntry?) {
        _uiState.update { it.copy(pendingDeleteFile = entry) }
    }

    fun setPendingMergeSourceFile(entry: FileEntry?) {
        _uiState.update { it.copy(pendingMergeSourceFile = entry) }
    }

    fun reportInfoMessage(message: String) {
        _uiState.update { it.copy(errorMessage = message) }
    }

    fun renameFile(entry: FileEntry, rawName: String) {
        val trimmed = rawName.trim()
        if (trimmed.isEmpty() || '/' in trimmed || '\\' in trimmed || ':' in trimmed) {
            _uiState.update { it.copy(errorMessage = "Enter a valid file name.") }
            return
        }
        val targetName = if (entry.kind == "markdown" && !trimmed.endsWith(".md", ignoreCase = true)) {
            "$trimmed.md"
        } else {
            trimmed
        }
        val destination = if (entry.parentFolder.isEmpty()) targetName else "${entry.parentFolder}/$targetName"
        moveOrRenameFile(entry, destination)
    }

    fun moveFile(entry: FileEntry, rawFolder: String) {
        val cleanedFolder = rawFolder.trim().trim('/')
        val destination = if (cleanedFolder.isEmpty()) entry.name else "$cleanedFolder/${entry.name}"
        moveOrRenameFile(entry, destination)
    }

    private fun moveOrRenameFile(entry: FileEntry, destinationPath: String) {
        val sortOrder = _uiState.value.fileSortOrder
        viewModelScope.launch {
            val result = withContext(Dispatchers.IO) {
                sessionMutex.withLock {
                    runCatching {
                        val session = activeSession ?: error("No vault is currently open.")
                        if (_uiState.value.isEditing && _uiState.value.activeNote?.path.equals(entry.path, ignoreCase = true)) {
                            session.saveEditor()
                            session.closeEditor()
                        }
                        val newPath = session.renameFile(entry.path, destinationPath)
                        val info = session.info()
                        val listing = session.listFiles()
                        val tree = VaultTreeBuilder.build(listing, sortOrder)
                        val bookmarks = runCatching { session.listBookmarks() }.getOrDefault(emptyList())
                        val props = runCatching { session.listAllProperties() }.getOrDefault(emptyList())
                        val tags = runCatching { session.listTags() }.getOrDefault(emptyList())
                        val note = if (_uiState.value.activeNote?.path.equals(entry.path, ignoreCase = true)) {
                            runCatching { session.readNote(newPath) }.getOrNull()
                        } else {
                            null
                        }
                        FileOpSnapshot(newPath, info, listing, tree, bookmarks, props, tags, note)
                    }
                }
            }
            result.onSuccess { snap ->
                _uiState.update { state ->
                    val updatedTabs = state.tabs.map { tab ->
                        val replaced = tab.history.map {
                            if (it.equals(entry.path, ignoreCase = true)) snap.primaryPath else it
                        }
                        tab.copy(history = replaced)
                    }
                    val activeWasTarget = state.activeNote?.path.equals(entry.path, ignoreCase = true)
                    state.copy(
                        sessionInfo = snap.info,
                        listing = snap.listing,
                        treeNodes = snap.tree,
                        bookmarks = snap.bookmarks,
                        vaultProperties = snap.props,
                        vaultTags = snap.tags,
                        tabs = updatedTabs,
                        activeNote = if (activeWasTarget) snap.note else state.activeNote,
                        isEditing = if (activeWasTarget) false else state.isEditing,
                        editorState = if (activeWasTarget) null else state.editorState,
                        pendingRenameFile = null,
                        pendingMoveFile = null,
                        errorMessage = null,
                    )
                }
            }.onFailure { err ->
                _uiState.update { it.copy(errorMessage = err.message ?: "Unable to rename file.") }
            }
        }
    }

    fun duplicateFile(entry: FileEntry) {
        val sortOrder = _uiState.value.fileSortOrder
        viewModelScope.launch {
            val result = withContext(Dispatchers.IO) {
                sessionMutex.withLock {
                    runCatching {
                        val session = activeSession ?: error("No vault is currently open.")
                        val copyPath = session.duplicateFile(entry.path)
                        val info = session.info()
                        val listing = session.listFiles()
                        val tree = VaultTreeBuilder.build(listing, sortOrder)
                        val props = runCatching { session.listAllProperties() }.getOrDefault(emptyList())
                        val tags = runCatching { session.listTags() }.getOrDefault(emptyList())
                        val note = if (entry.kind == "markdown") {
                            runCatching { session.readNote(copyPath) }.getOrNull()
                        } else {
                            null
                        }
                        FileOpSnapshot(copyPath, info, listing, tree, _uiState.value.bookmarks, props, tags, note)
                    }
                }
            }
            result.onSuccess { snap ->
                _uiState.update { state ->
                    if (snap.note != null) {
                        val tab = NoteTab(history = listOf(snap.note.path))
                        state.copy(
                            sessionInfo = snap.info,
                            listing = snap.listing,
                            treeNodes = snap.tree,
                            vaultProperties = snap.props,
                            vaultTags = snap.tags,
                            tabs = state.tabs + tab,
                            activeTabId = tab.id,
                            activeNote = snap.note,
                            isEditing = false,
                            editorState = null,
                            errorMessage = null,
                        )
                    } else {
                        state.copy(
                            sessionInfo = snap.info,
                            listing = snap.listing,
                            treeNodes = snap.tree,
                            vaultProperties = snap.props,
                            vaultTags = snap.tags,
                            errorMessage = null,
                        )
                    }
                }
            }.onFailure { err ->
                _uiState.update { it.copy(errorMessage = err.message ?: "Unable to duplicate file.") }
            }
        }
    }

    fun deleteFile(entry: FileEntry) {
        val sortOrder = _uiState.value.fileSortOrder
        viewModelScope.launch {
            val result = withContext(Dispatchers.IO) {
                sessionMutex.withLock {
                    runCatching {
                        val session = activeSession ?: error("No vault is currently open.")
                        if (_uiState.value.isEditing && _uiState.value.activeNote?.path.equals(entry.path, ignoreCase = true)) {
                            session.closeEditor()
                        }
                        session.trashFile(entry.path)
                        val info = session.info()
                        val listing = session.listFiles()
                        val tree = VaultTreeBuilder.build(listing, sortOrder)
                        val bookmarks = runCatching { session.listBookmarks() }.getOrDefault(emptyList())
                        val props = runCatching { session.listAllProperties() }.getOrDefault(emptyList())
                        val tags = runCatching { session.listTags() }.getOrDefault(emptyList())
                        FileOpSnapshot(entry.path, info, listing, tree, bookmarks, props, tags, null)
                    }
                }
            }
            result.onSuccess { snap ->
                _uiState.update { state ->
                    val remainingTabs = state.tabs.filterNot { it.currentPath.equals(entry.path, ignoreCase = true) }
                    val nextActiveId = if (state.activeTabId != null && remainingTabs.any { it.id == state.activeTabId }) {
                        state.activeTabId
                    } else {
                        remainingTabs.lastOrNull()?.id
                    }
                    val deletedActive = state.activeNote?.path.equals(entry.path, ignoreCase = true)
                    state.copy(
                        sessionInfo = snap.info,
                        listing = snap.listing,
                        treeNodes = snap.tree,
                        bookmarks = snap.bookmarks,
                        vaultProperties = snap.props,
                        vaultTags = snap.tags,
                        tabs = remainingTabs,
                        activeTabId = nextActiveId,
                        activeNote = if (deletedActive) null else state.activeNote,
                        isEditing = if (deletedActive) false else state.isEditing,
                        editorState = if (deletedActive) null else state.editorState,
                        pendingDeleteFile = null,
                        errorMessage = null,
                    )
                }
            }.onFailure { err ->
                _uiState.update { it.copy(errorMessage = err.message ?: "Unable to delete file.") }
            }
        }
    }

    fun mergeFile(source: FileEntry, targetPath: String) {
        val sortOrder = _uiState.value.fileSortOrder
        viewModelScope.launch {
            val result = withContext(Dispatchers.IO) {
                sessionMutex.withLock {
                    runCatching {
                        val session = activeSession ?: error("No vault is currently open.")
                        if (_uiState.value.isEditing && _uiState.value.activeNote?.path.equals(source.path, ignoreCase = true)) {
                            session.saveEditor()
                            session.closeEditor()
                        }
                        session.mergeNotes(source.path, targetPath)
                        val info = session.info()
                        val listing = session.listFiles()
                        val tree = VaultTreeBuilder.build(listing, sortOrder)
                        val note = session.readNote(targetPath)
                        val props = runCatching { session.listAllProperties() }.getOrDefault(emptyList())
                        val tags = runCatching { session.listTags() }.getOrDefault(emptyList())
                        FileOpSnapshot(note.path, info, listing, tree, _uiState.value.bookmarks, props, tags, note)
                    }
                }
            }
            result.onSuccess { snap ->
                _uiState.update { state ->
                    val updatedTabs = state.tabs.map { tab ->
                        tab.copy(
                            history = tab.history.map {
                                if (it.equals(source.path, ignoreCase = true)) snap.primaryPath else it
                            },
                        )
                    }
                    state.copy(
                        sessionInfo = snap.info,
                        listing = snap.listing,
                        treeNodes = snap.tree,
                        vaultProperties = snap.props,
                        vaultTags = snap.tags,
                        tabs = updatedTabs,
                        activeNote = snap.note,
                        isEditing = false,
                        editorState = null,
                        pendingMergeSourceFile = null,
                        errorMessage = null,
                    )
                }
            }.onFailure { err ->
                _uiState.update { it.copy(errorMessage = err.message ?: "Unable to merge notes.") }
            }
        }
    }

    private data class FileOpSnapshot(
        val primaryPath: String,
        val info: VaultInfo,
        val listing: VaultListing,
        val tree: List<VaultTreeNode>,
        val bookmarks: List<BookmarkEntry>,
        val props: List<VaultPropertyEntry>,
        val tags: List<VaultTagEntry>,
        val note: NoteView?,
    )

    fun openPropertySearch(propertyName: String) {
        val escaped = propertyName.replace("\"", "\\\"")
        val needsQuotes = propertyName.any { it.isWhitespace() || it == ':' || it == ']' || it == '"' }
        val query = if (needsQuotes) "[\"$escaped\"]" else "[$propertyName]"
        _uiState.update { it.copy(drawerTab = DrawerTab.SEARCH) }
        runVaultSearch(query)
    }

    fun openTagSearch(tagName: String) {
        val normalized = tagName.removePrefix("#")
        _uiState.update { it.copy(drawerTab = DrawerTab.SEARCH) }
        runVaultSearch("tag:#$normalized")
    }

    fun updateSearchQuery(query: String) {
        _uiState.update { it.copy(searchQuery = query) }
    }

    fun setFileSortOrder(order: FileSortOrder) {
        _uiState.update { state ->
            val rebuilt = state.listing?.let { VaultTreeBuilder.build(it, order) } ?: state.treeNodes
            state.copy(fileSortOrder = order, treeNodes = rebuilt)
        }
    }

    fun toggleExpandAllFolders() {
        _uiState.update { state ->
            if (state.expandedFolders.isEmpty()) {
                state.copy(expandedFolders = state.listing?.folders?.toSet().orEmpty())
            } else {
                state.copy(expandedFolders = emptySet())
            }
        }
    }

    fun toggleAutoRevealActiveFile() {
        _uiState.update { state ->
            val next = !state.autoRevealActiveFile
            val expanded = if (next && state.activeNote != null) {
                state.expandedFolders + ancestorFolders(state.activeNote.path)
            } else {
                state.expandedFolders
            }
            state.copy(autoRevealActiveFile = next, expandedFolders = expanded)
        }
    }

    fun setNewFolderDialogVisible(visible: Boolean) {
        _uiState.update { it.copy(showingNewFolderDialog = visible) }
    }

    fun createFolder(rawPath: String) {
        val trimmed = rawPath.trim().trim('/')
        if (trimmed.isEmpty()) return
        val sortOrder = _uiState.value.fileSortOrder
        viewModelScope.launch {
            val result = withContext(Dispatchers.IO) {
                sessionMutex.withLock {
                    runCatching {
                        val session = activeSession ?: error("No vault is currently open.")
                        session.createFolder(trimmed)
                        val info = session.info()
                        val listing = session.listFiles()
                        val tree = VaultTreeBuilder.build(listing, sortOrder)
                        Triple(info, listing, tree)
                    }
                }
            }
            result.onSuccess { (info, listing, tree) ->
                _uiState.update { state ->
                    state.copy(
                        sessionInfo = info,
                        listing = listing,
                        treeNodes = tree,
                        expandedFolders = state.expandedFolders + ancestorFolders("$trimmed/_"),
                        showingNewFolderDialog = false,
                        errorMessage = null,
                    )
                }
            }.onFailure { err ->
                _uiState.update { it.copy(errorMessage = err.message ?: "Unable to create folder.") }
            }
        }
    }

    private fun ancestorFolders(path: String): Set<String> {
        val parts = path.trim('/').split('/').dropLast(1).filter { it.isNotEmpty() }
        val ancestors = mutableSetOf<String>()
        var current = ""
        for (part in parts) {
            current = if (current.isEmpty()) part else "$current/$part"
            ancestors.add(current)
        }
        return ancestors
    }

    fun toggleFolder(path: String) {
        _uiState.update { state ->
            val updated = if (path in state.expandedFolders) {
                state.expandedFolders - path
            } else {
                state.expandedFolders + path
            }
            state.copy(expandedFolders = updated)
        }
    }

    fun selectFile(entry: FileEntry?) {
        _uiState.update { it.copy(selectedFile = entry) }
    }

    fun consumePendingHeading() {
        _uiState.update { it.copy(pendingHeadingScroll = null) }
    }

    fun openInspector(panel: InspectorPanel = _uiState.value.inspectorPanel) {
        _uiState.update { it.copy(showingInspectorSheet = true, inspectorPanel = panel) }
    }

    fun dismissInspector() {
        _uiState.update { it.copy(showingInspectorSheet = false) }
    }

    fun selectInspectorPanel(panel: InspectorPanel) {
        _uiState.update { it.copy(inspectorPanel = panel) }
    }

    fun setNewNoteDialogVisible(visible: Boolean) {
        _uiState.update { it.copy(showingNewNoteDialog = visible) }
    }

    fun setSettingsVisible(visible: Boolean) {
        _uiState.update { it.copy(showingSettings = visible) }
    }

    fun applySettingsPatch(patch: SettingsPatch) {
        viewModelScope.launch {
            val result = withContext(Dispatchers.IO) {
                sessionMutex.withLock {
                    runCatching {
                        val session = activeSession ?: error("No vault is currently open.")
                        val updated = session.updateSettings(patch)
                        val info = session.info()
                        val css = session.themeCss()
                        val notePath = _uiState.value.activeNote?.path
                        val refreshedNote = if (!_uiState.value.isEditing && notePath != null) {
                            runCatching { session.readNote(notePath) }.getOrNull()
                        } else {
                            null
                        }
                        Pair(Pair(info, updated), Pair(css, refreshedNote))
                    }
                }
            }
            result.onSuccess { (meta, rest) ->
                _uiState.update { state ->
                    state.copy(
                        sessionInfo = meta.first,
                        settings = meta.second,
                        themeCss = rest.first,
                        activeNote = rest.second ?: state.activeNote,
                        errorMessage = null,
                    )
                }
            }.onFailure { err ->
                _uiState.update { it.copy(errorMessage = err.message ?: "Unable to update settings.") }
            }
        }
    }

    fun runVaultSearch(query: String) {
        _uiState.update { it.copy(vaultSearchQuery = query, vaultSearchError = null) }
        if (query.trim().isEmpty()) {
            _uiState.update { it.copy(vaultSearchHits = emptyList()) }
            return
        }
        viewModelScope.launch {
            val result = withContext(Dispatchers.IO) {
                sessionMutex.withLock {
                    runCatching {
                        activeSession?.search(query, 50).orEmpty()
                    }
                }
            }
            if (_uiState.value.vaultSearchQuery == query) {
                result.onSuccess { hits ->
                    _uiState.update { it.copy(vaultSearchHits = hits, vaultSearchError = null) }
                }.onFailure { err ->
                    _uiState.update {
                        it.copy(vaultSearchHits = emptyList(), vaultSearchError = err.message ?: "Search failed")
                    }
                }
            }
        }
    }

    fun openQuickSwitcher() {
        _uiState.update { it.copy(showingQuickSwitcher = true) }
        runQuickSwitch(_uiState.value.quickSwitchQuery)
    }

    fun dismissQuickSwitcher() {
        _uiState.update { it.copy(showingQuickSwitcher = false) }
    }

    fun runQuickSwitch(query: String) {
        _uiState.update { it.copy(quickSwitchQuery = query) }
        viewModelScope.launch {
            val result = withContext(Dispatchers.IO) {
                sessionMutex.withLock {
                    runCatching {
                        activeSession?.quickSwitch(query, 50).orEmpty()
                    }
                }
            }
            if (_uiState.value.quickSwitchQuery == query) {
                result.onSuccess { hits ->
                    _uiState.update { it.copy(quickSwitchHits = hits) }
                }.onFailure { err ->
                    _uiState.update { it.copy(errorMessage = err.message ?: "Quick switcher failed.") }
                }
            }
        }
    }

    fun openCommandPalette() {
        _uiState.update { it.copy(showingCommandPalette = true) }
        runCommandSearch("")
    }

    fun dismissCommandPalette() {
        _uiState.update { it.copy(showingCommandPalette = false) }
    }

    fun runCommandSearch(query: String) {
        _uiState.update { it.copy(commandQuery = query) }
        viewModelScope.launch {
            val result = withContext(Dispatchers.IO) {
                sessionMutex.withLock {
                    runCatching {
                        activeSession?.commands(query, 250).orEmpty()
                    }
                }
            }
            if (_uiState.value.commandQuery == query) {
                result.onSuccess { items ->
                    _uiState.update { it.copy(commandItems = items) }
                }.onFailure { err ->
                    _uiState.update { it.copy(errorMessage = err.message ?: "Command lookup failed.") }
                }
            }
        }
    }

    fun createAndOpenNote(rawTitle: String) {
        val trimmed = rawTitle.trim()
        if (trimmed.isEmpty()) return
        val path = if (trimmed.endsWith(".md")) trimmed else "$trimmed.md"
        val title = MarkdownHtmlBuilder.displayTitle(path)
        val initialContent = "# $title\n\n"

        viewModelScope.launch {
            val result = withContext(Dispatchers.IO) {
                sessionMutex.withLock {
                    runCatching {
                        val session = activeSession ?: error("No vault is currently open.")
                        if (_uiState.value.isEditing) {
                            session.saveEditor()
                            session.closeEditor()
                        }
                        session.createNote(path, initialContent)
                        val info = session.info()
                        val listing = session.listFiles()
                        val tree = VaultTreeBuilder.build(listing, _uiState.value.fileSortOrder)
                        val note = session.readNote(path)
                        val editor = session.openEditor(path)
                        Triple(info, listing, Pair(tree, Pair(note, editor)))
                    }
                }
            }
            result.onSuccess { (info, listing, rest) ->
                val tree = rest.first
                val (note, editor) = rest.second
                val newTab = NoteTab(history = listOf(note.path))
                _uiState.update { state ->
                    state.copy(
                        sessionInfo = info,
                        listing = listing,
                        treeNodes = tree,
                        tabs = state.tabs + newTab,
                        activeTabId = newTab.id,
                        activeNote = note,
                        isEditing = true,
                        editorState = editor,
                        editorSelectionStartUtf16 = editor.selStartUtf16,
                        editorSelectionEndUtf16 = editor.selEndUtf16,
                        editorProgrammaticVersion = state.editorProgrammaticVersion + 1,
                        editorFocusVersion = state.editorFocusVersion + 1,
                        showingQuickSwitcher = false,
                        showingNewNoteDialog = false,
                        errorMessage = null,
                    )
                }
            }.onFailure { err ->
                _uiState.update { it.copy(errorMessage = err.message ?: "Unable to create note.") }
            }
        }
    }

    fun executeCommand(cmd: CommandItem, onOpenSearchDrawer: () -> Unit) {
        dismissCommandPalette()
        when (cmd.id) {
            "command-palette:open" -> openCommandPalette()
            "switcher:open", "workspace:new-tab" -> openQuickSwitcher()
            "global-search:open" -> {
                selectDrawerTab(DrawerTab.SEARCH)
                onOpenSearchDrawer()
            }
            "file-explorer:open", "file-explorer:reveal-active-file" -> {
                selectDrawerTab(DrawerTab.FILES)
                onOpenSearchDrawer()
            }
            "bookmarks:open" -> {
                selectDrawerTab(DrawerTab.BOOKMARKS)
                onOpenSearchDrawer()
            }
            "tag-pane:open" -> {
                selectDrawerTab(DrawerTab.TAGS)
                onOpenSearchDrawer()
            }
            "all-properties:open" -> {
                selectDrawerTab(DrawerTab.ALL_PROPERTIES)
                onOpenSearchDrawer()
            }
            "app:open-settings" -> setSettingsVisible(true)
            "file-explorer:new-file" -> setNewNoteDialogVisible(true)
            "outline:open" -> openInspector(InspectorPanel.OUTLINE)
            "backlink:open" -> openInspector(InspectorPanel.BACKLINKS)
            "outgoing-links:open" -> openInspector(InspectorPanel.LINKS)
            "markdown:toggle-preview" -> toggleEditMode()
            "editor:save-file" -> saveCurrentEdit()
            "app:go-back" -> goBack()
            "app:go-forward" -> goForward()
            "workspace:close" -> _uiState.value.activeTabId?.let { closeTab(it) }
            else -> {
                val action = EDITOR_ACTION_MAP[cmd.id]
                if (action != null) {
                    runOrEnterEditAndRunAction(action)
                } else {
                    _uiState.update {
                        it.copy(errorMessage = "\"${cmd.name}\" is not wired on mobile yet.")
                    }
                }
            }
        }
    }

    private fun runOrEnterEditAndRunAction(actionId: String) {
        if (_uiState.value.isEditing) {
            runEditorAction(actionId)
            return
        }
        val path = _uiState.value.activeNote?.path ?: return
        viewModelScope.launch {
            val result = withContext(Dispatchers.IO) {
                sessionMutex.withLock {
                    runCatching {
                        val session = activeSession ?: error("No vault is currently open.")
                        val opened = session.openEditor(path)
                        session.editorAction(actionId, opened.selStartUtf16, opened.selEndUtf16)
                    }
                }
            }
            result.onSuccess { updated ->
                _uiState.update {
                    it.copy(
                        isEditing = true,
                        editorState = updated,
                        editorSelectionStartUtf16 = updated.selStartUtf16,
                        editorSelectionEndUtf16 = updated.selEndUtf16,
                        editorProgrammaticVersion = it.editorProgrammaticVersion + 1,
                        editorFocusVersion = it.editorFocusVersion + 1,
                        errorMessage = null,
                    )
                }
            }.onFailure { err ->
                _uiState.update { it.copy(errorMessage = err.message ?: "Editor action failed.") }
            }
        }
    }

    fun toggleEditMode() {
        if (_uiState.value.isEditing) {
            saveAndExitEditMode()
        } else {
            enterEditMode()
        }
    }

    fun enterEditModeFromTap(focusHint: String?) {
        enterEditMode(focusHint = focusHint, placeCaretAtEnd = true)
    }

    private fun enterEditMode(focusHint: String? = null, placeCaretAtEnd: Boolean = true) {
        val path = _uiState.value.activeNote?.path ?: return
        viewModelScope.launch {
            val result = withContext(Dispatchers.IO) {
                sessionMutex.withLock {
                    runCatching {
                        val session = activeSession ?: error("No vault is currently open.")
                        var editor = session.openEditor(path)
                        val offset = resolvedCaretUtf16(
                            text = editor.text,
                            hint = focusHint,
                            fallbackOffset = editor.selStartUtf16,
                            placeAtEnd = placeCaretAtEnd,
                        )
                        if (offset != editor.selStartUtf16 || offset != editor.selEndUtf16) {
                            editor = session.syncEditor(editor.text, offset, offset)
                        }
                        editor
                    }
                }
            }
            result.onSuccess { editor ->
                _uiState.update {
                    it.copy(
                        isEditing = true,
                        editorState = editor,
                        editorSelectionStartUtf16 = editor.selStartUtf16,
                        editorSelectionEndUtf16 = editor.selEndUtf16,
                        editorProgrammaticVersion = it.editorProgrammaticVersion + 1,
                        editorFocusVersion = it.editorFocusVersion + 1,
                        errorMessage = null,
                    )
                }
            }.onFailure { err ->
                _uiState.update { it.copy(errorMessage = err.message ?: "Unable to open editor.") }
            }
        }
    }

    private fun resolvedCaretUtf16(
        text: String,
        hint: String?,
        fallbackOffset: Int,
        placeAtEnd: Boolean,
    ): Int {
        val needle = hint?.trim()?.take(80).orEmpty()
        if (needle.isNotEmpty()) {
            val idx = text.indexOf(needle, ignoreCase = true)
            if (idx >= 0) {
                val nl = text.indexOfAny(charArrayOf('\n', '\r'), startIndex = idx)
                return if (nl >= 0) nl else text.length
            }
        }
        return if (placeAtEnd) text.length else fallbackOffset.coerceIn(0, text.length)
    }

    fun saveCurrentEdit() {
        if (!_uiState.value.isEditing) return
        viewModelScope.launch {
            val result = withContext(Dispatchers.IO) {
                sessionMutex.withLock {
                    runCatching {
                        val session = activeSession ?: error("No vault is currently open.")
                        val saved = session.saveEditor()
                        val props = runCatching { session.listAllProperties() }.getOrDefault(emptyList())
                        val tags = runCatching { session.listTags() }.getOrDefault(emptyList())
                        Triple(saved, props, tags)
                    }
                }
            }
            result.onSuccess { (savedNote, props, tags) ->
                _uiState.update { state ->
                    state.copy(
                        activeNote = savedNote,
                        vaultProperties = props,
                        vaultTags = tags,
                        editorState = state.editorState?.copy(dirty = false),
                        errorMessage = null,
                    )
                }
            }.onFailure { err ->
                _uiState.update { it.copy(errorMessage = err.message ?: "Unable to save note.") }
            }
        }
    }

    private fun saveAndExitEditMode() {
        if (!_uiState.value.isEditing) return
        viewModelScope.launch {
            val result = withContext(Dispatchers.IO) {
                sessionMutex.withLock {
                    runCatching {
                        val session = activeSession ?: error("No vault is currently open.")
                        val saved = session.saveEditor()
                        session.closeEditor()
                        val props = runCatching { session.listAllProperties() }.getOrDefault(emptyList())
                        val tags = runCatching { session.listTags() }.getOrDefault(emptyList())
                        Triple(saved, props, tags)
                    }
                }
            }
            result.onSuccess { (savedNote, props, tags) ->
                _uiState.update {
                    it.copy(
                        activeNote = savedNote,
                        vaultProperties = props,
                        vaultTags = tags,
                        isEditing = false,
                        editorState = null,
                        errorMessage = null,
                    )
                }
            }.onFailure { err ->
                _uiState.update { it.copy(errorMessage = err.message ?: "Unable to save note.") }
            }
        }
    }

    fun syncEditorInput(text: String, selStartUtf16: Int, selEndUtf16: Int) {
        val token = ++latestSyncToken
        autoSaveJob?.cancel()
        _uiState.update {
            it.copy(
                editorSelectionStartUtf16 = selStartUtf16,
                editorSelectionEndUtf16 = selEndUtf16,
            )
        }
        viewModelScope.launch {
            val result = withContext(Dispatchers.IO) {
                sessionMutex.withLock {
                    runCatching {
                        val session = activeSession ?: error("No vault is currently open.")
                        session.syncEditor(text, selStartUtf16, selEndUtf16)
                    }
                }
            }
            result.onSuccess { synced ->
                if (latestSyncToken == token) {
                    _uiState.update { it.copy(editorState = synced) }
                    if (synced.dirty) {
                        scheduleAutoSave()
                    }
                }
            }.onFailure { err ->
                _uiState.update { it.copy(errorMessage = err.message ?: "Unable to sync editor.") }
            }
        }
    }

    private fun scheduleAutoSave() {
        autoSaveJob?.cancel()
        autoSaveJob = viewModelScope.launch {
            delay(600L)
            if (!_uiState.value.isEditing || _uiState.value.editorState?.dirty != true) return@launch
            val result = withContext(Dispatchers.IO) {
                sessionMutex.withLock {
                    runCatching {
                        val session = activeSession ?: error("No vault is currently open.")
                        val saved = session.saveEditor()
                        val props = runCatching { session.listAllProperties() }.getOrDefault(emptyList())
                        val tags = runCatching { session.listTags() }.getOrDefault(emptyList())
                        Triple(saved, props, tags)
                    }
                }
            }
            result.onSuccess { (savedNote, props, tags) ->
                _uiState.update { state ->
                    state.copy(
                        activeNote = savedNote,
                        vaultProperties = props,
                        vaultTags = tags,
                        editorState = state.editorState?.copy(dirty = false),
                    )
                }
            }
        }
    }

    fun runEditorAction(actionId: String) {
        val state = _uiState.value
        if (!state.isEditing) return
        val selStart = state.editorSelectionStartUtf16
        val selEnd = state.editorSelectionEndUtf16
        viewModelScope.launch {
            val result = withContext(Dispatchers.IO) {
                sessionMutex.withLock {
                    runCatching {
                        val session = activeSession ?: error("No vault is currently open.")
                        session.editorAction(actionId, selStart, selEnd)
                    }
                }
            }
            result.onSuccess { updated ->
                _uiState.update {
                    it.copy(
                        editorState = updated,
                        editorSelectionStartUtf16 = updated.selStartUtf16,
                        editorSelectionEndUtf16 = updated.selEndUtf16,
                        editorProgrammaticVersion = it.editorProgrammaticVersion + 1,
                        editorFocusVersion = it.editorFocusVersion + 1,
                        errorMessage = null,
                    )
                }
            }.onFailure { err ->
                _uiState.update { it.copy(errorMessage = err.message ?: "Editor action failed.") }
            }
        }
    }

    fun openFileEntry(entry: FileEntry, inNewTab: Boolean = false) {
        if (entry.kind == "markdown") {
            openNote(entry.path, inNewTab = inNewTab, heading = null)
        } else {
            _uiState.update { it.copy(selectedFile = entry) }
        }
    }

    fun openNote(path: String, inNewTab: Boolean = false, heading: String? = null) {
        viewModelScope.launch {
            val result = withContext(Dispatchers.IO) {
                sessionMutex.withLock {
                    runCatching {
                        val session = activeSession ?: error("No vault is currently open.")
                        if (_uiState.value.isEditing) {
                            session.saveEditor()
                            session.closeEditor()
                        }
                        session.readNote(path)
                    }
                }
            }
            result.onSuccess { note ->
                _uiState.update { state ->
                    val currentId = state.activeTabId
                    val currentIndex = if (!inNewTab && currentId != null) {
                        state.tabs.indexOfFirst { it.id == currentId }
                    } else {
                        -1
                    }
                    if (currentIndex >= 0) {
                        val updatedTabs = state.tabs.toMutableList()
                        updatedTabs[currentIndex] = updatedTabs[currentIndex].navigatedTo(note.path)
                        state.copy(
                            tabs = updatedTabs,
                            activeNote = note,
                            expandedFolders = if (state.autoRevealActiveFile) {
                                state.expandedFolders + ancestorFolders(note.path)
                            } else {
                                state.expandedFolders
                            },
                            isEditing = false,
                            editorState = null,
                            pendingHeadingScroll = heading,
                            errorMessage = null,
                        )
                    } else {
                        val tab = NoteTab(history = listOf(note.path))
                        state.copy(
                            tabs = state.tabs + tab,
                            activeTabId = tab.id,
                            activeNote = note,
                            expandedFolders = if (state.autoRevealActiveFile) {
                                state.expandedFolders + ancestorFolders(note.path)
                            } else {
                                state.expandedFolders
                            },
                            isEditing = false,
                            editorState = null,
                            pendingHeadingScroll = heading,
                            errorMessage = null,
                        )
                    }
                }
            }.onFailure { err ->
                _uiState.update { it.copy(errorMessage = err.message ?: "Unable to open note.") }
            }
        }
    }

    fun openInternalLink(linktext: String) {
        val sourcePath = _uiState.value.activeNote?.path ?: return
        val split = linktext.split('#', limit = 2)
        val notePart = split.firstOrNull().orEmpty()
        val heading = split.getOrNull(1)

        if (notePart.isEmpty() && !heading.isNullOrEmpty()) {
            _uiState.update { it.copy(pendingHeadingScroll = heading) }
            return
        }

        viewModelScope.launch {
            val resolved = withContext(Dispatchers.IO) {
                sessionMutex.withLock {
                    activeSession?.resolveLink(linktext, sourcePath)
                }
            }
            if (resolved == null) {
                _uiState.update {
                    it.copy(errorMessage = "\"$notePart\" does not exist in this vault yet.")
                }
                return@launch
            }
            val fileEntry = _uiState.value.listing?.files?.firstOrNull {
                it.path.equals(resolved, ignoreCase = true)
            }
            if (fileEntry != null && fileEntry.kind != "markdown") {
                _uiState.update { it.copy(selectedFile = fileEntry) }
                return@launch
            }
            openNote(resolved, inNewTab = false, heading = heading)
        }
    }

    fun switchToTab(tabId: String) {
        val tab = _uiState.value.tabs.firstOrNull { it.id == tabId } ?: return
        _uiState.update { it.copy(activeTabId = tab.id) }
        loadNoteIntoActiveView(tab.currentPath)
    }

    fun closeTab(tabId: String) {
        val state = _uiState.value
        val idx = state.tabs.indexOfFirst { it.id == tabId }
        if (idx < 0) return
        val remaining = state.tabs.toMutableList().apply { removeAt(idx) }
        if (remaining.isEmpty()) {
            _uiState.update {
                it.copy(tabs = emptyList(), activeTabId = null, activeNote = null, isEditing = false, editorState = null)
            }
            return
        }
        if (state.activeTabId == tabId) {
            val nextTab = remaining[minOf(idx, remaining.lastIndex)]
            _uiState.update { it.copy(tabs = remaining, activeTabId = nextTab.id) }
            loadNoteIntoActiveView(nextTab.currentPath)
        } else {
            _uiState.update { it.copy(tabs = remaining) }
        }
    }

    fun goBack() {
        val state = _uiState.value
        val idx = state.tabs.indexOfFirst { it.id == state.activeTabId }
        if (idx < 0) return
        val stepped = state.tabs[idx].steppedBack() ?: return
        val updatedTabs = state.tabs.toMutableList().apply { this[idx] = stepped }
        _uiState.update { it.copy(tabs = updatedTabs) }
        loadNoteIntoActiveView(stepped.currentPath)
    }

    fun goForward() {
        val state = _uiState.value
        val idx = state.tabs.indexOfFirst { it.id == state.activeTabId }
        if (idx < 0) return
        val stepped = state.tabs[idx].steppedForward() ?: return
        val updatedTabs = state.tabs.toMutableList().apply { this[idx] = stepped }
        _uiState.update { it.copy(tabs = updatedTabs) }
        loadNoteIntoActiveView(stepped.currentPath)
    }

    private fun loadNoteIntoActiveView(path: String) {
        viewModelScope.launch {
            val result = withContext(Dispatchers.IO) {
                sessionMutex.withLock {
                    runCatching {
                        val session = activeSession ?: error("No vault is currently open.")
                        if (_uiState.value.isEditing) {
                            session.saveEditor()
                            session.closeEditor()
                        }
                        session.readNote(path)
                    }
                }
            }
            result.onSuccess { note ->
                _uiState.update { it.copy(activeNote = note, isEditing = false, editorState = null, errorMessage = null) }
            }.onFailure { err ->
                _uiState.update { it.copy(errorMessage = err.message ?: "Unable to open note.") }
            }
        }
    }

    private fun loadVault(
        uri: Uri,
        persistSelection: Boolean,
        suppressErrorOnFailure: Boolean = false,
    ) {
        val switchingSource = activeTreeUri != uri || activeLocalPath != null
        _uiState.update { it.copy(isLoading = true, errorMessage = null) }

        viewModelScope.launch {
            val result = withContext(Dispatchers.IO) {
                openSession {
                    val context = getApplication<Application>()
                    val resolved = SafVaultResolver.resolve(context, uri)
                    resolved to openVaultSession(resolved.rootPath, resolved.displayName, resolved.isSafSnapshot)
                }
            }

            result.onSuccess { (resolved, loaded) ->
                activeTreeUri = uri
                activeLocalPath = null
                if (persistSelection) {
                    prefs.edit()
                        .putString(KEY_RECENT_URI, uri.toString())
                        .remove(KEY_RECENT_LOCAL_PATH)
                        .putString(KEY_RECENT_NAME, loaded.info.name)
                        .apply()
                }
                applyLoadedVault(loaded, switchingSource, resolved.rootPath, resolved.isSafSnapshot)
            }.onFailure { error ->
                if (suppressErrorOnFailure) {
                    prefs.edit().remove(KEY_RECENT_URI).apply()
                    findMostRecentInAppVault(inAppVaultsRoot())?.let { fallbackDir ->
                        loadLocalDirectory(fallbackDir, persistSelection = false, suppressErrorOnFailure = true)
                        return@launch
                    }
                }
                _uiState.update {
                    it.copy(
                        isLoading = false,
                        errorMessage = if (suppressErrorOnFailure) null else (error.message ?: "Unable to open vault folder."),
                    )
                }
            }
        }
    }

    private fun loadLocalDirectory(
        dir: File,
        persistSelection: Boolean,
        suppressErrorOnFailure: Boolean = false,
    ) {
        val path = dir.absolutePath
        val switchingSource = activeLocalPath != path || activeTreeUri != null
        _uiState.update { it.copy(isLoading = true, errorMessage = null) }

        viewModelScope.launch {
            val result = withContext(Dispatchers.IO) {
                openSession {
                    openVaultSession(path, dir.name, isSafSnapshot = false)
                }
            }

            result.onSuccess { loaded ->
                activeTreeUri = null
                activeLocalPath = path
                if (persistSelection) {
                    prefs.edit()
                        .remove(KEY_RECENT_URI)
                        .putString(KEY_RECENT_LOCAL_PATH, path)
                        .putString(KEY_RECENT_NAME, loaded.info.name)
                        .apply()
                }
                applyLoadedVault(loaded, switchingSource, path, isSafSnapshot = false)
            }.onFailure { error ->
                if (suppressErrorOnFailure) {
                    prefs.edit().remove(KEY_RECENT_LOCAL_PATH).apply()
                }
                _uiState.update {
                    it.copy(
                        isLoading = false,
                        errorMessage = if (suppressErrorOnFailure) null else (error.message ?: "Unable to open vault folder."),
                    )
                }
            }
        }
    }

    private suspend fun <T> openSession(block: () -> T): Result<T> =
        sessionMutex.withLock { runCatching(block) }

    private fun openVaultSession(
        rootPath: String,
        displayNameOverride: String,
        isSafSnapshot: Boolean,
    ): VaultLoadResult {
        val session = ScoriaVaultSession(rootPath)
        val rawInfo = session.info()
        val displayInfo = if (isSafSnapshot && displayNameOverride.isNotBlank()) {
            rawInfo.copy(name = displayNameOverride)
        } else {
            rawInfo
        }
        val listing = session.listFiles()
        val tree = VaultTreeBuilder.build(listing, _uiState.value.fileSortOrder)
        val settings = session.settings()
        val themeCss = session.themeCss()
        val bookmarks = runCatching { session.listBookmarks() }.getOrDefault(emptyList())
        val props = runCatching { session.listAllProperties() }.getOrDefault(emptyList())
        val tags = runCatching { session.listTags() }.getOrDefault(emptyList())
        val initialPath = defaultEntryNotePath(listing)
        val initialNote = initialPath?.let { runCatching { session.readNote(it) }.getOrNull() }
        activeSession?.close()
        activeSession = session
        return VaultLoadResult(displayInfo, listing, tree, initialNote, settings, themeCss, bookmarks, props, tags)
    }

    private fun applyLoadedVault(
        loaded: VaultLoadResult,
        switchingSource: Boolean,
        rootPath: String,
        isSafSnapshot: Boolean,
    ) {
        _uiState.update { current ->
            val currentActivePath = current.activeNote?.path
            if (switchingSource || current.tabs.isEmpty()) {
                val initialTab = loaded.initialNote?.let { NoteTab(history = listOf(it.path)) }
                current.copy(
                    sessionInfo = loaded.info,
                    listing = loaded.listing,
                    treeNodes = loaded.tree,
                    expandedFolders = emptySet(),
                    bookmarks = loaded.bookmarks,
                    vaultProperties = loaded.props,
                    vaultTags = loaded.tags,
                    tabs = initialTab?.let { listOf(it) } ?: emptyList(),
                    activeTabId = initialTab?.id,
                    activeNote = loaded.initialNote,
                    activeRootPath = rootPath,
                    settings = loaded.settings,
                    themeCss = loaded.themeCss,
                    isEditing = false,
                    editorState = null,
                    recentVaultName = loaded.info.name,
                    isSafSnapshot = isSafSnapshot,
                    isLoading = false,
                    errorMessage = null,
                )
            } else {
                current.copy(
                    sessionInfo = loaded.info,
                    listing = loaded.listing,
                    treeNodes = loaded.tree,
                    bookmarks = loaded.bookmarks,
                    vaultProperties = loaded.props,
                    vaultTags = loaded.tags,
                    activeRootPath = rootPath,
                    settings = loaded.settings,
                    themeCss = loaded.themeCss,
                    recentVaultName = loaded.info.name,
                    isSafSnapshot = isSafSnapshot,
                    isLoading = false,
                    errorMessage = null,
                ).also {
                    if (currentActivePath != null) {
                        loadNoteIntoActiveView(currentActivePath)
                    }
                }
            }
        }
    }

    private data class VaultLoadResult(
        val info: VaultInfo,
        val listing: VaultListing,
        val tree: List<VaultTreeNode>,
        val initialNote: NoteView?,
        val settings: MobileSettings,
        val themeCss: String,
        val bookmarks: List<BookmarkEntry>,
        val props: List<VaultPropertyEntry>,
        val tags: List<VaultTagEntry>,
    )

    companion object {
        const val PREFS_NAME = "scoria_mobile_prefs"
        const val KEY_RECENT_URI = "recent_tree_uri"
        const val KEY_RECENT_LOCAL_PATH = "recent_local_path"
        const val KEY_RECENT_NAME = "recent_vault_name"
        const val KEY_APP_LANGUAGE = "app_language"
        const val KEY_DATE_FORMAT = "date_format"
        const val KEY_USE_24H_TIME = "use_24h_time"
        const val KEY_NOTIFY_SLOW_STARTUP = "notify_slow_startup"
        const val KEY_NATIVE_INTERFACE = "native_interface"
        const val KEY_FULL_SCREEN_MODE = "full_screen_mode"
        const val KEY_SHOW_EDITING_STATUS_BAR = "show_editing_mode_status_bar"
        const val KEY_PULL_DOWN_CMD_ID = "pull_down_command_id"
        const val KEY_PULL_DOWN_CMD_NAME = "pull_down_command_name"

        fun findMostRecentInAppVault(vaultsRoot: File): File? {
            if (!vaultsRoot.isDirectory) return null
            val children = vaultsRoot.listFiles() ?: return null
            return children
                .filter { dir -> dir.isDirectory && File(dir, ".obsidian").isDirectory }
                .maxByOrNull { dir ->
                    maxOf(File(dir, ".obsidian").lastModified(), dir.lastModified())
                }
        }

        fun sanitizeVaultName(rawName: String): String? {
            val trimmed = rawName.trim()
            if (trimmed.isEmpty() ||
                trimmed == "." ||
                trimmed == ".." ||
                trimmed.contains('/') ||
                trimmed.contains('\\') ||
                trimmed.contains(':')
            ) {
                return null
            }
            return trimmed
        }

        val EDITOR_ACTION_MAP = mapOf(
            "editor:undo" to "undo",
            "editor:redo" to "redo",
            "editor:toggle-bold" to "bold",
            "editor:toggle-italics" to "italic",
            "editor:toggle-strikethrough" to "strikethrough",
            "editor:toggle-highlight" to "highlight",
            "editor:toggle-code" to "code",
            "editor:insert-wikilink" to "wikilink",
            "editor:insert-link" to "link",
            "editor:insert-embed" to "embed",
            "editor:toggle-checklist-status" to "checklist",
            "editor:toggle-bullet-list" to "bullet",
            "editor:toggle-numbered-list" to "ordered",
            "editor:toggle-blockquote" to "blockquote",
            "editor:set-heading-1" to "heading_1",
            "editor:set-heading-2" to "heading_2",
            "editor:set-heading-3" to "heading_3",
            "editor:insert-codeblock" to "code_block",
            "editor:insert-callout" to "callout",
            "editor:insert-horizontal-rule" to "hr",
        )

        fun defaultEntryNotePath(listing: VaultListing): String? {
            val mdFiles = listing.files.filter { it.kind == "markdown" }
            val preferred = listOf("Home.md", "Index.md", "README.md")
            for (name in preferred) {
                mdFiles.firstOrNull { it.path.equals(name, ignoreCase = true) }?.let { return it.path }
            }
            return mdFiles.firstOrNull()?.path
        }
    }
}
