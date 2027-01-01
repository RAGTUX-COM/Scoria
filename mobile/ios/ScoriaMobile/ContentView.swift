import SwiftUI

struct ContentView: View {
    @ObservedObject var store: VaultStore
    @State private var showingFolderPicker = false
    @State private var showingTabsSheet = false
    @State private var newNoteTitle = ""

    var body: some View {
        Group {
            if let info = store.sessionInfo {
                VaultWorkspaceShell(
                    store: store,
                    info: info,
                    showingTabsSheet: $showingTabsSheet,
                    onPickAnotherVault: { showingFolderPicker = true }
                )
            } else {
                WelcomeVaultView(
                    store: store,
                    onOpenPicker: { showingFolderPicker = true }
                )
            }
        }
        .sheet(isPresented: $showingFolderPicker) {
            FolderPicker(
                onPick: { url in
                    showingFolderPicker = false
                    store.openPickedFolder(url)
                },
                onCancel: {
                    showingFolderPicker = false
                }
            )
            .ignoresSafeArea()
        }
        .sheet(item: $store.selectedFile) { entry in
            FileMetadataSheet(entry: entry)
        }
        .sheet(isPresented: $showingTabsSheet) {
            TabsSwitcherSheet(store: store, isPresented: $showingTabsSheet)
        }
        .sheet(isPresented: $store.showingQuickSwitcher) {
            QuickSwitcherSheet(store: store)
        }
        .sheet(isPresented: $store.showingCommandPalette) {
            CommandPaletteSheet(store: store)
        }
        .sheet(isPresented: $store.showingSettings) {
            SettingsSheetView(store: store)
        }
        .tint(store.resolvedAccentColor)
        .preferredColorScheme(store.resolvedColorScheme)
        .alert("New Note", isPresented: $store.showingNewNotePrompt) {
            TextField("Note title or path", text: $newNoteTitle)
            Button("Cancel", role: .cancel) {
                newNoteTitle = ""
            }
            Button("Create") {
                let title = newNoteTitle
                newNoteTitle = ""
                store.createAndOpenNote(rawTitle: title)
            }
        } message: {
            Text("Creates a new Markdown file in the vault.")
        }
    }
}

private struct WelcomeVaultView: View {
    @ObservedObject var store: VaultStore
    let onOpenPicker: () -> Void

    @State private var showingCreateVaultPrompt = false
    @State private var newVaultName = ""
    @State private var showingLocationScreen = false

    var body: some View {
        NavigationStack {
            VStack(spacing: 24) {
                Spacer()

                VStack(spacing: 12) {
                    Image("ScoriaMark")
                        .resizable()
                        .scaledToFit()
                        .frame(width: 72, height: 72)
                        .clipShape(RoundedRectangle(cornerRadius: 16, style: .continuous))
                        .shadow(color: Color.black.opacity(0.08), radius: 6, y: 2)

                    Text("Scoria")
                        .font(.largeTitle.weight(.bold))

                    Text("Create a vault inside Scoria or open an existing Obsidian or Scoria vault to browse, read, search, and edit notes.")
                        .font(.body)
                        .foregroundStyle(.secondary)
                        .multilineTextAlignment(.center)
                        .frame(maxWidth: 360)
                }

                VStack(spacing: 12) {
                    Button {
                        newVaultName = ""
                        showingCreateVaultPrompt = true
                    } label: {
                        Label("Create a vault", systemImage: "plus.circle.fill")
                            .frame(maxWidth: 280)
                    }
                    .buttonStyle(.borderedProminent)
                    .controlSize(.large)
                    .disabled(store.isLoading)

                    Button {
                        showingLocationScreen = true
                    } label: {
                        Label("Use my existing vault", systemImage: "folder")
                            .frame(maxWidth: 280)
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.large)
                    .disabled(store.isLoading)
                }

                if store.isLoading {
                    ProgressView("Opening vault...")
                        .padding(.top, 4)
                }

                if let errorMessage = store.errorMessage {
                    ErrorCallout(message: errorMessage)
                        .frame(maxWidth: 380)
                }

                Spacer()

                VStack(spacing: 10) {
                    Menu {
                        ForEach(AppLanguage.allCases) { language in
                            Button {
                                store.setLanguage(language)
                            } label: {
                                if store.selectedLanguage == language {
                                    Label(language.displayName, systemImage: "checkmark")
                                } else {
                                    Text(language.displayName)
                                }
                            }
                        }
                    } label: {
                        HStack(spacing: 8) {
                            Image(systemName: "globe")
                            Text("Language: \(store.selectedLanguage.displayName)")
                            Image(systemName: "chevron.up.chevron.down")
                                .font(.caption2)
                        }
                        .font(.subheadline)
                        .foregroundStyle(.primary)
                        .padding(.horizontal, 14)
                        .padding(.vertical, 8)
                        .background(.quaternary.opacity(0.45), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                    }

                    Text("scoria-mobile v\(ScoriaBridge.version)")
                        .font(.caption.monospaced())
                        .foregroundStyle(.tertiary)
                }
                .padding(.bottom, 12)
            }
            .padding(24)
            .alert("Create a vault", isPresented: $showingCreateVaultPrompt) {
                TextField("Vault name", text: $newVaultName)
                Button("Cancel", role: .cancel) {
                    newVaultName = ""
                }
                Button("Create") {
                    let name = newVaultName
                    newVaultName = ""
                    store.createInAppVault(rawName: name)
                }
            } message: {
                Text("Creates a new vault stored inside Scoria on this device.")
            }
            .navigationDestination(isPresented: $showingLocationScreen) {
                VaultLocationPickerView(
                    store: store,
                    onChooseDeviceFolder: onOpenPicker
                )
            }
        }
    }
}

private struct VaultLocationPickerView: View {
    @ObservedObject var store: VaultStore
    let onChooseDeviceFolder: () -> Void
    @State private var selectedSource: VaultLocationSource = .onThisDevice

    var body: some View {
        VStack(alignment: .leading, spacing: 20) {
            Text("Select where your existing Obsidian or Scoria vault is stored.")
                .font(.subheadline)
                .foregroundStyle(.secondary)

            VStack(spacing: 12) {
                LocationChoiceCard(
                    title: "On this device",
                    subtitle: "Choose an existing folder from Files on this device.",
                    systemImage: "folder",
                    badge: nil,
                    isSelected: selectedSource == .onThisDevice,
                    onSelect: { selectedSource = .onThisDevice }
                )

                LocationChoiceCard(
                    title: "Github Repo (WIP)",
                    subtitle: "Clone or sync a vault from a GitHub repository. Work in progress.",
                    systemImage: "chevron.left.forwardslash.chevron.right",
                    badge: "WIP",
                    isSelected: selectedSource == .githubRepo,
                    onSelect: { selectedSource = .githubRepo }
                )

                LocationChoiceCard(
                    title: "Other (WIP)",
                    subtitle: "Import or connect from another vault provider. Work in progress.",
                    systemImage: "ellipsis.circle",
                    badge: "WIP",
                    isSelected: selectedSource == .other,
                    onSelect: { selectedSource = .other }
                )
            }

            if selectedSource == .onThisDevice, let recentName = store.recentVaultName {
                Button {
                    store.reopenLastVault()
                } label: {
                    Label("Reopen \"\(recentName)\"", systemImage: "clock.arrow.circlepath")
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.bordered)
                .controlSize(.large)
                .disabled(store.isLoading)
            }

            if selectedSource != .onThisDevice {
                Text("This vault source is a work in progress and cannot be opened yet.")
                    .font(.footnote)
                    .foregroundStyle(.secondary)
            }

            if let errorMessage = store.errorMessage {
                ErrorCallout(message: errorMessage)
            }

            Spacer()

            Button(action: onChooseDeviceFolder) {
                Text("Continue")
                    .frame(maxWidth: .infinity)
            }
            .buttonStyle(.borderedProminent)
            .controlSize(.large)
            .disabled(selectedSource != .onThisDevice || store.isLoading)
        }
        .padding(24)
        .navigationTitle("Where is your vault located?")
        .navigationBarTitleDisplayMode(.inline)
    }
}

private struct LocationChoiceCard: View {
    let title: String
    let subtitle: String
    let systemImage: String
    let badge: String?
    let isSelected: Bool
    let onSelect: () -> Void

    var body: some View {
        Button(action: onSelect) {
            HStack(spacing: 14) {
                Image(systemName: isSelected ? "largecircle.fill.circle" : "circle")
                    .font(.title3)
                    .foregroundStyle(isSelected ? Color.accentColor : .secondary)

                Image(systemName: systemImage)
                    .font(.title3)
                    .foregroundStyle(Color.accentColor)
                    .frame(width: 28)

                VStack(alignment: .leading, spacing: 3) {
                    HStack(spacing: 8) {
                        Text(title)
                            .font(.headline)
                            .foregroundStyle(.primary)
                        if let badge {
                            Text(badge)
                                .font(.caption2.weight(.semibold))
                                .padding(.horizontal, 6)
                                .padding(.vertical, 2)
                                .background(.quaternary, in: Capsule())
                                .foregroundStyle(.secondary)
                        }
                    }
                    Text(subtitle)
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                        .multilineTextAlignment(.leading)
                }

                Spacer()
            }
            .padding(14)
            .background(
                RoundedRectangle(cornerRadius: 12, style: .continuous)
                    .fill(isSelected ? Color.accentColor.opacity(0.08) : Color.secondary.opacity(0.06))
            )
            .overlay(
                RoundedRectangle(cornerRadius: 12, style: .continuous)
                    .stroke(isSelected ? Color.accentColor : Color.secondary.opacity(0.25), lineWidth: isSelected ? 1.5 : 1)
            )
        }
        .buttonStyle(.plain)
    }
}

private enum SidebarDragAxis {
    case horizontal
    case vertical
}

private struct VaultWorkspaceShell: View {
    @ObservedObject var store: VaultStore
    let info: VaultInfo
    @Binding var showingTabsSheet: Bool
    let onPickAnotherVault: () -> Void

    @State private var expandedFolders: Set<String> = []
    @State private var dragTranslation: CGFloat = 0
    @State private var dragAxis: SidebarDragAxis? = nil

    var body: some View {
        GeometryReader { proxy in
            let drawerWidth = min(330, max(270, proxy.size.width * 0.82))
            let baseOffset: CGFloat = store.isDrawerOpen ? drawerWidth : (store.isRightDrawerOpen ? -drawerWidth : 0)
            let minOffset: CGFloat = (store.activeNote != nil || store.isRightDrawerOpen) ? -drawerWidth : 0
            let maxOffset: CGFloat = drawerWidth
            let activeDrag = (dragAxis == .horizontal) ? dragTranslation : 0
            let offsetX = min(maxOffset, max(minOffset, baseOffset + activeDrag))
            let progress = min(1, abs(offsetX) / drawerWidth)
            let springAnim = Animation.spring(response: 0.28, dampingFraction: 0.88)

            ZStack {
                VStack(spacing: 0) {
                    TopReaderHeader(
                        store: store,
                        info: info,
                        onToggleLeftSidebar: {
                            withAnimation(springAnim) {
                                store.isRightDrawerOpen = false
                                store.isDrawerOpen.toggle()
                            }
                        },
                        onToggleRightSidebar: {
                            withAnimation(springAnim) {
                                if store.isRightDrawerOpen {
                                    store.isRightDrawerOpen = false
                                } else {
                                    store.openRightSideView(store.inspectorPanel)
                                }
                            }
                        }
                    )

                    if let errorMessage = store.errorMessage {
                        ErrorCallout(message: errorMessage)
                            .padding(.horizontal, 12)
                            .padding(.vertical, 6)
                    }

                    ReaderBodyPane(
                        store: store,
                        info: info,
                        onOpenDrawer: {
                            withAnimation(springAnim) {
                                store.isRightDrawerOpen = false
                                store.isDrawerOpen = true
                            }
                        }
                    )

                    BottomMobileNavBar(
                        store: store,
                        onQuickSwitch: { store.openQuickSwitcher() },
                        onShowTabs: { showingTabsSheet = true },
                        onShowCommands: { store.openCommandPalette() }
                    )
                }
                .offset(x: offsetX * 0.16)

                if progress > 0.001 {
                    Color.black.opacity(0.32 * progress)
                        .ignoresSafeArea()
                        .onTapGesture {
                            withAnimation(springAnim) {
                                store.isDrawerOpen = false
                                store.isRightDrawerOpen = false
                            }
                        }
                }

                if offsetX > 0.5 || store.isDrawerOpen {
                    HStack(spacing: 0) {
                        NavigationDrawerView(
                            store: store,
                            info: info,
                            expandedFolders: $expandedFolders,
                            onPickAnotherVault: {
                                withAnimation(springAnim) {
                                    store.isDrawerOpen = false
                                }
                                onPickAnotherVault()
                            },
                            onCloseDrawer: {
                                withAnimation(springAnim) {
                                    store.isDrawerOpen = false
                                }
                            }
                        )
                        .frame(width: drawerWidth)
                        .background(Color(.systemBackground))
                        .shadow(color: .black.opacity(0.18), radius: 14, x: 4, y: 0)
                        .offset(x: offsetX - drawerWidth)

                        Spacer(minLength: 0)
                    }
                }

                if (offsetX < -0.5 || store.isRightDrawerOpen), let note = store.activeNote {
                    HStack(spacing: 0) {
                        Spacer(minLength: 0)

                        RightSideInspectorDrawer(
                            store: store,
                            note: note,
                            onClose: {
                                withAnimation(springAnim) {
                                    store.isRightDrawerOpen = false
                                }
                            }
                        )
                        .frame(width: drawerWidth)
                        .background(Color(.systemBackground))
                        .shadow(color: .black.opacity(0.18), radius: 14, x: -4, y: 0)
                        .offset(x: drawerWidth + offsetX)
                    }
                }
            }
            .simultaneousGesture(
                DragGesture(minimumDistance: 16, coordinateSpace: .local)
                    .onChanged { value in
                        if dragAxis == nil {
                            let dx = abs(value.translation.width)
                            let dy = abs(value.translation.height)
                            if dx > 16 && dx > dy * 1.25 {
                                dragAxis = .horizontal
                            } else if dy > 16 && dy >= dx {
                                dragAxis = .vertical
                            }
                        }
                        if dragAxis == .horizontal {
                            dragTranslation = value.translation.width
                        }
                    }
                    .onEnded { value in
                        defer {
                            dragAxis = nil
                        }
                        guard dragAxis == .horizontal else {
                            dragTranslation = 0
                            return
                        }
                        let currentOffset = min(maxOffset, max(minOffset, baseOffset + value.translation.width))
                        let projected = min(
                            maxOffset,
                            max(minOffset, baseOffset + value.predictedEndTranslation.width * 0.55 + value.translation.width * 0.45)
                        )
                        withAnimation(springAnim) {
                            if store.isDrawerOpen {
                                let shouldClose = currentOffset < drawerWidth * 0.68 || projected < drawerWidth * 0.55
                                store.isDrawerOpen = !shouldClose
                                store.isRightDrawerOpen = false
                            } else if store.isRightDrawerOpen {
                                let shouldClose = currentOffset > -drawerWidth * 0.68 || projected > -drawerWidth * 0.55
                                store.isRightDrawerOpen = !shouldClose
                                store.isDrawerOpen = false
                            } else if currentOffset > drawerWidth * 0.32 || projected > drawerWidth * 0.45 {
                                store.isRightDrawerOpen = false
                                store.isDrawerOpen = true
                            } else if (currentOffset < -drawerWidth * 0.32 || projected < -drawerWidth * 0.45), store.activeNote != nil {
                                store.openRightSideView(store.inspectorPanel)
                            }
                            dragTranslation = 0
                        }
                    }
            )
        }
    }
}

private struct TopReaderHeader: View {
    @ObservedObject var store: VaultStore
    let info: VaultInfo
    let onToggleLeftSidebar: () -> Void
    let onToggleRightSidebar: () -> Void

    var body: some View {
        HStack(spacing: 10) {
            Button(action: onToggleLeftSidebar) {
                Image(systemName: "sidebar.left")
                    .font(.title3)
                    .frame(width: 34, height: 34)
            }
            .accessibilityLabel("Toggle left sidebar")

            VStack(alignment: .leading, spacing: 1) {
                Text(store.activeTab?.title ?? info.name)
                    .font(.headline)
                    .lineLimit(1)
                if let note = store.activeNote {
                    let parent = (note.path as NSString).deletingLastPathComponent
                    Text(parent.isEmpty || parent == "." ? info.name : "\(info.name) / \(parent)")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                }
            }

            Spacer()

            if store.isLoading {
                ProgressView()
                    .controlSize(.small)
            }

            if store.isEditing, store.editorState?.dirty == true {
                Button {
                    store.saveCurrentEdit()
                } label: {
                    Image(systemName: "checkmark.circle.fill")
                        .font(.title3)
                        .foregroundStyle(Color.accentColor)
                        .frame(width: 34, height: 34)
                }
                .accessibilityLabel("Save note")
            }

            Button {
                store.toggleEditMode()
            } label: {
                Image(systemName: store.isEditing ? "book.pages" : "square.and.pencil")
                    .font(.title3)
                    .frame(width: 34, height: 34)
            }
            .disabled(store.activeNote == nil)
            .accessibilityLabel(store.isEditing ? "Switch to reading view" : "Edit note")

            Button(action: onToggleRightSidebar) {
                Image(systemName: "sidebar.right")
                    .font(.title3)
                    .frame(width: 34, height: 34)
            }
            .disabled(store.activeNote == nil)
            .accessibilityLabel("Toggle right sidebar")
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 8)
        .background(.bar)
        .overlay(alignment: .bottom) {
            Divider()
        }
    }
}

private struct ReaderBodyPane: View {
    @ObservedObject var store: VaultStore
    let info: VaultInfo
    let onOpenDrawer: () -> Void

    var body: some View {
        if store.isEditing, let editorState = store.editorState {
            NoteEditorView(store: store, state: editorState)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
        } else if let note = store.activeNote {
            NoteReaderWebView(
                note: note,
                info: info,
                settings: store.settings,
                themeCss: store.themeCss,
                vaultRootURL: store.activeURL,
                pendingHeading: store.pendingHeadingScroll,
                onOpenInternalLink: { linktext in
                    store.openInternalLink(linktext)
                },
                onSelectTag: { tag in
                    store.openSearchDrawer(initialQuery: "tag:\(tag)")
                },
                onConsumedPendingHeading: {
                    store.pendingHeadingScroll = nil
                }
            )
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        } else {
            VStack(spacing: 16) {
                Spacer()
                Image(systemName: "doc.text.magnifyingglass")
                    .font(.system(size: 44))
                    .foregroundStyle(.secondary)
                Text("No note open")
                    .font(.title3.weight(.semibold))
                Text("Open the vault drawer or Quick Switcher to pick or create a Markdown note.")
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
                    .multilineTextAlignment(.center)
                    .frame(maxWidth: 280)
                HStack(spacing: 12) {
                    Button("Files", action: onOpenDrawer)
                        .buttonStyle(.bordered)
                    Button("Quick Switcher") {
                        store.openQuickSwitcher()
                    }
                    .buttonStyle(.borderedProminent)
                }
                Spacer()
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }
}

private struct BottomMobileNavBar: View {
    @ObservedObject var store: VaultStore
    let onQuickSwitch: () -> Void
    let onShowTabs: () -> Void
    let onShowCommands: () -> Void

    var body: some View {
        HStack {
            Button {
                store.goBack()
            } label: {
                Image(systemName: "chevron.left")
                    .frame(width: 44, height: 36)
            }
            .disabled(!(store.activeTab?.canGoBack ?? false))
            .accessibilityLabel("Navigate back")

            Spacer()

            Button {
                store.goForward()
            } label: {
                Image(systemName: "chevron.right")
                    .frame(width: 44, height: 36)
            }
            .disabled(!(store.activeTab?.canGoForward ?? false))
            .accessibilityLabel("Navigate forward")

            Spacer()

            Button(action: onQuickSwitch) {
                Image(systemName: "magnifyingglass")
                    .frame(width: 44, height: 36)
            }
            .accessibilityLabel("Quick Switcher")

            Spacer()

            Button(action: onShowTabs) {
                ZStack {
                    RoundedRectangle(cornerRadius: 5)
                        .strokeBorder(Color.primary, lineWidth: 1.5)
                        .frame(width: 22, height: 22)
                    Text("\(max(store.tabs.count, 1))")
                        .font(.caption2.weight(.bold).monospacedDigit())
                }
                .frame(width: 44, height: 36)
            }
            .accessibilityLabel("Open tabs")

            Spacer()

            Button(action: onShowCommands) {
                Image(systemName: "command")
                    .frame(width: 44, height: 36)
            }
            .accessibilityLabel("Command Palette")
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 6)
        .background(.bar)
        .overlay(alignment: .top) {
            Divider()
        }
    }
}

private struct NavigationDrawerView: View {
    @ObservedObject var store: VaultStore
    let info: VaultInfo
    @Binding var expandedFolders: Set<String>
    let onPickAnotherVault: () -> Void
    let onCloseDrawer: () -> Void

    private var isSearchingFiles: Bool {
        !store.searchText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 10) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(info.name)
                        .font(.headline)
                        .lineLimit(1)
                    Text("\(info.noteCount) notes · \(info.fileCount) files")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
                Spacer()
                Button {
                    store.showingNewNotePrompt = true
                } label: {
                    Image(systemName: "square.and.pencil")
                        .font(.body)
                }
                .accessibilityLabel("New note")

                Button {
                    onCloseDrawer()
                    store.showingSettings = true
                } label: {
                    Image(systemName: "gearshape")
                        .font(.body)
                }
                .accessibilityLabel("Settings")

                Menu {
                    Button(action: onPickAnotherVault) {
                        Label("Open Another Vault...", systemImage: "folder.badge.plus")
                    }
                    Button {
                        store.refresh()
                    } label: {
                        Label("Refresh Vault", systemImage: "arrow.clockwise")
                    }
                    Divider()
                    Button(role: .destructive) {
                        store.closeVault()
                    } label: {
                        Label("Close Vault", systemImage: "xmark.circle")
                    }
                } label: {
                    Image(systemName: "ellipsis.circle")
                        .font(.title3)
                }
                Button(action: onCloseDrawer) {
                    Image(systemName: "xmark")
                        .font(.subheadline.weight(.semibold))
                        .foregroundStyle(.secondary)
                        .frame(width: 28, height: 28)
                }
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 12)

            Picker("Left Sidebar", selection: $store.drawerTab) {
                ForEach(DrawerTab.allCases) { tab in
                    Text(tab.rawValue).tag(tab)
                }
            }
            .pickerStyle(.segmented)
            .padding(.horizontal, 12)
            .padding(.bottom, 8)

            switch store.drawerTab {
            case .files:
                HStack(spacing: 8) {
                    Image(systemName: "magnifyingglass")
                        .foregroundStyle(.secondary)
                    TextField("Filter file names", text: $store.searchText)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                    if !store.searchText.isEmpty {
                        Button {
                            store.searchText = ""
                        } label: {
                            Image(systemName: "xmark.circle.fill")
                                .foregroundStyle(.secondary)
                        }
                    }
                }
                .padding(.horizontal, 10)
                .padding(.vertical, 8)
                .background(Color(.secondarySystemBackground), in: RoundedRectangle(cornerRadius: 10))
                .padding(.horizontal, 12)
                .padding(.bottom, 8)

                Divider()

                List {
                    if isSearchingFiles {
                        SearchResultsSections(
                            folders: store.filteredFolders,
                            files: store.filteredFiles,
                            activePath: store.activeNote?.path,
                            onSelectFile: { store.openFileEntry($0) }
                        )
                    } else if store.treeNodes.isEmpty {
                        Text("This vault has no visible folders or files.")
                            .foregroundStyle(.secondary)
                    } else {
                        ForEach(store.treeNodes) { node in
                            VaultTreeRow(
                                node: node,
                                expandedFolders: $expandedFolders,
                                activePath: store.activeNote?.path,
                                onSelectFile: { store.openFileEntry($0) }
                            )
                        }
                    }
                }
                .listStyle(.plain)
                .refreshable {
                    store.refresh()
                }

            case .search:
                DrawerSearchView(store: store)
            }
        }
    }
}

private struct TabsSwitcherSheet: View {
    @ObservedObject var store: VaultStore
    @Binding var isPresented: Bool

    var body: some View {
        NavigationStack {
            List {
                if store.tabs.isEmpty {
                    Text("No open note tabs.")
                        .foregroundStyle(.secondary)
                } else {
                    ForEach(store.tabs) { tab in
                        HStack {
                            Button {
                                store.switchToTab(tab.id)
                                isPresented = false
                            } label: {
                                HStack {
                                    Image(systemName: tab.id == store.activeTabID ? "doc.text.fill" : "doc.text")
                                        .foregroundStyle(tab.id == store.activeTabID ? Color.accentColor : .secondary)
                                    VStack(alignment: .leading, spacing: 2) {
                                        Text(tab.title)
                                            .font(.body.weight(tab.id == store.activeTabID ? .semibold : .regular))
                                            .foregroundStyle(.primary)
                                        Text(tab.currentPath)
                                            .font(.caption)
                                            .foregroundStyle(.secondary)
                                    }
                                    Spacer()
                                }
                            }
                            Button(role: .destructive) {
                                store.closeTab(tab.id)
                            } label: {
                                Image(systemName: "xmark.circle")
                                    .foregroundStyle(.secondary)
                            }
                            .buttonStyle(.borderless)
                        }
                    }
                }
            }
            .navigationTitle("Tabs (\(store.tabs.count))")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarLeading) {
                    Button {
                        isPresented = false
                        store.openQuickSwitcher()
                    } label: {
                        Label("New Tab", systemImage: "plus")
                    }
                }
                ToolbarItem(placement: .topBarTrailing) {
                    Button("Done") { isPresented = false }
                }
            }
        }
    }
}

private struct SearchResultsSections: View {
    let folders: [String]
    let files: [FileEntry]
    let activePath: String?
    let onSelectFile: (FileEntry) -> Void

    var body: some View {
        if !folders.isEmpty {
            Section("Matching Folders (\(folders.count))") {
                ForEach(folders, id: \.self) { folder in
                    Label(folder, systemImage: "folder")
                        .foregroundStyle(.primary)
                }
            }
        }

        Section("Matching Files (\(files.count))") {
            if files.isEmpty {
                Text("No matching files.")
                    .foregroundStyle(.secondary)
            } else {
                ForEach(files) { entry in
                    FileRowButton(
                        entry: entry,
                        subtitle: entry.parentFolder.isEmpty ? "/" : entry.parentFolder,
                        isSelected: entry.path == activePath
                    ) {
                        onSelectFile(entry)
                    }
                }
            }
        }
    }
}

private struct VaultTreeRow: View {
    let node: VaultTreeNode
    @Binding var expandedFolders: Set<String>
    let activePath: String?
    let onSelectFile: (FileEntry) -> Void

    var body: some View {
        switch node {
        case let .folder(folder):
            let binding = Binding<Bool>(
                get: { expandedFolders.contains(folder.path) },
                set: { isExpanded in
                    if isExpanded {
                        expandedFolders.insert(folder.path)
                    } else {
                        expandedFolders.remove(folder.path)
                    }
                }
            )
            DisclosureGroup(isExpanded: binding) {
                if folder.children.isEmpty {
                    Text("Empty folder")
                        .font(.caption)
                        .foregroundStyle(.tertiary)
                } else {
                    ForEach(folder.children) { child in
                        VaultTreeRow(
                            node: child,
                            expandedFolders: $expandedFolders,
                            activePath: activePath,
                            onSelectFile: onSelectFile
                        )
                    }
                }
            } label: {
                HStack {
                    Label(folder.name, systemImage: "folder")
                        .foregroundStyle(.primary)
                    Spacer()
                    if folder.totalFiles > 0 {
                        Text("\(folder.totalFiles)")
                            .font(.caption.monospacedDigit())
                            .foregroundStyle(.secondary)
                    }
                }
            }
        case let .file(entry):
            FileRowButton(entry: entry, subtitle: nil, isSelected: entry.path == activePath) {
                onSelectFile(entry)
            }
        }
    }
}

private struct FileRowButton: View {
    let entry: FileEntry
    let subtitle: String?
    let isSelected: Bool
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 10) {
                Image(systemName: iconName(for: entry.kind))
                    .foregroundStyle(isSelected ? Color.accentColor : .secondary)
                    .frame(width: 20)

                VStack(alignment: .leading, spacing: 2) {
                    Text(entry.name)
                        .fontWeight(isSelected ? .semibold : .regular)
                        .foregroundStyle(isSelected ? Color.accentColor : .primary)
                        .lineLimit(1)
                    if let subtitle {
                        Text(subtitle)
                            .font(.caption)
                            .foregroundStyle(.secondary)
                            .lineLimit(1)
                    }
                }

                Spacer()
            }
        }
    }

    private func iconName(for kind: String) -> String {
        switch kind {
        case "markdown":
            return "doc.text"
        case "canvas":
            return "rectangle.3.group"
        case "base":
            return "tablecells"
        case "image":
            return "photo"
        case "pdf":
            return "doc.richtext"
        case "audio":
            return "waveform"
        case "video":
            return "film"
        default:
            return "doc"
        }
    }
}

private struct FileMetadataSheet: View {
    let entry: FileEntry
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            Form {
                Section("File") {
                    LabeledContent("Name", value: entry.name)
                    LabeledContent("Path", value: entry.path)
                    LabeledContent("Type", value: entry.kind)
                    LabeledContent(
                        "Size",
                        value: ByteCountFormatter.string(fromByteCount: Int64(entry.size), countStyle: .file)
                    )
                }

                Section {
                    Label(
                        "Markdown notes open directly in the reading view. Rich previews for non-Markdown vault files follow in later incremental PRs.",
                        systemImage: "info.circle"
                    )
                    .font(.footnote)
                    .foregroundStyle(.secondary)
                }
            }
            .navigationTitle(entry.name)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Button("Done") { dismiss() }
                }
            }
        }
    }
}

private struct ErrorCallout: View {
    let message: String

    var body: some View {
        Label(message, systemImage: "exclamationmark.triangle.fill")
            .font(.footnote)
            .foregroundStyle(.red)
            .padding(12)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(.red.opacity(0.1), in: RoundedRectangle(cornerRadius: 10))
    }
}
