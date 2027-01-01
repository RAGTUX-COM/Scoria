package cc.scoria.mobile

import android.app.Application
import android.net.Uri
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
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
    private var latestSyncToken: Long = 0L

    private val _uiState = MutableStateFlow(
        VaultUiState(
            recentVaultName = prefs.getString(KEY_RECENT_NAME, null)
                ?.takeIf { prefs.getString(KEY_RECENT_URI, null) != null },
        )
    )
    val uiState: StateFlow<VaultUiState> = _uiState.asStateFlow()

    override fun onCleared() {
        super.onCleared()
        activeSession?.close()
        activeSession = null
    }

    fun openTreeUri(uri: Uri) {
        loadVault(uri, persistSelection = true)
    }

    fun reopenLastVault() {
        val raw = prefs.getString(KEY_RECENT_URI, null)
        if (raw == null) {
            _uiState.update { it.copy(errorMessage = "No saved vault folder found.") }
            return
        }
        loadVault(Uri.parse(raw), persistSelection = true)
    }

    fun refresh() {
        val current = activeTreeUri ?: return
        loadVault(current, persistSelection = false)
    }

    fun closeVault() {
        activeTreeUri = null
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
                selectedFile = null,
            )
        }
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
            _uiState.update { it.copy(tabs = emptyList(), activeTabId = null, activeNote = null) }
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
                        activeSession?.readNote(path) ?: error("No vault is currently open.")
                    }
                }
            }
            result.onSuccess { note ->
                _uiState.update { it.copy(activeNote = note, errorMessage = null) }
            }.onFailure { err ->
                _uiState.update { it.copy(errorMessage = err.message ?: "Unable to open note.") }
            }
        }
    }

    private fun loadVault(uri: Uri, persistSelection: Boolean) {
        val switchingUri = activeTreeUri != uri
        _uiState.update { it.copy(isLoading = true, errorMessage = null) }

        viewModelScope.launch {
            val result = withContext(Dispatchers.IO) {
                sessionMutex.withLock {
                    runCatching {
                        val context = getApplication<Application>()
                        val resolved = SafVaultResolver.resolve(context, uri)
                        val session = ScoriaVaultSession(resolved.rootPath)
                        val rawInfo = session.info()
                        val displayInfo = if (resolved.isSafSnapshot && resolved.displayName.isNotBlank()) {
                            rawInfo.copy(name = resolved.displayName)
                        } else {
                            rawInfo
                        }
                        val listing = session.listFiles()
                        val tree = VaultTreeBuilder.build(listing)
                        val initialPath = defaultEntryNotePath(listing)
                        val initialNote = initialPath?.let { runCatching { session.readNote(it) }.getOrNull() }
                        activeSession?.close()
                        activeSession = session
                        VaultLoadResult(displayInfo, listing, tree, resolved, initialNote)
                    }
                }
            }

            result.onSuccess { loaded ->
                activeTreeUri = uri
                if (persistSelection) {
                    prefs.edit()
                        .putString(KEY_RECENT_URI, uri.toString())
                        .putString(KEY_RECENT_NAME, loaded.info.name)
                        .apply()
                }
                _uiState.update { current ->
                    val currentActivePath = current.activeNote?.path
                    if (switchingUri || current.tabs.isEmpty()) {
                        val initialTab = loaded.initialNote?.let { NoteTab(history = listOf(it.path)) }
                        current.copy(
                            sessionInfo = loaded.info,
                            listing = loaded.listing,
                            treeNodes = loaded.tree,
                            expandedFolders = emptySet(),
                            tabs = initialTab?.let { listOf(it) } ?: emptyList(),
                            activeTabId = initialTab?.id,
                            activeNote = loaded.initialNote,
                            activeRootPath = loaded.resolved.rootPath,
                            recentVaultName = loaded.info.name,
                            isSafSnapshot = loaded.resolved.isSafSnapshot,
                            isLoading = false,
                            errorMessage = null,
                        )
                    } else {
                        current.copy(
                            sessionInfo = loaded.info,
                            listing = loaded.listing,
                            treeNodes = loaded.tree,
                            activeRootPath = loaded.resolved.rootPath,
                            recentVaultName = loaded.info.name,
                            isSafSnapshot = loaded.resolved.isSafSnapshot,
                            isLoading = false,
                            errorMessage = null,
                        ).also {
                            if (currentActivePath != null) {
                                loadNoteIntoActiveView(currentActivePath)
                            }
                        }
                    }
                }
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

    private data class VaultLoadResult(
        val info: VaultInfo,
        val listing: VaultListing,
        val tree: List<VaultTreeNode>,
        val resolved: ResolvedVaultLocation,
        val initialNote: NoteView?,
    )

    private companion object {
        const val PREFS_NAME = "scoria_mobile_prefs"
        const val KEY_RECENT_URI = "recent_tree_uri"
        const val KEY_RECENT_NAME = "recent_vault_name"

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
