package cc.scoria.mobile

import android.app.Application
import android.net.Uri
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

data class VaultUiState(
    val sessionInfo: VaultInfo? = null,
    val listing: VaultListing? = null,
    val treeNodes: List<VaultTreeNode> = emptyList(),
    val expandedFolders: Set<String> = emptySet(),
    val recentVaultName: String? = null,
    val isSafSnapshot: Boolean = false,
    val isLoading: Boolean = false,
    val errorMessage: String? = null,
    val searchQuery: String = "",
    val selectedFile: FileEntry? = null,
) {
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
    private var activeTreeUri: Uri? = null

    private val _uiState = MutableStateFlow(
        VaultUiState(
            recentVaultName = prefs.getString(KEY_RECENT_NAME, null)
                ?.takeIf { prefs.getString(KEY_RECENT_URI, null) != null },
        )
    )
    val uiState: StateFlow<VaultUiState> = _uiState.asStateFlow()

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
        _uiState.update {
            it.copy(
                sessionInfo = null,
                listing = null,
                treeNodes = emptyList(),
                expandedFolders = emptySet(),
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

    private fun loadVault(uri: Uri, persistSelection: Boolean) {
        _uiState.update { it.copy(isLoading = true, errorMessage = null) }

        viewModelScope.launch {
            val result = withContext(Dispatchers.IO) {
                runCatching {
                    val context = getApplication<Application>()
                    val resolved = SafVaultResolver.resolve(context, uri)
                    ScoriaVaultSession(resolved.rootPath).use { session ->
                        val rawInfo = session.info()
                        val displayInfo = if (resolved.isSafSnapshot && resolved.displayName.isNotBlank()) {
                            rawInfo.copy(name = resolved.displayName)
                        } else {
                            rawInfo
                        }
                        val listing = session.listFiles()
                        val tree = VaultTreeBuilder.build(listing)
                        Triple(displayInfo, listing, Pair(tree, resolved.isSafSnapshot))
                    }
                }
            }

            result.onSuccess { (info, listing, extra) ->
                activeTreeUri = uri
                if (persistSelection) {
                    prefs.edit()
                        .putString(KEY_RECENT_URI, uri.toString())
                        .putString(KEY_RECENT_NAME, info.name)
                        .apply()
                }
                _uiState.update {
                    it.copy(
                        sessionInfo = info,
                        listing = listing,
                        treeNodes = extra.first,
                        expandedFolders = emptySet(),
                        recentVaultName = info.name,
                        isSafSnapshot = extra.second,
                        isLoading = false,
                        errorMessage = null,
                    )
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

    private companion object {
        const val PREFS_NAME = "scoria_mobile_prefs"
        const val KEY_RECENT_URI = "recent_tree_uri"
        const val KEY_RECENT_NAME = "recent_vault_name"
    }
}
