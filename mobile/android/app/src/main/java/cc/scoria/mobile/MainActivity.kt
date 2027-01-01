package cc.scoria.mobile

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.lifecycle.viewmodel.compose.viewModel
import cc.scoria.mobile.ui.ScoriaAppScreen
import cc.scoria.mobile.ui.ScoriaTheme

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()

        setContent {
            val viewModel: VaultViewModel = viewModel()
            val uiState by viewModel.uiState.collectAsState()
            val folderPicker = rememberLauncherForActivityResult(
                contract = ActivityResultContracts.OpenDocumentTree(),
            ) { uri ->
                if (uri != null) {
                    viewModel.openTreeUri(uri)
                }
            }

            ScoriaTheme {
                ScoriaAppScreen(
                    state = uiState,
                    onPickVault = { folderPicker.launch(null) },
                    onReopenLastVault = { viewModel.reopenLastVault() },
                    onRefresh = { viewModel.refresh() },
                    onCloseVault = { viewModel.closeVault() },
                    onSearchQueryChange = { viewModel.updateSearchQuery(it) },
                    onToggleFolder = { viewModel.toggleFolder(it) },
                    onOpenFileEntry = { viewModel.openFileEntry(it) },
                    onSelectFile = { viewModel.selectFile(it) },
                    onOpenInternalLink = { viewModel.openInternalLink(it) },
                    onOpenNoteAtPath = { viewModel.openNote(it) },
                    onSwitchTab = { viewModel.switchToTab(it) },
                    onCloseTab = { viewModel.closeTab(it) },
                    onGoBack = { viewModel.goBack() },
                    onGoForward = { viewModel.goForward() },
                    onJumpToHeading = { heading ->
                        viewModel.activeNoteOrNull()?.let { _ ->
                            viewModel.openNote(
                                viewModel.uiState.value.activeNote?.path ?: return@let,
                                inNewTab = false,
                                heading = heading,
                            )
                        }
                    },
                    onConsumedPendingHeading = { viewModel.consumePendingHeading() },
                    onToggleEditMode = { viewModel.toggleEditMode() },
                    onSaveEdit = { viewModel.saveCurrentEdit() },
                    onSyncEditorInput = { text, start, end -> viewModel.syncEditorInput(text, start, end) },
                    onRunEditorAction = { actionId -> viewModel.runEditorAction(actionId) },
                )
            }
        }
    }
}

private fun VaultViewModel.activeNoteOrNull(): NoteView? = uiState.value.activeNote
