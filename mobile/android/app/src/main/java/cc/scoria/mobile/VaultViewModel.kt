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

enum class VaultLocationSource {
    ON_THIS_DEVICE,
    GITHUB_REPO,
    OTHER,
}

enum class DrawerTab(val label: String) {
    FILES("Files"),
    SEARCH("Search"),
}

enum class InspectorPanel(val label: String) {
    OUTLINE("Outline"),
    BACKLINKS("Backlinks"),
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
    val tabs: List<NoteTab> = emptyList(),
    val activeTabId: String? = null,
    val activeNote: NoteView? = null,
    val activeRootPath: String? = null,
    val isEditing: Boolean = false,
    val editorState: EditorState? = null,
    val editorSelectionStartUtf16: Int = 0,
    val editorSelectionEndUtf16: Int = 0,
    val editorProgrammaticVersion: Int = 0,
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
    val inspectorPanel: InspectorPanel = InspectorPanel.OUTLINE,
    val showingNewNoteDialog: Boolean = false,
    val showingSettings: Boolean = false,
    val selectedLanguage: AppLanguage = AppLanguage.EN,
    val settings: MobileSettings? = null,
    val themeCss: String = "",
    val selectedFile: FileEntry? = null,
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

    private val _uiState = MutableStateFlow(
        VaultUiState(
            recentVaultName = prefs.getString(KEY_RECENT_NAME, null)
                ?.takeIf {
                    prefs.getString(KEY_RECENT_URI, null) != null ||
                        prefs.getString(KEY_RECENT_LOCAL_PATH, null) != null
                },
            selectedLanguage = AppLanguage.fromCode(prefs.getString(KEY_APP_LANGUAGE, null)),
        )
    )
    val uiState: StateFlow<VaultUiState> = _uiState.asStateFlow()

    override fun onCleared() {
        super.onCleared()
        activeSession?.close()
        activeSession = null
    }

    fun setLanguage(language: AppLanguage) {
        prefs.edit().putString(KEY_APP_LANGUAGE, language.code).apply()
        _uiState.update { it.copy(selectedLanguage = language) }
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
            loadLocalDirectory(File(localPath), persistSelection = true)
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
            )
        }
    }

    fun selectDrawerTab(tab: DrawerTab) {
        _uiState.update { it.copy(drawerTab = tab) }
    }

    fun updateSearchQuery(query: String) {
        _uiState.update { it.copy(searchQuery = query) }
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
        runCommandSearch(_uiState.value.commandQuery)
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
                        activeSession?.commands(query, 80).orEmpty()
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
                        val tree = VaultTreeBuilder.build(listing)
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

    private fun enterEditMode() {
        val path = _uiState.value.activeNote?.path ?: return
        viewModelScope.launch {
            val result = withContext(Dispatchers.IO) {
                sessionMutex.withLock {
                    runCatching {
                        val session = activeSession ?: error("No vault is currently open.")
                        session.openEditor(path)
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
                        errorMessage = null,
                    )
                }
            }.onFailure { err ->
                _uiState.update { it.copy(errorMessage = err.message ?: "Unable to open editor.") }
            }
        }
    }

    fun saveCurrentEdit() {
        if (!_uiState.value.isEditing) return
        viewModelScope.launch {
            val result = withContext(Dispatchers.IO) {
                sessionMutex.withLock {
                    runCatching {
                        val session = activeSession ?: error("No vault is currently open.")
                        session.saveEditor()
                    }
                }
            }
            result.onSuccess { savedNote ->
                _uiState.update { state ->
                    state.copy(
                        activeNote = savedNote,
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
                        saved
                    }
                }
            }
            result.onSuccess { savedNote ->
                _uiState.update {
                    it.copy(
                        activeNote = savedNote,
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
                }
            }.onFailure { err ->
                _uiState.update { it.copy(errorMessage = err.message ?: "Unable to sync editor.") }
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

    private fun loadVault(uri: Uri, persistSelection: Boolean) {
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
                _uiState.update {
                    it.copy(
                        isLoading = false,
                        errorMessage = error.message ?: "Unable to open vault folder.",
                    )
                }
            }
        }
    }

    private fun loadLocalDirectory(dir: File, persistSelection: Boolean) {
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
                _uiState.update {
                    it.copy(
                        isLoading = false,
                        errorMessage = error.message ?: "Unable to open vault folder.",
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
        val tree = VaultTreeBuilder.build(listing)
        val settings = session.settings()
        val themeCss = session.themeCss()
        val initialPath = defaultEntryNotePath(listing)
        val initialNote = initialPath?.let { runCatching { session.readNote(it) }.getOrNull() }
        activeSession?.close()
        activeSession = session
        return VaultLoadResult(displayInfo, listing, tree, initialNote, settings, themeCss)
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
    )

    private companion object {
        const val PREFS_NAME = "scoria_mobile_prefs"
        const val KEY_RECENT_URI = "recent_tree_uri"
        const val KEY_RECENT_LOCAL_PATH = "recent_local_path"
        const val KEY_RECENT_NAME = "recent_vault_name"
        const val KEY_APP_LANGUAGE = "app_language"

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
