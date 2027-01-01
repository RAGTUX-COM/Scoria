import SwiftUI

struct ContentView: View {
    @ObservedObject var store: VaultStore
    @State private var showingFolderPicker = false

    var body: some View {
        Group {
            if let info = store.sessionInfo {
                VaultBrowserView(
                    store: store,
                    info: info,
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

                    Text("Open an existing Obsidian or Scoria vault folder from Files to browse its folders and notes.")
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

private struct VaultBrowserView: View {
    @ObservedObject var store: VaultStore
    let info: VaultInfo
    let onPickAnotherVault: () -> Void

    @State private var expandedFolders: Set<String> = []

    private var isSearching: Bool {
        !store.searchText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }

    var body: some View {
        List {
            if let errorMessage = store.errorMessage {
                Section {
                    ErrorCallout(message: errorMessage)
                }
            }

            Section {
                VaultSummaryRow(info: info)
            }

            if isSearching {
                SearchResultsSections(
                    folders: store.filteredFolders,
                    files: store.filteredFiles,
                    onSelectFile: { store.selectedFile = $0 }
                )
            } else if store.treeNodes.isEmpty {
                Section("Files") {
                    Text("This vault has no visible folders or files.")
                        .foregroundStyle(.secondary)
                }
            } else {
                Section("Files") {
                    ForEach(store.treeNodes) { node in
                        VaultTreeRow(
                            node: node,
                            expandedFolders: $expandedFolders,
                            onSelectFile: { store.selectedFile = $0 }
                        )
                    }
                }
            }
        }
        .listStyle(.insetGrouped)
        .navigationTitle(info.name)
        .searchable(text: $store.searchText, prompt: "Filter files and folders")
        .refreshable {
            store.refresh()
        }
        .toolbar {
            ToolbarItemGroup(placement: .topBarTrailing) {
                if store.isLoading {
                    ProgressView()
                }
                Menu {
                    Button {
                        onPickAnotherVault()
                    } label: {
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
                }
                .accessibilityLabel("Vault actions")
            }
        }
    }
}

private struct VaultSummaryRow: View {
    let info: VaultInfo

    var body: some View {
        HStack(spacing: 16) {
            MetricBadge(label: "Notes", value: info.noteCount)
            MetricBadge(label: "Files", value: info.fileCount)
            MetricBadge(label: "Folders", value: info.folderCount)
            Spacer()
            Text(info.configDir)
                .font(.caption.monospaced())
                .foregroundStyle(.secondary)
        }
        .padding(.vertical, 4)
    }
}

private struct MetricBadge: View {
    let label: String
    let value: Int

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text("\(value)")
                .font(.headline.monospacedDigit())
            Text(label)
                .font(.caption)
                .foregroundStyle(.secondary)
        }
    }
}

private struct SearchResultsSections: View {
    let folders: [String]
    let files: [FileEntry]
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
                    FileRowButton(entry: entry, subtitle: entry.parentFolder.isEmpty ? "/" : entry.parentFolder) {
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
            FileRowButton(entry: entry, subtitle: nil) {
                onSelectFile(entry)
            }
        }
    }
}

private struct FileRowButton: View {
    let entry: FileEntry
    let subtitle: String?
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 12) {
                Image(systemName: iconName(for: entry.kind))
                    .foregroundStyle(Color.accentColor)
                    .frame(width: 20)

                VStack(alignment: .leading, spacing: 2) {
                    Text(entry.name)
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

                Text(ByteCountFormatter.string(fromByteCount: Int64(entry.size), countStyle: .file))
                    .font(.caption.monospacedDigit())
                    .foregroundStyle(.secondary)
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
                        "PR 4b scope: read-only vault opener and file browser. Markdown reading and editing follow in the next incremental PRs.",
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
