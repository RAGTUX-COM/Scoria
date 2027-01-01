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

            ScoriaTheme(
                themeMode = uiState.settings?.theme ?: "system",
                accentColorHex = uiState.settings?.accentColor,
            ) {
                ScoriaAppScreen(
                    state = uiState,
                    onCreateVault = { viewModel.createInAppVault(it) },
                    onPickVault = { folderPicker.launch(null) },
                    onReopenLastVault = { viewModel.reopenLastVault() },
                    onSelectLanguage = { viewModel.setLanguage(it) },
                    onRefresh = { viewModel.refresh() },
                    onCloseVault = { viewModel.closeVault() },
                    onSelectDrawerTab = { viewModel.selectDrawerTab(it) },
                    onSearchQueryChange = { viewModel.updateSearchQuery(it) },
                    onVaultSearchQueryChange = { viewModel.runVaultSearch(it) },
                    onToggleFolder = { viewModel.toggleFolder(it) },
                    onOpenFileEntry = { viewModel.openFileEntry(it) },
                    onOpenFileInNewTab = { viewModel.openFileEntry(it, inNewTab = true) },
                    onSelectFile = { viewModel.selectFile(it) },
                    onShowFileContextMenu = { viewModel.showFileContextMenu(it) },
                    onSetPendingRenameFile = { viewModel.setPendingRenameFile(it) },
                    onRenameFile = { entry, name -> viewModel.renameFile(entry, name) },
                    onSetPendingMoveFile = { viewModel.setPendingMoveFile(it) },
                    onMoveFile = { entry, folder -> viewModel.moveFile(entry, folder) },
                    onSetPendingDeleteFile = { viewModel.setPendingDeleteFile(it) },
                    onDeleteFile = { viewModel.deleteFile(it) },
                    onSetPendingMergeSourceFile = { viewModel.setPendingMergeSourceFile(it) },
                    onMergeFile = { source, target -> viewModel.mergeFile(source, target) },
                    onDuplicateFile = { viewModel.duplicateFile(it) },
                    onToggleBookmarkPath = { viewModel.toggleBookmark(it) },
                    onReportInfoMessage = { viewModel.reportInfoMessage(it) },
                    isFileBookmarked = { viewModel.isFileBookmarked(it) },
                    obsidianUrlFor = { viewModel.obsidianUrlFor(it) },
                    fullPathFor = { viewModel.fullPathFor(it) },
                    onOpenInternalLink = { viewModel.openInternalLink(it) },
                    onOpenNoteAtPath = { viewModel.openNote(it) },
                    onOpenNoteAtPathWithHeading = { path, heading -> viewModel.openNote(path, inNewTab = false, heading = heading) },
                    onToggleActiveNoteBookmark = { viewModel.toggleBookmarkForActiveNote() },
                    onExpandFolder = { viewModel.expandFolderBranch(it) },
                    onSearchProperty = { viewModel.openPropertySearch(it) },
                    onSearchTag = { viewModel.openTagSearch(it) },
                    onSwitchTab = { viewModel.switchToTab(it) },
                    onCloseTab = { viewModel.closeTab(it) },
                    onGoBack = { viewModel.goBack() },
                    onGoForward = { viewModel.goForward() },
                    onJumpToHeading = { heading ->
                        viewModel.uiState.value.activeNote?.path?.let { path ->
                            viewModel.openNote(path, inNewTab = false, heading = heading)
                        }
                    },
                    onConsumedPendingHeading = { viewModel.consumePendingHeading() },
                    onToggleEditMode = { viewModel.toggleEditMode() },
                    onEnterEditModeFromTap = { hint -> viewModel.enterEditModeFromTap(hint) },
                    onSaveEdit = { viewModel.saveCurrentEdit() },
                    onSyncEditorInput = { text, start, end -> viewModel.syncEditorInput(text, start, end) },
                    onRunEditorAction = { actionId -> viewModel.runEditorAction(actionId) },
                    onOpenQuickSwitcher = { viewModel.openQuickSwitcher() },
                    onDismissQuickSwitcher = { viewModel.dismissQuickSwitcher() },
                    onQuickSwitchQueryChange = { viewModel.runQuickSwitch(it) },
                    onOpenCommandPalette = { viewModel.openCommandPalette() },
                    onDismissCommandPalette = { viewModel.dismissCommandPalette() },
                    onCommandQueryChange = { viewModel.runCommandSearch(it) },
                    onExecuteCommand = { cmd, openDrawer -> viewModel.executeCommand(cmd, openDrawer) },
                    onOpenInspector = { viewModel.openInspector(it) },
                    onDismissInspector = { viewModel.dismissInspector() },
                    onSelectInspectorPanel = { viewModel.selectInspectorPanel(it) },
                    onShowNewNoteDialog = { viewModel.setNewNoteDialogVisible(it) },
                    onCreateNote = { viewModel.createAndOpenNote(it) },
                    onShowNewFolderDialog = { viewModel.setNewFolderDialogVisible(it) },
                    onCreateFolder = { viewModel.createFolder(it) },
                    onSetFileSortOrder = { viewModel.setFileSortOrder(it) },
                    onToggleExpandAllFolders = { viewModel.toggleExpandAllFolders() },
                    onToggleAutoRevealActiveFile = { viewModel.toggleAutoRevealActiveFile() },
                    onShowSettings = { viewModel.setSettingsVisible(it) },
                    onPatchSettings = { viewModel.applySettingsPatch(it) },
                    onSelectDateFormat = { viewModel.setDateFormat(it) },
                    onSetUse24HourTime = { viewModel.setUse24HourTime(it) },
                    onSetNotifySlowStartup = { viewModel.setNotifySlowStartup(it) },
                    onSetNativeInterface = { viewModel.setNativeInterface(it) },
                    onSetFullScreenMode = { viewModel.setFullScreenMode(it) },
                    onSetShowEditingModeInStatusBar = { viewModel.setShowEditingModeInStatusBar(it) },
                    onSelectPullDownCommand = { id, name -> viewModel.setPullDownCommand(id, name) },
                    onTriggerPullDownCommand = { openDrawer -> viewModel.triggerPullDownCommand(openDrawer) },
                )
            }
        }
    }
}
