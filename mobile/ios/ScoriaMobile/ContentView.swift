import SwiftUI
import UIKit

struct ContentView: View {
    @ObservedObject var store: VaultStore
    @State private var showingFolderPicker = false
    @State private var showingTabsSheet = false
    @State private var newNoteTitle = ""
    @State private var newFolderPath = ""
    @State private var renameFileText = ""

    var body: some View {
        Group {
            if let info = store.sessionInfo {
                VaultWorkspaceShell(
                    store: store,
                    info: info,
                    showingTabsSheet: $showingTabsSheet,
                    onPickAnotherVault: { showingFolderPicker = true }
                )
                .tint(Color.primary)
            } else {
                WelcomeVaultView(
                    store: store,
                    onOpenPicker: { showingFolderPicker = true }
                )
                .tint(store.resolvedAccentColor)
            }
        }
        .background {
            Color.clear.sheet(isPresented: $showingFolderPicker) {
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
                .preferredColorScheme(store.resolvedColorScheme)
            }
        }
        .background {
            Color.clear.sheet(item: $store.selectedFile) { entry in
                FileMetadataSheet(entry: entry)
                    .tint(store.resolvedAccentColor)
                    .modifier(SheetThemeModifier(scheme: store.resolvedColorScheme))
            }
        }
        .background {
            Color.clear.sheet(isPresented: $showingTabsSheet) {
                TabsSwitcherSheet(store: store, isPresented: $showingTabsSheet)
                    .tint(store.resolvedAccentColor)
                    .modifier(SheetThemeModifier(scheme: store.resolvedColorScheme))
            }
        }
        .background {
            Color.clear.sheet(isPresented: $store.showingQuickSwitcher) {
                QuickSwitcherSheet(store: store)
                    .tint(store.resolvedAccentColor)
                    .modifier(SheetThemeModifier(scheme: store.resolvedColorScheme))
            }
        }
        .background {
            Color.clear.sheet(isPresented: $store.showingSettings) {
                SettingsSheetView(store: store)
                    .tint(store.resolvedAccentColor)
                    .modifier(SheetThemeModifier(scheme: store.resolvedColorScheme))
            }
        }
        .background {
            Color.clear.sheet(item: $store.pendingMoveFile) { entry in
                MoveFileSheet(store: store, entry: entry)
                    .tint(store.resolvedAccentColor)
                    .modifier(SheetThemeModifier(scheme: store.resolvedColorScheme))
            }
        }
        .background {
            Color.clear.sheet(item: $store.pendingMergeSourceFile) { entry in
                MergeNoteSheet(store: store, sourceEntry: entry)
                    .tint(store.resolvedAccentColor)
                    .modifier(SheetThemeModifier(scheme: store.resolvedColorScheme))
            }
        }
        .background {
            Color.clear.sheet(item: $store.pendingShareFile) { entry in
                let shareItem: Any = store.diskURL(for: entry) ?? entry.path
                ShareActivitySheet(activityItems: [shareItem])
                    .modifier(SheetThemeModifier(scheme: store.resolvedColorScheme))
            }
        }
        .preferredColorScheme(store.resolvedColorScheme)
        .onAppear {
            syncWindowInterfaceStyle(store.resolvedColorScheme)
        }
        .onChange(of: store.resolvedColorScheme) { nextScheme in
            syncWindowInterfaceStyle(nextScheme)
        }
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
        .alert("New Folder", isPresented: $store.showingNewFolderPrompt) {
            TextField("Folder name or path", text: $newFolderPath)
            Button("Cancel", role: .cancel) {
                newFolderPath = ""
            }
            Button("Create") {
                let path = newFolderPath
                newFolderPath = ""
                store.createFolder(rawPath: path)
            }
        } message: {
            Text("Creates a new folder in the vault.")
        }
        .onChange(of: store.pendingRenameFile?.id) { _ in
            if let entry = store.pendingRenameFile {
                renameFileText = entry.kind == "markdown"
                    ? MarkdownDocumentHTML.displayTitle(for: entry.path)
                    : entry.name
            }
        }
        .alert(
            "Rename File",
            isPresented: Binding(
                get: { store.pendingRenameFile != nil },
                set: { if !$0 { store.pendingRenameFile = nil } }
            ),
            presenting: store.pendingRenameFile
        ) { entry in
            TextField("New name", text: $renameFileText)
            Button("Cancel", role: .cancel) {
                store.pendingRenameFile = nil
            }
            Button("Rename") {
                let nextName = renameFileText
                store.pendingRenameFile = nil
                store.renameFile(entry, newName: nextName)
            }
        } message: { entry in
            Text("Rename \"\(entry.name)\" inside the vault.")
        }
        .alert(
            "Delete File?",
            isPresented: Binding(
                get: { store.pendingDeleteFile != nil },
                set: { if !$0 { store.pendingDeleteFile = nil } }
            ),
            presenting: store.pendingDeleteFile
        ) { entry in
            Button("Cancel", role: .cancel) {
                store.pendingDeleteFile = nil
            }
            Button("Delete", role: .destructive) {
                store.pendingDeleteFile = nil
                store.deleteFile(entry)
            }
        } message: { entry in
            Text("Are you sure you want to delete \"\(entry.name)\"?")
        }
    }

    private func syncWindowInterfaceStyle(_ scheme: ColorScheme?) {
        let style: UIUserInterfaceStyle
        switch scheme {
        case .dark:
            style = .dark
        case .light:
            style = .light
        case .none:
            style = .unspecified
        @unknown default:
            style = .unspecified
        }
        for scene in UIApplication.shared.connectedScenes.compactMap({ $0 as? UIWindowScene }) {
            for window in scene.windows {
                window.overrideUserInterfaceStyle = style
            }
        }
    }
}

private struct SheetThemeModifier: ViewModifier {
    let scheme: ColorScheme?

    func body(content: Content) -> some View {
        if #available(iOS 16.4, *) {
            content
                .preferredColorScheme(scheme)
                .presentationBackground(Color(.systemBackground))
                .background(SheetStyleSyncView(scheme: scheme))
        } else {
            content
                .preferredColorScheme(scheme)
                .background(SheetStyleSyncView(scheme: scheme))
        }
    }
}

private struct SheetStyleSyncView: UIViewRepresentable {
    let scheme: ColorScheme?

    func makeUIView(context: Context) -> UIView {
        let view = UIView(frame: .zero)
        view.isHidden = true
        view.isUserInteractionEnabled = false
        applyStyle(on: view)
        return view
    }

    func updateUIView(_ uiView: UIView, context: Context) {
        applyStyle(on: uiView)
    }

    private func applyStyle(on view: UIView) {
        let style: UIUserInterfaceStyle
        switch scheme {
        case .dark:
            style = .dark
        case .light:
            style = .light
        case .none:
            style = .unspecified
        @unknown default:
            style = .unspecified
        }
        DispatchQueue.main.async {
            view.window?.overrideUserInterfaceStyle = style
            var current: UIView? = view
            while let superview = current?.superview {
                superview.overrideUserInterfaceStyle = style
                current = superview
            }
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

private struct VaultWorkspaceShell: View {
    @ObservedObject var store: VaultStore
    let info: VaultInfo
    @Binding var showingTabsSheet: Bool
    let onPickAnotherVault: () -> Void

    @State private var expandedFolders: Set<String> = []
    @State private var dragTranslation: CGFloat = 0
    @State private var isDraggingSidebar = false
    @State private var pullDownTranslation: CGFloat = 0
    @State private var didTriggerPullDown = false
    @State private var contextMenuAnchorRect: CGRect = .zero

    private var canPullDownCommandPalette: Bool {
        canSwipeSidebars && !store.isDrawerOpen && !store.isRightDrawerOpen
    }

    private var canSwipeSidebars: Bool {
        !showingTabsSheet
            && !store.showingQuickSwitcher
            && !store.showingCommandPalette
            && !store.showingSettings
            && !store.showingNewNotePrompt
            && !store.showingNewFolderPrompt
            && store.contextMenuFile == nil
            && store.pendingRenameFile == nil
            && store.pendingMoveFile == nil
            && store.pendingDeleteFile == nil
            && store.pendingMergeSourceFile == nil
            && store.pendingShareFile == nil
            && store.selectedFile == nil
    }

    private func dismissKeyboard() {
        UIApplication.shared.sendAction(#selector(UIResponder.resignFirstResponder), to: nil, from: nil, for: nil)
    }

    private func revealActiveFileIfNeeded() {
        guard store.autoRevealActiveFile, let path = store.activeNote?.path else { return }
        expandedFolders.formUnion(VaultStore.ancestorFolderPaths(for: path))
    }

    var body: some View {
        GeometryReader { proxy in
            let drawerWidth = min(340, max(280, proxy.size.width * 0.84))
            let baseOffset: CGFloat = store.isDrawerOpen ? drawerWidth : (store.isRightDrawerOpen ? -drawerWidth : 0)
            let minOffset: CGFloat = -drawerWidth
            let maxOffset: CGFloat = drawerWidth
            let offsetX = min(maxOffset, max(minOffset, baseOffset + (isDraggingSidebar ? dragTranslation : 0)))
            let progress = min(1, abs(offsetX) / drawerWidth)
            let leftProgress = min(1, max(0, offsetX / drawerWidth))
            let rightProgress = min(1, max(0, -offsetX / drawerWidth))
            let springAnim = Animation.spring(response: 0.24, dampingFraction: 0.92)

            ZStack {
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
                        },
                        onLongPressFile: { entry, anchorRect in
                            UIImpactFeedbackGenerator(style: .medium).impactOccurred()
                            contextMenuAnchorRect = anchorRect
                            withAnimation(.spring(response: 0.20, dampingFraction: 0.88)) {
                                store.contextMenuFile = entry
                            }
                        }
                    )
                    .frame(width: drawerWidth)
                    .background(
                        Color(.secondarySystemBackground)
                            .ignoresSafeArea()
                    )
                    .offset(x: min(0, max(-drawerWidth, offsetX - drawerWidth)))
                    .allowsHitTesting(leftProgress > 0.02)
                    .accessibilityHidden(!store.isDrawerOpen)

                    Spacer(minLength: 0)
                }

                HStack(spacing: 0) {
                    Spacer(minLength: 0)

                    RightSideInspectorDrawer(
                        store: store,
                        note: store.activeNote,
                        onClose: {
                            withAnimation(springAnim) {
                                store.isRightDrawerOpen = false
                            }
                        }
                    )
                    .frame(width: drawerWidth)
                    .background(
                        Color(.secondarySystemBackground)
                            .ignoresSafeArea()
                    )
                    .offset(x: max(0, min(drawerWidth, drawerWidth + offsetX)))
                    .allowsHitTesting(rightProgress > 0.02)
                    .accessibilityHidden(!store.isRightDrawerOpen)
                }

                ZStack {
                    ReaderBodyPane(
                        store: store,
                        info: info,
                        safeAreaInsets: proxy.safeAreaInsets,
                        onOpenDrawer: {
                            withAnimation(springAnim) {
                                store.isRightDrawerOpen = false
                                store.isDrawerOpen = true
                            }
                        }
                    )
                    .ignoresSafeArea(.container, edges: store.isEditing ? [] : .all)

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
                            },
                            onShowCommands: { store.openCommandPalette() }
                        )

                        if let errorMessage = store.errorMessage {
                            ErrorCallout(message: errorMessage)
                                .padding(.horizontal, 16)
                                .padding(.top, 8)
                        }

                        Spacer(minLength: 0)

                        if !store.isEditing && !store.showingCommandPalette {
                            BottomMobileNavBar(
                                store: store,
                                onQuickSwitch: { store.openQuickSwitcher() },
                                onShowTabs: { showingTabsSheet = true },
                                onCreateNote: { store.showingNewNotePrompt = true }
                            )
                        }
                    }

                    if pullDownTranslation > 6 && !store.showingCommandPalette {
                        let pullProgress = min(1, pullDownTranslation / 64)
                        VStack {
                            Image(systemName: pullProgress >= 0.85 ? "command" : "chevron.down")
                                .font(.system(size: 13, weight: .semibold))
                                .foregroundStyle(.primary)
                                .frame(width: 34, height: 34)
                                .background(Color(.secondarySystemBackground).opacity(0.95), in: Circle())
                                .overlay(Circle().stroke(Color.primary.opacity(0.14), lineWidth: 0.75))
                                .scaleEffect(0.75 + 0.25 * pullProgress)
                                .opacity(pullProgress)
                                .padding(.top, 12 + min(26, pullDownTranslation * 0.36))
                            Spacer()
                        }
                        .allowsHitTesting(false)
                    }

                    if store.showingCommandPalette {
                        Color.black.opacity(0.45)
                            .ignoresSafeArea()
                            .onTapGesture {
                                dismissKeyboard()
                                withAnimation(.easeOut(duration: 0.16)) {
                                    store.showingCommandPalette = false
                                }
                            }

                        CommandPaletteOverlay(store: store)
                            .padding(.top, 58)
                            .transition(.opacity.combined(with: .move(edge: .top)))
                    }
                }
                .background(Color(.systemBackground).ignoresSafeArea())
                .overlay {
                    if store.isDrawerOpen || store.isRightDrawerOpen {
                        Color.black.opacity(0.001)
                            .ignoresSafeArea()
                            .onTapGesture {
                                withAnimation(springAnim) {
                                    store.isDrawerOpen = false
                                    store.isRightDrawerOpen = false
                                }
                            }
                    }
                }
                .clipShape(
                    UnclippedWhenZeroRoundedRect(
                        cornerRadius: progress > 0.005 ? 36 * progress : 0
                    )
                )
                .shadow(
                    color: .black.opacity(progress > 0.005 ? 0.25 * progress : 0),
                    radius: 16,
                    x: 0,
                    y: 0
                )
                .offset(x: offsetX)
            }
            .background(
                (progress > 0.005 ? Color(.secondarySystemBackground) : Color(.systemBackground))
                    .ignoresSafeArea()
            )
            .background(
                SidebarPanBridge(
                    isEnabled: canSwipeSidebars,
                    canPullDown: canPullDownCommandPalette,
                    onChanged: { dx in
                        var tx = Transaction(animation: nil)
                        tx.disablesAnimations = true
                        withTransaction(tx) {
                            isDraggingSidebar = true
                            dragTranslation = dx
                        }
                    },
                    onEnded: { dx, vx in
                        let currentOffset = min(maxOffset, max(minOffset, baseOffset + dx))
                        let projected = min(maxOffset, max(minOffset, currentOffset + vx * 0.18))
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
                                dismissKeyboard()
                            } else if currentOffset < -drawerWidth * 0.32 || projected < -drawerWidth * 0.45 {
                                store.openRightSideView(store.inspectorPanel)
                                dismissKeyboard()
                            }
                            isDraggingSidebar = false
                            dragTranslation = 0
                        }
                    },
                    onPullDownChanged: { dy in
                        let clamped = max(0, dy)
                        if !didTriggerPullDown && clamped >= 72 {
                            didTriggerPullDown = true
                            UIImpactFeedbackGenerator(style: .medium).impactOccurred()
                            withAnimation(.spring(response: 0.24, dampingFraction: 0.90)) {
                                pullDownTranslation = 0
                                store.triggerPullDownCommand()
                            }
                        } else if !didTriggerPullDown {
                            pullDownTranslation = clamped
                        }
                    },
                    onPullDownEnded: { dy, vy in
                        if !didTriggerPullDown && (dy >= 46 || (dy >= 24 && vy >= 350)) {
                            UIImpactFeedbackGenerator(style: .medium).impactOccurred()
                            withAnimation(.spring(response: 0.24, dampingFraction: 0.90)) {
                                store.triggerPullDownCommand()
                            }
                        }
                        didTriggerPullDown = false
                        withAnimation(.spring(response: 0.22, dampingFraction: 0.90)) {
                            pullDownTranslation = 0
                        }
                    }
                )
            )
            .coordinateSpace(name: "WorkspaceShell")
            .onChange(of: store.activeNote?.path) { _ in
                revealActiveFileIfNeeded()
            }
            .onChange(of: store.autoRevealActiveFile) { _ in
                revealActiveFileIfNeeded()
            }
            .overlay {
                if let menuEntry = store.contextMenuFile {
                    FileHoldMenuOverlay(
                        store: store,
                        entry: menuEntry,
                        anchorRect: contextMenuAnchorRect,
                        containerSize: proxy.size
                    ) {
                        withAnimation(.easeOut(duration: 0.14)) {
                            store.contextMenuFile = nil
                        }
                    }
                }
            }
        }
    }
}

private struct UnclippedWhenZeroRoundedRect: Shape {
    var cornerRadius: CGFloat

    var animatableData: CGFloat {
        get { cornerRadius }
        set { cornerRadius = newValue }
    }

    func path(in rect: CGRect) -> Path {
        if cornerRadius <= 0.01 {
            return Path(rect.insetBy(dx: -8, dy: -240))
        }
        return RoundedRectangle(cornerRadius: cornerRadius, style: .continuous).path(in: rect)
    }
}

/// Installs 1-finger `UIPanGestureRecognizer`s on the hosting view controller's
/// root view for horizontal sidebar swipes and pull-down Command Palette activation
/// over `WKWebView` and `UITextView`.
private struct SidebarPanBridge: UIViewRepresentable {
    let isEnabled: Bool
    let canPullDown: Bool
    let onChanged: (CGFloat) -> Void
    let onEnded: (CGFloat, CGFloat) -> Void
    let onPullDownChanged: (CGFloat) -> Void
    let onPullDownEnded: (CGFloat, CGFloat) -> Void

    func makeCoordinator() -> Coordinator {
        Coordinator(
            isEnabled: isEnabled,
            canPullDown: canPullDown,
            onChanged: onChanged,
            onEnded: onEnded,
            onPullDownChanged: onPullDownChanged,
            onPullDownEnded: onPullDownEnded
        )
    }

    func makeUIView(context: Context) -> UIView {
        let view = UIView(frame: .zero)
        view.isUserInteractionEnabled = false
        view.backgroundColor = .clear
        DispatchQueue.main.async {
            context.coordinator.attachIfNeeded(from: view)
        }
        return view
    }

    func updateUIView(_ uiView: UIView, context: Context) {
        context.coordinator.isEnabled = isEnabled
        context.coordinator.canPullDown = canPullDown
        context.coordinator.onChanged = onChanged
        context.coordinator.onEnded = onEnded
        context.coordinator.onPullDownChanged = onPullDownChanged
        context.coordinator.onPullDownEnded = onPullDownEnded
        DispatchQueue.main.async {
            context.coordinator.attachIfNeeded(from: uiView)
        }
    }

    static func dismantleUIView(_ uiView: UIView, coordinator: Coordinator) {
        coordinator.detach()
    }

    final class Coordinator: NSObject, UIGestureRecognizerDelegate {
        var isEnabled: Bool
        var canPullDown: Bool
        var onChanged: (CGFloat) -> Void
        var onEnded: (CGFloat, CGFloat) -> Void
        var onPullDownChanged: (CGFloat) -> Void
        var onPullDownEnded: (CGFloat, CGFloat) -> Void

        private weak var attachedView: UIView?
        private var panRecognizer: UIPanGestureRecognizer?
        private var pullDownRecognizer: UIPanGestureRecognizer?

        init(
            isEnabled: Bool,
            canPullDown: Bool,
            onChanged: @escaping (CGFloat) -> Void,
            onEnded: @escaping (CGFloat, CGFloat) -> Void,
            onPullDownChanged: @escaping (CGFloat) -> Void,
            onPullDownEnded: @escaping (CGFloat, CGFloat) -> Void
        ) {
            self.isEnabled = isEnabled
            self.canPullDown = canPullDown
            self.onChanged = onChanged
            self.onEnded = onEnded
            self.onPullDownChanged = onPullDownChanged
            self.onPullDownEnded = onPullDownEnded
        }

        func attachIfNeeded(from anchorView: UIView) {
            guard anchorView.window != nil else { return }
            var root: UIView = anchorView
            while let parent = root.superview, !(parent is UIWindow) {
                root = parent
            }
            if attachedView === root, panRecognizer != nil, pullDownRecognizer != nil {
                return
            }
            detach()
            let pan = UIPanGestureRecognizer(target: self, action: #selector(handlePan(_:)))
            pan.minimumNumberOfTouches = 1
            pan.maximumNumberOfTouches = 1
            pan.cancelsTouchesInView = true
            pan.delegate = self
            root.addGestureRecognizer(pan)

            let pullDown = UIPanGestureRecognizer(target: self, action: #selector(handlePullDown(_:)))
            pullDown.minimumNumberOfTouches = 1
            pullDown.maximumNumberOfTouches = 1
            pullDown.cancelsTouchesInView = true
            pullDown.delegate = self
            root.addGestureRecognizer(pullDown)

            attachedView = root
            panRecognizer = pan
            pullDownRecognizer = pullDown
        }

        func detach() {
            if let attachedView, let panRecognizer {
                attachedView.removeGestureRecognizer(panRecognizer)
            }
            if let attachedView, let pullDownRecognizer {
                attachedView.removeGestureRecognizer(pullDownRecognizer)
            }
            attachedView = nil
            panRecognizer = nil
            pullDownRecognizer = nil
        }

        @objc private func handlePan(_ pan: UIPanGestureRecognizer) {
            guard let host = pan.view else { return }
            let dx = pan.translation(in: host).x
            switch pan.state {
            case .began, .changed:
                onChanged(dx)
            case .ended, .cancelled, .failed:
                let vx = pan.velocity(in: host).x
                onEnded(dx, vx)
            default:
                break
            }
        }

        @objc private func handlePullDown(_ pan: UIPanGestureRecognizer) {
            guard let host = pan.view else { return }
            let dy = pan.translation(in: host).y
            switch pan.state {
            case .began, .changed:
                onPullDownChanged(dy)
            case .ended, .cancelled, .failed:
                let vy = pan.velocity(in: host).y
                onPullDownEnded(dy, vy)
            default:
                break
            }
        }

        func gestureRecognizerShouldBegin(_ gestureRecognizer: UIGestureRecognizer) -> Bool {
            guard let pan = gestureRecognizer as? UIPanGestureRecognizer,
                  let host = pan.view,
                  pan.numberOfTouches == 1 else {
                return false
            }
            let velocity = pan.velocity(in: host)
            if gestureRecognizer === pullDownRecognizer {
                guard canPullDown,
                      velocity.y > 15,
                      abs(velocity.y) > abs(velocity.x) * 1.25 else {
                    return false
                }
                return !shouldYieldToVerticalScrollView(at: pan.location(in: host), in: host)
            }
            guard isEnabled,
                  abs(velocity.x) > abs(velocity.y) * 1.25,
                  abs(velocity.x) > 15 else {
                return false
            }
            return !shouldYieldToHorizontalScrollView(at: pan.location(in: host), velocity: velocity, in: host)
        }

        func gestureRecognizer(
            _ gestureRecognizer: UIGestureRecognizer,
            shouldBeRequiredToFailBy otherGestureRecognizer: UIGestureRecognizer
        ) -> Bool {
            guard let host = gestureRecognizer.view,
                  let otherView = otherGestureRecognizer.view,
                  otherView.isDescendant(of: host),
                  let scrollView = otherView as? UIScrollView,
                  otherGestureRecognizer is UIPanGestureRecognizer else {
                return false
            }
            if gestureRecognizer === pullDownRecognizer {
                guard canPullDown else { return false }
                return scrollView.contentOffset.y <= -scrollView.adjustedContentInset.top + 4
            }
            guard isEnabled else { return false }
            if !(scrollView is UITextView),
               scrollView.isScrollEnabled,
               scrollView.contentSize.width > scrollView.bounds.width + 8 {
                let isWKScrollView = NSStringFromClass(type(of: scrollView)).contains("WKScrollView")
                if !isWKScrollView {
                    return false
                }
            }
            return true
        }

        func gestureRecognizer(
            _ gestureRecognizer: UIGestureRecognizer,
            shouldRecognizeSimultaneouslyWith otherGestureRecognizer: UIGestureRecognizer
        ) -> Bool {
            false
        }

        private func shouldYieldToHorizontalScrollView(
            at point: CGPoint,
            velocity: CGPoint,
            in root: UIView
        ) -> Bool {
            var current = root.hitTest(point, with: nil)
            while let view = current, view !== root {
                if let sv = view as? UIScrollView,
                   !(sv is UITextView),
                   sv.isScrollEnabled,
                   sv.contentSize.width > sv.bounds.width + 8 {
                    let isWKScrollView = NSStringFromClass(type(of: sv)).contains("WKScrollView")
                    if !isWKScrollView {
                        return true
                    }
                    let maxOffsetX = sv.contentSize.width - sv.bounds.width
                    if (velocity.x > 0 && sv.contentOffset.x > 1)
                        || (velocity.x < 0 && sv.contentOffset.x < maxOffsetX - 1) {
                        return true
                    }
                }
                current = view.superview
            }
            return false
        }

        private func shouldYieldToVerticalScrollView(
            at point: CGPoint,
            in root: UIView
        ) -> Bool {
            if point.y <= root.safeAreaInsets.top + 60 {
                return false
            }
            var current = root.hitTest(point, with: nil)
            while let view = current, view !== root {
                if let sv = view as? UIScrollView,
                   sv.isScrollEnabled,
                   sv.contentOffset.y > -sv.adjustedContentInset.top + 4 {
                    return true
                }
                current = view.superview
            }
            return false
        }
    }
}

private struct TopReaderHeader: View {
    @ObservedObject var store: VaultStore
    let info: VaultInfo
    let onToggleLeftSidebar: () -> Void
    let onToggleRightSidebar: () -> Void
    let onShowCommands: () -> Void

    var body: some View {
        HStack(spacing: 10) {
            Button(action: onToggleLeftSidebar) {
                Image(systemName: "sidebar.left")
                    .font(.system(size: 16, weight: .medium))
                    .foregroundStyle(.primary)
                    .frame(width: 40, height: 40)
                    .background(Color(.secondarySystemBackground).opacity(0.92), in: Circle())
                    .overlay(Circle().stroke(Color.primary.opacity(0.10), lineWidth: 0.75))
            }
            .accessibilityLabel("Toggle left sidebar")

            Spacer()

            if store.isLoading {
                ProgressView()
                    .controlSize(.small)
                    .padding(.trailing, 4)
            }

            HStack(spacing: 2) {
                Menu {
                    if store.activeNote != nil {
                        Button {
                            store.toggleEditMode()
                        } label: {
                            Label(
                                store.isEditing ? "Switch to reading view" : "Edit note",
                                systemImage: store.isEditing ? "book.pages" : "square.and.pencil"
                            )
                        }
                    }
                    if store.isEditing, store.editorState?.dirty == true {
                        Button {
                            store.saveCurrentEdit()
                        } label: {
                            Label("Save note", systemImage: "checkmark.circle")
                        }
                    }
                    Button {
                        store.goBack()
                    } label: {
                        Label("Navigate back", systemImage: "chevron.left")
                    }
                    .disabled(!(store.activeTab?.canGoBack ?? false))
                    Button {
                        store.goForward()
                    } label: {
                        Label("Navigate forward", systemImage: "chevron.right")
                    }
                    .disabled(!(store.activeTab?.canGoForward ?? false))
                    Divider()
                    Button(action: onShowCommands) {
                        Label("Command palette", systemImage: "command")
                    }
                    Button {
                        store.showingNewNotePrompt = true
                    } label: {
                        Label("New note", systemImage: "plus")
                    }
                } label: {
                    Image(systemName: "ellipsis")
                        .font(.system(size: 15, weight: .semibold))
                        .foregroundStyle(.primary)
                        .frame(width: 38, height: 38)
                }
                .accessibilityLabel("Note options")

                Button(action: onToggleRightSidebar) {
                    Image(systemName: "sidebar.right")
                        .font(.system(size: 16, weight: .medium))
                        .foregroundStyle(.primary)
                        .frame(width: 38, height: 38)
                }
                .accessibilityLabel("Toggle right sidebar")
            }
            .padding(.horizontal, 6)
            .frame(height: 40)
            .background(Color(.secondarySystemBackground).opacity(0.92), in: Capsule())
            .overlay(Capsule().stroke(Color.primary.opacity(0.10), lineWidth: 0.75))
        }
        .padding(.horizontal, 16)
        .padding(.top, 8)
    }
}

private struct ReaderBodyPane: View {
    @ObservedObject var store: VaultStore
    let info: VaultInfo
    let safeAreaInsets: EdgeInsets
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
                topSafeInset: safeAreaInsets.top,
                bottomSafeInset: safeAreaInsets.bottom,
                onOpenInternalLink: { linktext in
                    store.openInternalLink(linktext)
                },
                onSelectTag: { tag in
                    store.openSearchDrawer(initialQuery: "tag:\(tag)")
                },
                onConsumedPendingHeading: {
                    store.pendingHeadingScroll = nil
                },
                onTapToEdit: { hint in
                    store.enterEditMode(focusHint: hint, placeCaretAtEnd: true)
                }
            )
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .ignoresSafeArea()
        } else {
            VStack(spacing: 16) {
                Spacer()
                Image(systemName: "doc.text.magnifyingglass")
                    .font(.system(size: 44))
                    .foregroundStyle(.secondary)
                Text("No note open")
                    .font(.title3.weight(.semibold))
                Text("Tap + to create a note, or open the sidebar to browse files.")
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
    let onCreateNote: () -> Void

    var body: some View {
        HStack {
            HStack(spacing: 4) {
                Button(action: onShowTabs) {
                    Image(systemName: "square.on.square")
                        .font(.system(size: 16, weight: .medium))
                        .foregroundStyle(.primary)
                        .frame(width: 42, height: 38)
                }
                .accessibilityLabel("Open tabs (\(max(store.tabs.count, 1)))")

                Button(action: onQuickSwitch) {
                    Image(systemName: "magnifyingglass")
                        .font(.system(size: 16, weight: .medium))
                        .foregroundStyle(.primary)
                        .frame(width: 42, height: 38)
                }
                .accessibilityLabel("Quick Switcher")
            }
            .padding(.horizontal, 8)
            .frame(height: 44)
            .background(Color(.secondarySystemBackground).opacity(0.92), in: Capsule())
            .overlay(Capsule().stroke(Color.primary.opacity(0.10), lineWidth: 0.75))

            Spacer()

            Button(action: onCreateNote) {
                Image(systemName: "plus")
                    .font(.system(size: 20, weight: .semibold))
                    .foregroundStyle(.white)
                    .frame(width: 48, height: 48)
                    .background(store.resolvedAccentColor, in: Circle())
                    .shadow(color: store.resolvedAccentColor.opacity(0.32), radius: 8, y: 3)
            }
            .accessibilityLabel("New note")
        }
        .padding(.horizontal, 20)
        .padding(.bottom, 10)
    }
}

private struct NavigationDrawerView: View {
    @ObservedObject var store: VaultStore
    let info: VaultInfo
    @Binding var expandedFolders: Set<String>
    let onPickAnotherVault: () -> Void
    let onCloseDrawer: () -> Void
    let onLongPressFile: (FileEntry, CGRect) -> Void

    @State private var showingFileFilter = false

    private var isSearchingFiles: Bool {
        !store.searchText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 8) {
                Menu {
                    Button {
                        store.showingNewNotePrompt = true
                    } label: {
                        Label("New note", systemImage: "square.and.pencil")
                    }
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
                    HStack(spacing: 6) {
                        Text(info.name)
                            .font(.headline.weight(.semibold))
                            .foregroundStyle(.primary)
                            .lineLimit(1)
                        Image(systemName: "chevron.down")
                            .font(.system(size: 10, weight: .bold))
                            .foregroundStyle(.secondary)
                            .frame(width: 18, height: 18)
                            .background(Color(.tertiarySystemFill), in: Circle())
                    }
                }

                Spacer()
            }
            .padding(.horizontal, 18)
            .padding(.top, 14)
            .padding(.bottom, 12)

            switch store.drawerTab {
            case .bookmarks:
                DrawerBookmarksView(
                    store: store,
                    expandedFolders: $expandedFolders,
                    onCloseDrawer: onCloseDrawer
                )

            case .allProperties:
                DrawerPropertiesView(store: store)

            case .tags:
                DrawerTagsView(store: store)

            case .search:
                DrawerSearchView(store: store)

            case .files:
                if showingFileFilter || isSearchingFiles {
                    HStack(spacing: 8) {
                        Image(systemName: "magnifyingglass")
                            .foregroundStyle(.secondary)
                        TextField("Filter file names", text: $store.searchText)
                            .textInputAutocapitalization(.never)
                            .autocorrectionDisabled()
                        Button {
                            store.searchText = ""
                            showingFileFilter = false
                        } label: {
                            Image(systemName: "xmark.circle.fill")
                                .foregroundStyle(.secondary)
                        }
                    }
                    .padding(.horizontal, 12)
                    .padding(.vertical, 8)
                    .background(Color(.tertiarySystemFill), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                    .padding(.horizontal, 14)
                    .padding(.bottom, 8)
                }

                List {
                    if isSearchingFiles {
                        SearchResultsSections(
                            folders: store.filteredFolders,
                            files: store.filteredFiles,
                            activePath: store.activeNote?.path,
                            heldPath: store.contextMenuFile?.path,
                            onSelectFile: { store.openFileEntry($0) },
                            onLongPressFile: onLongPressFile
                        )
                    } else if store.treeNodes.isEmpty {
                        Text("This vault has no visible folders or files.")
                            .foregroundStyle(.secondary)
                            .listRowBackground(Color.clear)
                            .listRowSeparator(.hidden)
                    } else {
                        ForEach(store.treeNodes) { node in
                            VaultTreeRow(
                                node: node,
                                expandedFolders: $expandedFolders,
                                activePath: store.activeNote?.path,
                                heldPath: store.contextMenuFile?.path,
                                onSelectFile: { store.openFileEntry($0) },
                                onLongPressFile: onLongPressFile
                            )
                        }
                    }
                }
                .listStyle(.plain)
                .scrollContentBackground(.hidden)
                .refreshable {
                    store.refresh()
                }
            }

            HStack(spacing: 12) {
                Menu {
                    ForEach(DrawerTab.allCases) { tab in
                        Button {
                            store.drawerTab = tab
                        } label: {
                            Label(
                                tab.rawValue,
                                systemImage: store.drawerTab == tab ? "checkmark" : drawerTabIcon(for: tab)
                            )
                        }
                    }
                } label: {
                    HStack(spacing: 6) {
                        Text(store.drawerTab.rawValue)
                            .font(.subheadline.weight(.medium))
                            .foregroundStyle(.primary)
                        Image(systemName: "chevron.up.chevron.down")
                            .font(.caption2.weight(.semibold))
                            .foregroundStyle(.secondary)
                    }
                    .padding(.horizontal, 16)
                    .padding(.vertical, 10)
                    .background(Color(.tertiarySystemFill), in: Capsule())
                }
                .accessibilityLabel("Sidebar view")

                Menu {
                    Button {
                        onCloseDrawer()
                    } label: {
                        Label("Close", systemImage: "xmark")
                    }
                    Divider()
                    if store.drawerTab == .files {
                        Button {
                            showingFileFilter.toggle()
                            if !showingFileFilter {
                                store.searchText = ""
                            }
                        } label: {
                            Label(
                                showingFileFilter ? "Hide search filter" : "Show search filter",
                                systemImage: "magnifyingglass"
                            )
                        }
                        Button {
                            if expandedFolders.isEmpty {
                                expandedFolders = Set(store.listing?.folders ?? [])
                            } else {
                                expandedFolders.removeAll()
                            }
                        } label: {
                            Label(
                                expandedFolders.isEmpty ? "Expand all" : "Collapse all",
                                systemImage: expandedFolders.isEmpty
                                    ? "rectangle.expand.vertical"
                                    : "rectangle.compress.vertical"
                            )
                        }
                        Button {
                            store.autoRevealActiveFile.toggle()
                        } label: {
                            Label(
                                "Auto-reveal current file",
                                systemImage: store.autoRevealActiveFile ? "checkmark" : "scope"
                            )
                        }
                        Menu {
                            ForEach(FileSortOrder.allCases) { order in
                                Button {
                                    store.setFileSortOrder(order)
                                } label: {
                                    if store.fileSortOrder == order {
                                        Label(order.rawValue, systemImage: "checkmark")
                                    } else {
                                        Text(order.rawValue)
                                    }
                                }
                            }
                        } label: {
                            Label("Sort", systemImage: "arrow.up.arrow.down")
                        }
                        Button {
                            store.showingNewFolderPrompt = true
                        } label: {
                            Label("New folder", systemImage: "folder.badge.plus")
                        }
                        Button {
                            store.showingNewNotePrompt = true
                        } label: {
                            Label("New note", systemImage: "square.and.pencil")
                        }
                    } else {
                        if store.drawerTab == .bookmarks, store.activeNote != nil {
                            Button {
                                store.toggleBookmarkForActiveNote()
                            } label: {
                                Label(
                                    store.isActiveNoteBookmarked ? "Remove bookmark" : "Bookmark current note",
                                    systemImage: store.isActiveNoteBookmarked ? "bookmark.slash" : "bookmark"
                                )
                            }
                        }
                        Button {
                            store.refresh()
                        } label: {
                            Label("Refresh", systemImage: "arrow.clockwise")
                        }
                        Button {
                            store.showingNewNotePrompt = true
                        } label: {
                            Label("New note", systemImage: "square.and.pencil")
                        }
                    }
                } label: {
                    Image(systemName: "ellipsis")
                        .font(.subheadline.weight(.semibold))
                        .foregroundStyle(.primary)
                        .frame(width: 40, height: 40)
                        .background(Color(.tertiarySystemFill), in: Circle())
                }
                .accessibilityLabel("Vault options")

                Spacer()

                Button {
                    onCloseDrawer()
                    store.showingSettings = true
                } label: {
                    Image(systemName: "gearshape")
                        .font(.body)
                        .foregroundStyle(.primary)
                        .frame(width: 40, height: 40)
                        .background(Color(.tertiarySystemFill), in: Circle())
                }
                .accessibilityLabel("Settings")
            }
            .padding(.horizontal, 16)
            .padding(.top, 8)
            .padding(.bottom, 10)
        }
    }

    private func drawerTabIcon(for tab: DrawerTab) -> String {
        switch tab {
        case .bookmarks: return "bookmark"
        case .allProperties: return "list.bullet.rectangle"
        case .tags: return "number"
        case .search: return "magnifyingglass"
        case .files: return "folder"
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
                        DispatchQueue.main.asyncAfter(deadline: .now() + 0.15) {
                            store.openQuickSwitcher()
                        }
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
    let heldPath: String?
    let onSelectFile: (FileEntry) -> Void
    let onLongPressFile: (FileEntry, CGRect) -> Void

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
                    let selected = (activePath.map { entry.path.caseInsensitiveCompare($0) == .orderedSame } ?? false)
                        || (heldPath.map { entry.path.caseInsensitiveCompare($0) == .orderedSame } ?? false)
                    FileRowButton(
                        entry: entry,
                        subtitle: entry.parentFolder.isEmpty ? "/" : entry.parentFolder,
                        isSelected: selected,
                        action: { onSelectFile(entry) },
                        onLongPress: { rect in onLongPressFile(entry, rect) }
                    )
                }
            }
        }
    }
}

private struct VaultTreeRow: View {
    let node: VaultTreeNode
    @Binding var expandedFolders: Set<String>
    let activePath: String?
    let heldPath: String?
    let onSelectFile: (FileEntry) -> Void
    let onLongPressFile: (FileEntry, CGRect) -> Void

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
                            heldPath: heldPath,
                            onSelectFile: onSelectFile,
                            onLongPressFile: onLongPressFile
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
            .listRowBackground(Color.clear)
            .listRowSeparator(.hidden)
        case let .file(entry):
            let selected = (activePath.map { entry.path.caseInsensitiveCompare($0) == .orderedSame } ?? false)
                || (heldPath.map { entry.path.caseInsensitiveCompare($0) == .orderedSame } ?? false)
            FileRowButton(
                entry: entry,
                subtitle: nil,
                isSelected: selected,
                action: { onSelectFile(entry) },
                onLongPress: { rect in onLongPressFile(entry, rect) }
            )
            .listRowBackground(Color.clear)
            .listRowSeparator(.hidden)
            .listRowInsets(EdgeInsets(top: 2, leading: 8, bottom: 2, trailing: 8))
        }
    }
}

private struct FileRowButton: View {
    let entry: FileEntry
    let subtitle: String?
    let isSelected: Bool
    let action: () -> Void
    let onLongPress: (CGRect) -> Void

    private var displayName: String {
        entry.kind == "markdown" ? MarkdownDocumentHTML.displayTitle(for: entry.path) : entry.name
    }

    var body: some View {
        HStack(spacing: 10) {
            if entry.kind != "markdown" {
                Image(systemName: iconName(for: entry.kind))
                    .foregroundStyle(.secondary)
                    .frame(width: 18)
            }

            VStack(alignment: .leading, spacing: 2) {
                Text(displayName)
                    .font(.body)
                    .fontWeight(isSelected ? .medium : .regular)
                    .foregroundStyle(.primary)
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
        .padding(.horizontal, 10)
        .padding(.vertical, 9)
        .background(
            RoundedRectangle(cornerRadius: 12, style: .continuous)
                .fill(isSelected ? Color(.tertiarySystemFill) : Color.clear)
        )
        .overlay {
            GeometryReader { rowGeo in
                Color.clear
                    .contentShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
                    .onTapGesture(perform: action)
                    .onLongPressGesture(minimumDuration: 0.35) {
                        onLongPress(rowGeo.frame(in: .named("WorkspaceShell")))
                    }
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
