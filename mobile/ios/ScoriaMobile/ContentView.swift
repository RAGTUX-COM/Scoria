import SwiftUI

struct ContentView: View {
    @ObservedObject var store: VaultStore
    @State private var showingFolderPicker = false
    @State private var showingTabsSheet = false
    @State private var showingInspectorSheet = false

    var body: some View {
        Group {
            if let info = store.sessionInfo {
                VaultWorkspaceShell(
                    store: store,
                    info: info,
                    showingTabsSheet: $showingTabsSheet,
                    showingInspectorSheet: $showingInspectorSheet,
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
        .sheet(isPresented: $showingInspectorSheet) {
            if let note = store.activeNote {
                NoteInspectorSheet(
                    note: note,
                    onJumpToHeading: { heading in
                        showingInspectorSheet = false
                        store.pendingHeadingScroll = heading
                    },
                    onOpenNoteLink: { linktext in
                        showingInspectorSheet = false
                        store.openInternalLink(linktext)
                    },
                    onOpenSourceNote: { path in
                        showingInspectorSheet = false
                        store.openNote(at: path)
                    }
                )
            }
        }
    }
}

private struct WelcomeVaultView: View {
    @ObservedObject var store: VaultStore
    let onOpenPicker: () -> Void

    var body: some View {
        NavigationStack {
            VStack(spacing: 24) {
                Spacer()

                VStack(spacing: 12) {
                    Image(systemName: "flame.fill")
                        .font(.system(size: 52))
                        .foregroundStyle(Color.accentColor)

                    Text("Scoria")
                        .font(.largeTitle.weight(.bold))

                    Text("Open an existing Obsidian or Scoria vault folder from Files to browse and read notes.")
                        .font(.body)
                        .foregroundStyle(.secondary)
                        .multilineTextAlignment(.center)
                        .frame(maxWidth: 360)
                }

                VStack(spacing: 12) {
                    Button(action: onOpenPicker) {
                        Label("Open Vault Folder", systemImage: "folder.badge.plus")
                            .frame(maxWidth: 280)
                    }
                    .buttonStyle(.borderedProminent)
                    .controlSize(.large)
                    .disabled(store.isLoading)

                    if let recentName = store.recentVaultName {
                        Button {
                            store.reopenLastVault()
                        } label: {
                            Label("Reopen \"\(recentName)\"", systemImage: "clock.arrow.circlepath")
                                .frame(maxWidth: 280)
                        }
                        .buttonStyle(.bordered)
                        .controlSize(.large)
                        .disabled(store.isLoading)
                    }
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

                Text("scoria-mobile v\(ScoriaBridge.version)")
                    .font(.caption.monospaced())
                    .foregroundStyle(.tertiary)
                    .padding(.bottom, 12)
            }
            .padding(24)
        }
    }
}

private struct VaultWorkspaceShell: View {
    @ObservedObject var store: VaultStore
    let info: VaultInfo
    @Binding var showingTabsSheet: Bool
    @Binding var showingInspectorSheet: Bool
    let onPickAnotherVault: () -> Void

    @State private var expandedFolders: Set<String> = []

    var body: some View {
        GeometryReader { proxy in
            let drawerWidth = min(330, max(270, proxy.size.width * 0.82))

            ZStack(alignment: .leading) {
                VStack(spacing: 0) {
                    TopReaderHeader(
                        store: store,
                        info: info,
                        onOpenInspector: { showingInspectorSheet = true }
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
                            withAnimation(.easeInOut(duration: 0.22)) {
                                store.isDrawerOpen = true
                            }
                        }
                    )

                    BottomMobileNavBar(
                        store: store,
                        onToggleDrawer: {
                            withAnimation(.easeInOut(duration: 0.22)) {
                                store.isDrawerOpen.toggle()
                            }
                        },
                        onShowTabs: { showingTabsSheet = true },
                        onShowInspector: { showingInspectorSheet = true }
                    )
                }

                if store.isDrawerOpen {
                    Color.black.opacity(0.32)
                        .ignoresSafeArea()
                        .onTapGesture {
                            withAnimation(.easeInOut(duration: 0.22)) {
                                store.isDrawerOpen = false
                            }
                        }
                        .transition(.opacity)

                    NavigationDrawerView(
                        store: store,
                        info: info,
                        expandedFolders: $expandedFolders,
                        onPickAnotherVault: {
                            withAnimation(.easeInOut(duration: 0.22)) {
                                store.isDrawerOpen = false
                            }
                            onPickAnotherVault()
                        },
                        onCloseDrawer: {
                            withAnimation(.easeInOut(duration: 0.22)) {
                                store.isDrawerOpen = false
                            }
                        }
                    )
                    .frame(width: drawerWidth)
                    .background(Color(.systemBackground))
                    .shadow(color: .black.opacity(0.18), radius: 14, x: 4, y: 0)
                    .transition(.move(edge: .leading))
                }
            }
        }
    }
}

private struct TopReaderHeader: View {
    @ObservedObject var store: VaultStore
    let info: VaultInfo
    let onOpenInspector: () -> Void

    var body: some View {
        HStack(spacing: 12) {
            Button {
                withAnimation(.easeInOut(duration: 0.22)) {
                    store.isDrawerOpen.toggle()
                }
            } label: {
                Image(systemName: "sidebar.left")
                    .font(.title3)
                    .frame(width: 34, height: 34)
            }
            .accessibilityLabel("Toggle navigation drawer")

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

            Button(action: onOpenInspector) {
                Image(systemName: "list.bullet.indent")
                    .font(.title3)
                    .frame(width: 34, height: 34)
            }
            .disabled(store.activeNote == nil)
            .accessibilityLabel("Outline and links")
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
                vaultRootURL: store.activeURL,
                pendingHeading: store.pendingHeadingScroll,
                onOpenInternalLink: { linktext in
                    store.openInternalLink(linktext)
                },
                onSelectTag: { tag in
                    store.searchText = tag.trimmingCharacters(in: CharacterSet(charactersIn: "#"))
                    withAnimation(.easeInOut(duration: 0.22)) {
                        store.isDrawerOpen = true
                    }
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
                Text("Open the vault drawer to pick a Markdown note to read.")
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
                    .multilineTextAlignment(.center)
                    .frame(maxWidth: 280)
                Button("Open Vault Drawer", action: onOpenDrawer)
                    .buttonStyle(.borderedProminent)
                Spacer()
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }
}

private struct BottomMobileNavBar: View {
    @ObservedObject var store: VaultStore
    let onToggleDrawer: () -> Void
    let onShowTabs: () -> Void
    let onShowInspector: () -> Void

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

            Button(action: onToggleDrawer) {
                Image(systemName: "folder")
                    .frame(width: 44, height: 36)
            }
            .accessibilityLabel("Files")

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

            Button(action: onShowInspector) {
                Image(systemName: "list.bullet.rectangle")
                    .frame(width: 44, height: 36)
            }
            .disabled(store.activeNote == nil)
            .accessibilityLabel("Note outline and backlinks")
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

    private var isSearching: Bool {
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

            HStack(spacing: 8) {
                Image(systemName: "magnifyingglass")
                    .foregroundStyle(.secondary)
                TextField("Filter files and folders", text: $store.searchText)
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
                if isSearching {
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
                        withAnimation(.easeInOut(duration: 0.22)) {
                            store.isDrawerOpen = true
                        }
                    } label: {
                        Label("Pick Note", systemImage: "plus")
                    }
                }
                ToolbarItem(placement: .topBarTrailing) {
                    Button("Done") { isPresented = false }
                }
            }
        }
    }
}

private struct NoteInspectorSheet: View {
    enum Panel: String, CaseIterable, Identifiable {
        case outline = "Outline"
        case backlinks = "Backlinks"
        case links = "Links"
        case info = "Info"

        var id: String { rawValue }
    }

    let note: NoteView
    let onJumpToHeading: (String) -> Void
    let onOpenNoteLink: (String) -> Void
    let onOpenSourceNote: (String) -> Void

    @State private var panel: Panel = .outline
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            VStack(spacing: 0) {
                Picker("Inspector", selection: $panel) {
                    ForEach(Panel.allCases) { item in
                        Text(item.rawValue).tag(item)
                    }
                }
                .pickerStyle(.segmented)
                .padding()

                List {
                    switch panel {
                    case .outline:
                        if note.headings.isEmpty {
                            Text("No headings in this note.")
                                .foregroundStyle(.secondary)
                        } else {
                            ForEach(note.headings) { heading in
                                Button {
                                    onJumpToHeading(heading.heading)
                                } label: {
                                    HStack(spacing: 8) {
                                        Text("H\(heading.level)")
                                            .font(.caption.monospaced())
                                            .foregroundStyle(Color.accentColor)
                                        Text(heading.heading)
                                            .foregroundStyle(.primary)
                                            .padding(.leading, CGFloat(max(0, Int(heading.level) - 1) * 10))
                                    }
                                }
                            }
                        }

                    case .backlinks:
                        if note.backlinks.isEmpty {
                            Text("No backlinks point to this note.")
                                .foregroundStyle(.secondary)
                        } else {
                            ForEach(note.backlinks) { backlink in
                                Button {
                                    onOpenSourceNote(backlink.source)
                                } label: {
                                    VStack(alignment: .leading, spacing: 2) {
                                        Text(MarkdownDocumentHTML.displayTitle(for: backlink.source))
                                            .font(.body.weight(.medium))
                                            .foregroundStyle(.primary)
                                        Text("\(backlink.source):\(backlink.line + 1) · \(backlink.original)")
                                            .font(.caption)
                                            .foregroundStyle(.secondary)
                                    }
                                }
                            }
                        }

                    case .links:
                        if note.links.isEmpty {
                            Text("No outgoing links in this note.")
                                .foregroundStyle(.secondary)
                        } else {
                            ForEach(note.links) { link in
                                Button {
                                    onOpenNoteLink(link.link)
                                } label: {
                                    VStack(alignment: .leading, spacing: 2) {
                                        Text(link.displayText ?? link.link)
                                            .foregroundStyle(link.resolvedPath != nil ? Color.accentColor : .secondary)
                                        Text(link.resolvedPath ?? "Unresolved link")
                                            .font(.caption)
                                            .foregroundStyle(.secondary)
                                    }
                                }
                            }
                        }

                    case .info:
                        Section("Stats") {
                            LabeledContent("Path", value: note.path)
                            LabeledContent("Words", value: "\(note.words)")
                            LabeledContent("Characters", value: "\(note.chars)")
                        }
                        if !note.tags.isEmpty {
                            Section("Tags") {
                                ForEach(note.tags, id: \.self) { tag in
                                    Text(tag)
                                        .font(.body.monospaced())
                                }
                            }
                        }
                    }
                }
                .listStyle(.insetGrouped)
            }
            .navigationTitle(MarkdownDocumentHTML.displayTitle(for: note.path))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Button("Done") { dismiss() }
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
