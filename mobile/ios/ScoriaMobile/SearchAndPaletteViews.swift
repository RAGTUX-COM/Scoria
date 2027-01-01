import SwiftUI

struct DrawerSearchView: View {
    @ObservedObject var store: VaultStore

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 8) {
                Image(systemName: "magnifyingglass")
                    .foregroundStyle(.secondary)
                TextField(
                    "Search vault (tag:#x, path:dir, /regex/)",
                    text: Binding(
                        get: { store.vaultSearchQuery },
                        set: { store.runVaultSearch($0) }
                    )
                )
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
                if !store.vaultSearchQuery.isEmpty {
                    Button {
                        store.runVaultSearch("")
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

            if let err = store.vaultSearchError {
                Text(err)
                    .font(.caption)
                    .foregroundStyle(.red)
                    .padding(12)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }

            List {
                if store.vaultSearchQuery.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                    Text("Supports Obsidian search operators: tag:, path:, file:, line:, -exclude, and /regex/.")
                        .font(.footnote)
                        .foregroundStyle(.secondary)
                } else if store.vaultSearchHits.isEmpty && store.vaultSearchError == nil {
                    Text("No matches found.")
                        .foregroundStyle(.secondary)
                } else {
                    ForEach(store.vaultSearchHits) { hit in
                        Section {
                            ForEach(hit.lines) { line in
                                Button {
                                    store.openNote(at: hit.path)
                                    store.isDrawerOpen = false
                                } label: {
                                    HighlightedSnippetText(snippet: line.snippet, ranges: line.ranges)
                                        .font(.caption)
                                        .foregroundStyle(.primary)
                                        .multilineTextAlignment(.leading)
                                }
                            }
                        } header: {
                            Button {
                                store.openNote(at: hit.path)
                                store.isDrawerOpen = false
                            } label: {
                                HStack {
                                    Text(MarkdownDocumentHTML.displayTitle(for: hit.path))
                                        .font(.subheadline.weight(.semibold))
                                        .foregroundStyle(.primary)
                                    Spacer()
                                    Text("\(hit.matchCount)")
                                        .font(.caption2.monospacedDigit())
                                        .foregroundStyle(.secondary)
                                }
                            }
                        }
                    }
                }
            }
            .listStyle(.plain)
        }
    }
}

private struct HighlightedSnippetText: View {
    let snippet: String
    let ranges: [[Int]]

    var body: some View {
        Text(attributedSnippet)
    }

    private var attributedSnippet: AttributedString {
        var result = AttributedString(snippet)
        let bytes = Array(snippet.utf8)
        for pair in ranges where pair.count == 2 {
            let startByte = max(0, min(pair[0], bytes.count))
            let endByte = max(startByte, min(pair[1], bytes.count))
            guard startByte < endByte,
                  let startUTF16 = String(bytes: bytes[..<startByte], encoding: .utf8)?.count,
                  let matchLenUTF16 = String(bytes: bytes[startByte..<endByte], encoding: .utf8)?.count,
                  let lower = String.Index(utf16Offset: startUTF16, in: snippet) as String.Index?,
                  let upper = String.Index(utf16Offset: startUTF16 + matchLenUTF16, in: snippet) as String.Index?,
                  let attrLower = AttributedString.Index(lower, within: result),
                  let attrUpper = AttributedString.Index(upper, within: result)
            else {
                continue
            }
            result[attrLower..<attrUpper].backgroundColor = Color.accentColor.opacity(0.24)
            result[attrLower..<attrUpper].foregroundColor = .primary
        }
        return result
    }
}

struct QuickSwitcherSheet: View {
    @ObservedObject var store: VaultStore
    @Environment(\.dismiss) private var dismiss

    private var trimmedQuery: String {
        store.quickSwitchQuery.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    private var hasExactMatch: Bool {
        guard !trimmedQuery.isEmpty else { return true }
        let target = trimmedQuery.hasSuffix(".md") ? trimmedQuery : "\(trimmedQuery).md"
        return store.quickSwitchHits.contains {
            $0.path.caseInsensitiveCompare(target) == .orderedSame
        }
    }

    var body: some View {
        NavigationStack {
            List {
                if !trimmedQuery.isEmpty && !hasExactMatch {
                    Button {
                        store.createAndOpenNote(rawTitle: trimmedQuery)
                    } label: {
                        Label("Create \"\(trimmedQuery)\"", systemImage: "plus.circle.fill")
                            .foregroundStyle(Color.accentColor)
                    }
                }

                ForEach(store.quickSwitchHits) { hit in
                    Button {
                        if hit.kind == "markdown" {
                            store.openNote(at: hit.path)
                        } else if let entry = store.listing?.files.first(where: { $0.path == hit.path }) {
                            store.selectedFile = entry
                        }
                        dismiss()
                    } label: {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(MarkdownDocumentHTML.displayTitle(for: hit.path))
                                .foregroundStyle(.primary)
                                .fontWeight(.medium)
                            Text(hit.path)
                                .font(.caption)
                                .foregroundStyle(.secondary)
                        }
                    }
                }
            }
            .listStyle(.plain)
            .searchable(
                text: Binding(
                    get: { store.quickSwitchQuery },
                    set: { store.runQuickSwitch($0) }
                ),
                placement: .navigationBarDrawer(displayMode: .always),
                prompt: "Find or create a note..."
            )
            .navigationTitle("Quick Switcher")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Button("Done") { dismiss() }
                }
            }
        }
    }
}

struct CommandPaletteSheet: View {
    @ObservedObject var store: VaultStore
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            List {
                ForEach(store.commandItems) { cmd in
                    Button {
                        store.executeCommand(cmd)
                    } label: {
                        HStack(spacing: 10) {
                            if cmd.pinned {
                                Image(systemName: "pin.fill")
                                    .font(.caption)
                                    .foregroundStyle(Color.accentColor)
                            }
                            VStack(alignment: .leading, spacing: 2) {
                                Text(cmd.name)
                                    .foregroundStyle(cmd.executableOnMobile ? .primary : .secondary)
                                Text(cmd.id)
                                    .font(.caption2.monospaced())
                                    .foregroundStyle(.tertiary)
                            }
                            Spacer()
                            if let hotkey = cmd.hotkey {
                                Text(hotkey)
                                    .font(.caption2.monospaced())
                                    .padding(.horizontal, 6)
                                    .padding(.vertical, 3)
                                    .background(Color(.tertiarySystemFill), in: RoundedRectangle(cornerRadius: 5))
                                    .foregroundStyle(.secondary)
                            }
                        }
                    }
                }
            }
            .listStyle(.plain)
            .searchable(
                text: Binding(
                    get: { store.commandQuery },
                    set: { store.runCommandSearch($0) }
                ),
                placement: .navigationBarDrawer(displayMode: .always),
                prompt: "Run a Scoria command..."
            )
            .navigationTitle("Command Palette")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Button("Done") { dismiss() }
                }
            }
        }
    }
}

struct RightSideInspectorDrawer: View {
    @ObservedObject var store: VaultStore
    let note: NoteView
    let onClose: () -> Void

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Text(MarkdownDocumentHTML.displayTitle(for: note.path))
                    .font(.headline)
                    .lineLimit(1)
                Spacer()
                Button(action: onClose) {
                    Image(systemName: "xmark")
                        .font(.subheadline.weight(.semibold))
                        .foregroundStyle(.secondary)
                        .frame(width: 28, height: 28)
                }
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 12)

            Picker("Right Sidebar", selection: $store.inspectorPanel) {
                ForEach(InspectorPanel.allCases) { item in
                    Text(item.rawValue).tag(item)
                }
            }
            .pickerStyle(.segmented)
            .padding(.horizontal, 12)
            .padding(.bottom, 10)

            Divider()

            List {
                switch store.inspectorPanel {
                case .outline:
                    if note.headings.isEmpty {
                        Text("No headings in this note.")
                            .foregroundStyle(.secondary)
                    } else {
                        ForEach(note.headings) { heading in
                            Button {
                                store.pendingHeadingScroll = heading.heading
                                onClose()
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
                                store.openNote(at: backlink.source)
                                onClose()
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
                                store.openInternalLink(link.link)
                                onClose()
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
                                Button {
                                    store.openSearchDrawer(initialQuery: "tag:\(tag)")
                                } label: {
                                    Text(tag)
                                        .font(.body.monospaced())
                                        .foregroundStyle(Color.accentColor)
                                }
                            }
                        }
                    }
                }
            }
            .listStyle(.plain)
        }
    }
}
