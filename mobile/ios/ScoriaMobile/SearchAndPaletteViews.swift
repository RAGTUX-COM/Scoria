import SwiftUI
import UIKit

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
            .padding(.horizontal, 12)
            .padding(.vertical, 8)
            .background(Color(.tertiarySystemFill), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
            .padding(.horizontal, 14)
            .padding(.bottom, 8)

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
            .scrollContentBackground(.hidden)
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
    @FocusState private var isSearchFocused: Bool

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
        VStack(spacing: 0) {
            HStack {
                Color.clear.frame(width: 56, height: 1)
                Spacer()
                Text("Quick Switcher")
                    .font(.headline)
                    .foregroundStyle(.primary)
                Spacer()
                Button("Done") { dismiss() }
                    .font(.body.weight(.medium))
                    .foregroundStyle(store.resolvedAccentColor)
                    .frame(width: 56, alignment: .trailing)
            }
            .padding(.horizontal, 16)
            .padding(.top, 16)
            .padding(.bottom, 12)

            HStack(spacing: 8) {
                Image(systemName: "magnifyingglass")
                    .foregroundStyle(.secondary)
                TextField(
                    "Find or create a note...",
                    text: Binding(
                        get: { store.quickSwitchQuery },
                        set: { store.runQuickSwitch($0) }
                    )
                )
                .foregroundStyle(.primary)
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
                .focused($isSearchFocused)
                .submitLabel(.go)
                .onSubmit {
                    if let first = store.quickSwitchHits.first {
                        if first.kind == "markdown" {
                            store.openNote(at: first.path)
                        } else if let entry = store.listing?.files.first(where: { $0.path == first.path }) {
                            store.selectedFile = entry
                        }
                        dismiss()
                    } else if !trimmedQuery.isEmpty {
                        store.createAndOpenNote(rawTitle: trimmedQuery)
                        dismiss()
                    }
                }

                if !store.quickSwitchQuery.isEmpty {
                    Button {
                        store.runQuickSwitch("")
                    } label: {
                        Image(systemName: "xmark.circle.fill")
                            .foregroundStyle(.secondary)
                    }
                }
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 10)
            .background(Color(.tertiarySystemFill), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
            .padding(.horizontal, 16)
            .padding(.bottom, 10)

            Divider()

            ScrollView {
                LazyVStack(spacing: 0) {
                    if !trimmedQuery.isEmpty && !hasExactMatch {
                        Button {
                            store.createAndOpenNote(rawTitle: trimmedQuery)
                            dismiss()
                        } label: {
                            HStack(spacing: 10) {
                                Image(systemName: "plus.circle.fill")
                                Text("Create \"\(trimmedQuery)\"")
                                    .fontWeight(.medium)
                                Spacer()
                            }
                            .foregroundStyle(store.resolvedAccentColor)
                            .padding(.horizontal, 16)
                            .padding(.vertical, 12)
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        Divider().padding(.leading, 16)
                    }

                    if store.quickSwitchHits.isEmpty {
                        Text(
                            trimmedQuery.isEmpty
                                ? "No notes in this vault yet. Type a name above to create one."
                                : "No matching files."
                        )
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(16)
                    } else {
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
                                .frame(maxWidth: .infinity, alignment: .leading)
                                .padding(.horizontal, 16)
                                .padding(.vertical, 11)
                                .contentShape(Rectangle())
                            }
                            .buttonStyle(.plain)
                            Divider().padding(.leading, 16)
                        }
                    }
                }
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Color(.systemBackground).ignoresSafeArea())
        .onAppear {
            isSearchFocused = true
        }
    }
}

struct CommandPaletteOverlay: View {
    @ObservedObject var store: VaultStore
    @FocusState private var isSearchFocused: Bool
    @State private var highlightedIndex: Int = 0

    private var commands: [CommandItem] {
        store.commandItems
    }

    var body: some View {
        VStack(spacing: 10) {
            ScrollViewReader { scrollProxy in
                ScrollView {
                    LazyVStack(spacing: 2) {
                        if commands.isEmpty {
                            Text("No matching commands.")
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                                .frame(maxWidth: .infinity, alignment: .leading)
                                .padding(.horizontal, 16)
                                .padding(.vertical, 14)
                        } else {
                            ForEach(Array(commands.enumerated()), id: \.element.id) { index, cmd in
                                Button {
                                    isSearchFocused = false
                                    store.executeCommand(cmd)
                                } label: {
                                    HStack(spacing: 10) {
                                        if cmd.pinned {
                                            Image(systemName: "pin.fill")
                                                .font(.caption2)
                                                .foregroundStyle(store.resolvedAccentColor)
                                        }
                                        Text(cmd.name)
                                            .font(.body)
                                            .foregroundStyle(.primary)
                                            .multilineTextAlignment(.leading)
                                        Spacer(minLength: 8)
                                        if let hotkey = cmd.hotkey {
                                            Text(hotkey)
                                                .font(.caption2.monospaced())
                                                .padding(.horizontal, 6)
                                                .padding(.vertical, 3)
                                                .background(
                                                    Color.primary.opacity(0.08),
                                                    in: RoundedRectangle(cornerRadius: 6, style: .continuous)
                                                )
                                                .foregroundStyle(.secondary)
                                        }
                                    }
                                    .frame(maxWidth: .infinity, alignment: .leading)
                                    .padding(.horizontal, 14)
                                    .padding(.vertical, 12)
                                    .background(
                                        RoundedRectangle(cornerRadius: 14, style: .continuous)
                                            .fill(index == highlightedIndex ? Color(.tertiarySystemFill) : Color.clear)
                                    )
                                    .contentShape(Rectangle())
                                }
                                .buttonStyle(.plain)
                                .id(cmd.id)
                            }
                        }
                    }
                    .padding(8)
                }
                .scrollDismissesKeyboard(.never)
                .onChange(of: store.commandItems.first?.id) { firstID in
                    highlightedIndex = 0
                    if let firstID {
                        scrollProxy.scrollTo(firstID, anchor: .top)
                    }
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(
                RoundedRectangle(cornerRadius: 24, style: .continuous)
                    .fill(Color(.secondarySystemBackground).opacity(0.96))
            )
            .overlay(
                RoundedRectangle(cornerRadius: 24, style: .continuous)
                    .stroke(Color.primary.opacity(0.12), lineWidth: 0.75)
            )
            .clipShape(RoundedRectangle(cornerRadius: 24, style: .continuous))
            .shadow(color: Color.black.opacity(0.35), radius: 24, y: 10)

            HStack(spacing: 10) {
                HStack(spacing: 8) {
                    Image(systemName: "magnifyingglass")
                        .font(.system(size: 16, weight: .medium))
                        .foregroundStyle(.secondary)
                    TextField(
                        "Select a command...",
                        text: Binding(
                            get: { store.commandQuery },
                            set: { store.runCommandSearch($0) }
                        )
                    )
                    .font(.body)
                    .foregroundStyle(.primary)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                    .focused($isSearchFocused)
                    .submitLabel(.go)
                    .onSubmit {
                        guard !commands.isEmpty else { return }
                        let idx = min(max(0, highlightedIndex), commands.count - 1)
                        isSearchFocused = false
                        store.executeCommand(commands[idx])
                    }

                    if !store.commandQuery.isEmpty {
                        Button {
                            store.runCommandSearch("")
                        } label: {
                            Image(systemName: "xmark.circle.fill")
                                .foregroundStyle(.secondary)
                        }
                    }
                }
                .padding(.horizontal, 14)
                .frame(height: 46)
                .background(
                    Capsule()
                        .fill(Color(.secondarySystemBackground).opacity(0.96))
                )
                .overlay(
                    Capsule()
                        .stroke(Color.primary.opacity(0.14), lineWidth: 0.75)
                )

                Button {
                    isSearchFocused = false
                    withAnimation(.easeOut(duration: 0.16)) {
                        store.showingCommandPalette = false
                    }
                } label: {
                    Image(systemName: "xmark")
                        .font(.system(size: 16, weight: .medium))
                        .foregroundStyle(.primary)
                        .frame(width: 46, height: 46)
                        .background(
                            Circle()
                                .fill(Color(.secondarySystemBackground).opacity(0.96))
                        )
                        .overlay(
                            Circle()
                                .stroke(Color.primary.opacity(0.14), lineWidth: 0.75)
                        )
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Close command palette")
            }
        }
        .padding(.horizontal, 14)
        .padding(.bottom, 10)
        .onAppear {
            highlightedIndex = 0
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.05) {
                isSearchFocused = true
            }
        }
    }
}

struct RightSideInspectorDrawer: View {
    @ObservedObject var store: VaultStore
    let note: NoteView?
    let onClose: () -> Void

    @State private var showUnlinkedMentions = false

    var body: some View {
        VStack(spacing: 0) {
            List {
                switch store.inspectorPanel {
                case .backlinks:
                    Section {
                        HStack {
                            Text("Linked mentions")
                                .font(.body.weight(.medium))
                                .foregroundStyle(.primary)
                            Spacer()
                            Text("\(note?.backlinks.count ?? 0)")
                                .font(.subheadline.monospacedDigit())
                                .foregroundStyle(.secondary)
                        }
                        .listRowBackground(Color.clear)
                        .listRowSeparator(.hidden)

                        if let note, !note.backlinks.isEmpty {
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
                                .listRowBackground(Color.clear)
                                .listRowSeparator(.hidden)
                            }
                        } else {
                            Text("No backlinks found.")
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                                .listRowBackground(Color.clear)
                                .listRowSeparator(.hidden)
                        }
                    }

                    Section {
                        Button {
                            showUnlinkedMentions.toggle()
                        } label: {
                            HStack {
                                Text("Unlinked mentions")
                                    .font(.body.weight(.medium))
                                    .foregroundStyle(.secondary)
                                Spacer()
                            }
                        }
                        .buttonStyle(.plain)
                        .listRowBackground(Color.clear)
                        .listRowSeparator(.hidden)

                        if showUnlinkedMentions {
                            Text("No unlinked mentions found.")
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                                .listRowBackground(Color.clear)
                                .listRowSeparator(.hidden)
                        }
                    }

                case .outline:
                    HStack {
                        Text("Outline")
                            .font(.body.weight(.medium))
                            .foregroundStyle(.primary)
                        Spacer()
                        Text("\(note?.headings.count ?? 0)")
                            .font(.subheadline.monospacedDigit())
                            .foregroundStyle(.secondary)
                    }
                    .listRowBackground(Color.clear)
                    .listRowSeparator(.hidden)

                    if let note {
                        if note.headings.isEmpty {
                            Text("No headings found.")
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                                .listRowBackground(Color.clear)
                                .listRowSeparator(.hidden)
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
                                .listRowBackground(Color.clear)
                                .listRowSeparator(.hidden)
                            }
                        }
                    } else {
                        Text("Open or create a note to view its outline.")
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                            .listRowBackground(Color.clear)
                            .listRowSeparator(.hidden)
                    }

                case .links:
                    HStack {
                        Text("Outgoing links")
                            .font(.body.weight(.medium))
                            .foregroundStyle(.primary)
                        Spacer()
                        Text("\(note?.links.count ?? 0)")
                            .font(.subheadline.monospacedDigit())
                            .foregroundStyle(.secondary)
                    }
                    .listRowBackground(Color.clear)
                    .listRowSeparator(.hidden)

                    if let note {
                        if note.links.isEmpty {
                            Text("No outgoing links found.")
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                                .listRowBackground(Color.clear)
                                .listRowSeparator(.hidden)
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
                                .listRowBackground(Color.clear)
                                .listRowSeparator(.hidden)
                            }
                        }
                    } else {
                        Text("Open or create a note to view outgoing links.")
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                            .listRowBackground(Color.clear)
                            .listRowSeparator(.hidden)
                    }

                case .info:
                    if let note {
                        Section {
                            LabeledContent("Path", value: note.path)
                                .listRowBackground(Color.clear)
                                .listRowSeparator(.hidden)
                            LabeledContent("Words", value: "\(note.words)")
                                .listRowBackground(Color.clear)
                                .listRowSeparator(.hidden)
                            LabeledContent("Characters", value: "\(note.chars)")
                                .listRowBackground(Color.clear)
                                .listRowSeparator(.hidden)
                        } header: {
                            Text("Stats")
                        }
                        if !note.tags.isEmpty {
                            Section {
                                ForEach(note.tags, id: \.self) { tag in
                                    Button {
                                        store.openSearchDrawer(initialQuery: "tag:\(tag)")
                                    } label: {
                                        Text(tag)
                                            .font(.body.monospaced())
                                            .foregroundStyle(Color.accentColor)
                                    }
                                    .listRowBackground(Color.clear)
                                    .listRowSeparator(.hidden)
                                }
                            } header: {
                                Text("Tags")
                            }
                        }
                    } else if let info = store.sessionInfo {
                        Section {
                            LabeledContent("Name", value: info.name)
                                .listRowBackground(Color.clear)
                                .listRowSeparator(.hidden)
                            LabeledContent("Files", value: "\(info.fileCount)")
                                .listRowBackground(Color.clear)
                                .listRowSeparator(.hidden)
                            LabeledContent("Notes", value: "\(info.noteCount)")
                                .listRowBackground(Color.clear)
                                .listRowSeparator(.hidden)
                        } header: {
                            Text("Vault")
                        }
                    } else {
                        Text("No note open.")
                            .foregroundStyle(.secondary)
                            .listRowBackground(Color.clear)
                            .listRowSeparator(.hidden)
                    }
                }
            }
            .listStyle(.plain)
            .scrollContentBackground(.hidden)
            .padding(.top, 8)

            HStack(spacing: 12) {
                Menu {
                    ForEach(InspectorPanel.allCases) { item in
                        Button {
                            store.inspectorPanel = item
                        } label: {
                            if store.inspectorPanel == item {
                                Label(item.rawValue, systemImage: "checkmark")
                            } else {
                                Text(item.rawValue)
                            }
                        }
                    }
                } label: {
                    HStack(spacing: 6) {
                        Text(store.inspectorPanel.rawValue)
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
                .accessibilityLabel("Right sidebar view")

                Menu {
                    if store.inspectorPanel == .backlinks {
                        Button {
                            showUnlinkedMentions.toggle()
                        } label: {
                            Label(
                                showUnlinkedMentions ? "Hide unlinked mentions" : "Show unlinked mentions",
                                systemImage: "text.magnifyingglass"
                            )
                        }
                    }
                    Button {
                        store.refresh()
                    } label: {
                        Label("Refresh vault", systemImage: "arrow.clockwise")
                    }
                    Divider()
                    Button(action: onClose) {
                        Label("Close right sidebar", systemImage: "xmark.circle")
                    }
                } label: {
                    Image(systemName: "ellipsis")
                        .font(.subheadline.weight(.semibold))
                        .foregroundStyle(.primary)
                        .frame(width: 40, height: 40)
                        .background(Color(.tertiarySystemFill), in: Circle())
                }
                .accessibilityLabel("Right sidebar options")

                Spacer()

                Button {
                    store.refresh()
                } label: {
                    Image(systemName: "arrow.triangle.2.circlepath")
                        .font(.body)
                        .foregroundStyle(.primary)
                        .frame(width: 40, height: 40)
                        .background(Color(.tertiarySystemFill), in: Circle())
                }
                .accessibilityLabel("Refresh vault")
            }
            .padding(.horizontal, 16)
            .padding(.top, 8)
            .padding(.bottom, 10)
        }
    }
}

struct DrawerBookmarksView: View {
    @ObservedObject var store: VaultStore
    @Binding var expandedFolders: Set<String>
    let onCloseDrawer: () -> Void
    @Environment(\.openURL) private var openURL

    var body: some View {
        List {
            if let note = store.activeNote {
                Section {
                    Button {
                        store.toggleBookmarkForActiveNote()
                    } label: {
                        Label(
                            store.isActiveNoteBookmarked ? "Remove current note bookmark" : "Bookmark current note",
                            systemImage: store.isActiveNoteBookmarked ? "bookmark.slash" : "bookmark.fill"
                        )
                        .foregroundStyle(store.resolvedAccentColor)
                    }
                    .listRowBackground(Color.clear)
                }
            }

            if store.bookmarks.isEmpty {
                VStack(alignment: .leading, spacing: 6) {
                    Text("No bookmarks")
                        .font(.subheadline.weight(.medium))
                        .foregroundStyle(.secondary)
                    Text("Bookmark the active note above or add bookmarks in .obsidian/bookmarks.json.")
                        .font(.caption)
                        .foregroundStyle(.tertiary)
                }
                .padding(.vertical, 8)
                .listRowBackground(Color.clear)
                .listRowSeparator(.hidden)
            } else {
                ForEach(Array(store.bookmarks.enumerated()), id: \.offset) { _, item in
                    BookmarkTreeRow(
                        item: item,
                        depth: 0,
                        onSelect: handleBookmarkTap
                    )
                }
            }
        }
        .listStyle(.plain)
        .scrollContentBackground(.hidden)
    }

    private func handleBookmarkTap(_ item: BookmarkEntry) {
        switch item.kind {
        case "file":
            guard let path = item.path else { return }
            let heading = item.subpath.flatMap { sub -> String? in
                guard sub.hasPrefix("#"), !sub.hasPrefix("#^") else { return nil }
                return String(sub.dropFirst())
            }
            if let fileEntry = store.listing?.files.first(where: { $0.path.caseInsensitiveCompare(path) == .orderedSame }),
               fileEntry.kind != "markdown" {
                store.selectedFile = fileEntry
            } else {
                store.openNote(at: path, heading: heading)
            }
            onCloseDrawer()
        case "folder":
            guard let folderPath = item.path else { return }
            var current = ""
            for component in folderPath.split(separator: "/").map(String.init) {
                current = current.isEmpty ? component : "\(current)/\(component)"
                expandedFolders.insert(current)
            }
            store.drawerTab = .files
        case "search":
            if let query = item.query {
                store.openSearchDrawer(initialQuery: query)
            }
        case "url":
            if let raw = item.url, let url = URL(string: raw) {
                openURL(url)
            }
        default:
            break
        }
    }
}

private struct BookmarkTreeRow: View {
    let item: BookmarkEntry
    let depth: Int
    let onSelect: (BookmarkEntry) -> Void

    @State private var isExpanded = true

    var body: some View {
        if item.kind == "group" {
            Button {
                isExpanded.toggle()
            } label: {
                HStack(spacing: 10) {
                    Image(systemName: isExpanded ? "chevron.down" : "chevron.right")
                        .font(.caption2.weight(.semibold))
                        .foregroundStyle(.secondary)
                        .frame(width: 12)
                    Image(systemName: "folder")
                        .foregroundStyle(.secondary)
                    Text(item.title.isEmpty ? "Group" : item.title)
                        .foregroundStyle(.primary)
                        .lineLimit(1)
                    Spacer()
                }
                .padding(.leading, CGFloat(depth * 14))
            }
            .listRowBackground(Color.clear)
            .listRowSeparator(.hidden)

            if isExpanded {
                ForEach(Array(item.items.enumerated()), id: \.offset) { _, child in
                    BookmarkTreeRow(item: child, depth: depth + 1, onSelect: onSelect)
                }
            }
        } else {
            Button {
                onSelect(item)
            } label: {
                HStack(spacing: 10) {
                    Image(systemName: iconName)
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                        .frame(width: 18)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(item.title)
                            .foregroundStyle(.primary)
                            .lineLimit(1)
                        if let detail = detailText {
                            Text(detail)
                                .font(.caption2)
                                .foregroundStyle(.secondary)
                                .lineLimit(1)
                        }
                    }
                    Spacer()
                }
                .padding(.leading, CGFloat(depth * 14))
            }
            .listRowBackground(Color.clear)
            .listRowSeparator(.hidden)
        }
    }

    private var iconName: String {
        switch item.kind {
        case "file": return "doc.text"
        case "folder": return "folder"
        case "search": return "magnifyingglass"
        case "url": return "globe"
        case "graph": return "point.3.connected.trianglepath.dotted"
        default: return "bookmark"
        }
    }

    private var detailText: String? {
        switch item.kind {
        case "file":
            guard let path = item.path else { return nil }
            return "\(path)\(item.subpath ?? "")"
        case "search":
            return item.query
        case "url":
            return item.url
        default:
            return nil
        }
    }
}

struct DrawerPropertiesView: View {
    @ObservedObject var store: VaultStore
    @State private var filterText = ""

    private var filteredProperties: [VaultPropertyEntry] {
        let trimmed = filterText.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return store.vaultProperties }
        return store.vaultProperties.filter { $0.name.localizedCaseInsensitiveContains(trimmed) }
    }

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 8) {
                Image(systemName: "magnifyingglass")
                    .foregroundStyle(.secondary)
                TextField("Filter properties", text: $filterText)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                if !filterText.isEmpty {
                    Button {
                        filterText = ""
                    } label: {
                        Image(systemName: "xmark.circle.fill")
                            .foregroundStyle(.secondary)
                    }
                }
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 8)
            .background(Color(.tertiarySystemFill), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
            .padding(.horizontal, 14)
            .padding(.bottom, 8)

            List {
                if filteredProperties.isEmpty {
                    Text(store.vaultProperties.isEmpty ? "No properties found in this vault." : "No matching properties.")
                        .foregroundStyle(.secondary)
                        .listRowBackground(Color.clear)
                        .listRowSeparator(.hidden)
                } else {
                    ForEach(filteredProperties) { prop in
                        Button {
                            store.openPropertySearch(prop.name)
                        } label: {
                            HStack(spacing: 10) {
                                Image(systemName: propertyIconName(for: prop.valueType))
                                    .font(.subheadline)
                                    .foregroundStyle(.secondary)
                                    .frame(width: 18)
                                Text(prop.name)
                                    .foregroundStyle(.primary)
                                    .lineLimit(1)
                                Spacer()
                                Text("\(prop.count)")
                                    .font(.caption.monospacedDigit())
                                    .foregroundStyle(.secondary)
                            }
                        }
                        .listRowBackground(Color.clear)
                        .listRowSeparator(.hidden)
                    }
                }
            }
            .listStyle(.plain)
            .scrollContentBackground(.hidden)
        }
    }

    private func propertyIconName(for valueType: String) -> String {
        switch valueType {
        case "tags": return "number"
        case "aliases": return "forward"
        case "number": return "number.square"
        case "checkbox": return "checkmark.square"
        case "date": return "calendar"
        case "datetime": return "clock"
        case "multitext": return "list.bullet"
        case "text": return "text.alignleft"
        default: return "questionmark.circle"
        }
    }
}

struct DrawerTagsView: View {
    @ObservedObject var store: VaultStore
    @State private var filterText = ""

    private var filteredTags: [VaultTagEntry] {
        let trimmed = filterText.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return store.vaultTags }
        return store.vaultTags.filter { $0.name.localizedCaseInsensitiveContains(trimmed) }
    }

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 8) {
                Image(systemName: "magnifyingglass")
                    .foregroundStyle(.secondary)
                TextField("Filter tags", text: $filterText)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                if !filterText.isEmpty {
                    Button {
                        filterText = ""
                    } label: {
                        Image(systemName: "xmark.circle.fill")
                            .foregroundStyle(.secondary)
                    }
                }
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 8)
            .background(Color(.tertiarySystemFill), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
            .padding(.horizontal, 14)
            .padding(.bottom, 8)

            List {
                if filteredTags.isEmpty {
                    Text(store.vaultTags.isEmpty ? "No tags found in this vault." : "No matching tags.")
                        .foregroundStyle(.secondary)
                        .listRowBackground(Color.clear)
                        .listRowSeparator(.hidden)
                } else {
                    ForEach(filteredTags) { tag in
                        Button {
                            store.openTagSearch(tag.name)
                        } label: {
                            HStack(spacing: 10) {
                                Image(systemName: "number")
                                    .font(.subheadline)
                                    .foregroundStyle(.secondary)
                                    .frame(width: 18)
                                Text(tag.name)
                                    .foregroundStyle(.primary)
                                    .lineLimit(1)
                                Spacer()
                                Text("\(tag.count)")
                                    .font(.caption.monospacedDigit())
                                    .foregroundStyle(.secondary)
                            }
                        }
                        .listRowBackground(Color.clear)
                        .listRowSeparator(.hidden)
                    }
                }
            }
            .listStyle(.plain)
            .scrollContentBackground(.hidden)
        }
    }
}

struct FileHoldMenuOverlay: View {
    @ObservedObject var store: VaultStore
    let entry: FileEntry
    let anchorRect: CGRect
    let containerSize: CGSize
    let onDismiss: () -> Void

    @State private var showingCopyPathSubmenu = false
    @State private var copiedFeedback: String?
    @State private var cardHeight: CGFloat = 390

    private let cardWidth: CGFloat = 248

    private var isBookmarked: Bool {
        store.isFileBookmarked(entry.path)
    }

    private var resolvedOrigin: CGPoint {
        let horizontalMargin: CGFloat = 12
        let verticalMargin: CGFloat = 8
        let maxX = max(horizontalMargin, containerSize.width - cardWidth - horizontalMargin)
        let preferredX = anchorRect == .zero
            ? maxX
            : anchorRect.maxX - cardWidth + 68
        let x = min(maxX, max(horizontalMargin, preferredX))

        let fallbackY = max(verticalMargin, (containerSize.height - cardHeight) * 0.5)
        guard anchorRect != .zero else {
            return CGPoint(x: x, y: fallbackY)
        }

        let belowY = anchorRect.maxY + 2
        let maxBottom = containerSize.height - verticalMargin
        let y: CGFloat
        if belowY + cardHeight <= maxBottom {
            y = belowY
        } else {
            let aboveY = anchorRect.minY - cardHeight - 4
            if aboveY >= verticalMargin {
                y = aboveY
            } else {
                y = max(verticalMargin, maxBottom - cardHeight)
            }
        }
        return CGPoint(x: x, y: y)
    }

    var body: some View {
        ZStack(alignment: .topLeading) {
            Color.black.opacity(0.06)
                .ignoresSafeArea()
                .contentShape(Rectangle())
                .onTapGesture(perform: onDismiss)

            VStack(spacing: 0) {
                HStack {
                    if showingCopyPathSubmenu {
                        Button {
                            withAnimation(.easeInOut(duration: 0.16)) {
                                showingCopyPathSubmenu = false
                            }
                        } label: {
                            HStack(spacing: 4) {
                                Image(systemName: "chevron.left")
                                    .font(.caption.weight(.semibold))
                                Text("Copy path")
                                    .font(.footnote.weight(.medium))
                            }
                            .foregroundStyle(.secondary)
                        }
                        .buttonStyle(.plain)
                    } else {
                        Text(entry.name)
                            .font(.footnote)
                            .foregroundStyle(.secondary)
                            .lineLimit(1)
                    }
                    Spacer()
                    if let copiedFeedback {
                        Text(copiedFeedback)
                            .font(.caption2.weight(.semibold))
                            .foregroundStyle(.secondary)
                    }
                }
                .padding(.horizontal, 16)
                .padding(.top, 11)
                .padding(.bottom, 7)

                if showingCopyPathSubmenu {
                    menuDivider
                    menuRow(title: "Copy Obsidian URL", systemImage: "link") {
                        UIPasteboard.general.string = store.obsidianURL(for: entry.path)
                        flashCopiedAndDismiss("Copied")
                    }
                    menuRow(title: "Copy vault path", systemImage: "doc.on.clipboard") {
                        UIPasteboard.general.string = entry.path
                        flashCopiedAndDismiss("Copied")
                    }
                    menuRow(title: "Copy full path", systemImage: "folder") {
                        let full = store.diskURL(for: entry)?.path ?? entry.path
                        UIPasteboard.general.string = full
                        flashCopiedAndDismiss("Copied")
                    }
                } else {
                    HStack(spacing: 0) {
                        quickActionButton(title: "Rename", systemImage: "pencil", tint: .primary) {
                            onDismiss()
                            store.pendingRenameFile = entry
                        }
                        quickActionButton(title: "Move", systemImage: "folder", tint: .primary) {
                            onDismiss()
                            store.pendingMoveFile = entry
                        }
                        quickActionButton(title: "Delete", systemImage: "trash", tint: .red) {
                            onDismiss()
                            store.pendingDeleteFile = entry
                        }
                    }
                    .padding(.horizontal, 6)
                    .padding(.bottom, 6)

                    menuDivider

                    menuRow(title: "Open in new tab", systemImage: "doc.badge.plus") {
                        onDismiss()
                        store.openFileEntry(entry, inNewTab: true)
                    }

                    menuDivider

                    menuRow(title: "Duplicate", systemImage: "square.on.square") {
                        onDismiss()
                        store.duplicateFile(entry)
                    }
                    menuRow(
                        title: isBookmarked ? "Remove bookmark" : "Bookmark...",
                        systemImage: isBookmarked ? "bookmark.fill" : "bookmark"
                    ) {
                        onDismiss()
                        store.toggleBookmark(for: entry.path)
                    }
                    if entry.kind == "markdown" {
                        menuRow(title: "Merge file with...", systemImage: "arrow.triangle.merge") {
                            onDismiss()
                            store.pendingMergeSourceFile = entry
                        }
                    }

                    menuDivider

                    menuRow(title: "Open version history", systemImage: "clock.arrow.circlepath") {
                        onDismiss()
                        store.errorMessage = "Version history requires Obsidian Sync or File recovery and is not available in local vaults yet."
                    }
                    menuRow(
                        title: "Copy path",
                        systemImage: "list.clipboard",
                        trailingSystemImage: "chevron.right"
                    ) {
                        withAnimation(.easeInOut(duration: 0.16)) {
                            showingCopyPathSubmenu = true
                        }
                    }

                    menuDivider

                    menuRow(title: "Share", systemImage: "arrow.up.right.square") {
                        onDismiss()
                        store.pendingShareFile = entry
                    }
                }
            }
            .frame(width: cardWidth)
            .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 20, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: 20, style: .continuous)
                    .stroke(Color.primary.opacity(0.14), lineWidth: 0.6)
            )
            .shadow(color: Color.black.opacity(0.38), radius: 22, y: 10)
            .background(
                GeometryReader { cardGeo in
                    Color.clear
                        .onAppear { cardHeight = cardGeo.size.height }
                        .onChange(of: cardGeo.size.height) { nextHeight in
                            cardHeight = nextHeight
                        }
                }
            )
            .offset(x: resolvedOrigin.x, y: resolvedOrigin.y)
        }
        .transition(.opacity.combined(with: .scale(scale: 0.94, anchor: .topTrailing)))
    }

    private var menuDivider: some View {
        Divider()
            .opacity(0.45)
            .padding(.vertical, 1)
    }

    private func quickActionButton(
        title: String,
        systemImage: String,
        tint: Color,
        action: @escaping () -> Void
    ) -> some View {
        Button(action: action) {
            VStack(spacing: 4) {
                Image(systemName: systemImage)
                    .font(.system(size: 16, weight: .regular))
                Text(title)
                    .font(.caption)
            }
            .foregroundStyle(tint)
            .frame(maxWidth: .infinity)
            .padding(.vertical, 7)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    private func menuRow(
        title: String,
        systemImage: String,
        trailingSystemImage: String? = nil,
        action: @escaping () -> Void
    ) -> some View {
        Button(action: action) {
            HStack(spacing: 12) {
                Image(systemName: systemImage)
                    .font(.system(size: 15, weight: .regular))
                    .foregroundStyle(.secondary)
                    .frame(width: 18)
                Text(title)
                    .font(.subheadline)
                    .foregroundStyle(.primary)
                Spacer()
                if let trailingSystemImage {
                    Image(systemName: trailingSystemImage)
                        .font(.caption2.weight(.semibold))
                        .foregroundStyle(.secondary)
                }
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 9.5)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    private func flashCopiedAndDismiss(_ message: String) {
        copiedFeedback = message
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.35) {
            onDismiss()
        }
    }
}

struct MoveFileSheet: View {
    @ObservedObject var store: VaultStore
    let entry: FileEntry
    @Environment(\.dismiss) private var dismiss
    @State private var filterText = ""

    private var destinationFolders: [String] {
        let existing = store.listing?.folders ?? []
        let filtered = filterText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
            ? existing
            : existing.filter { $0.localizedCaseInsensitiveContains(filterText) }
        return [""] + filtered
    }

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Color.clear.frame(width: 56, height: 1)
                Spacer()
                Text("Move \"\(entry.name)\"")
                    .font(.headline)
                    .lineLimit(1)
                Spacer()
                Button("Cancel") { dismiss() }
                    .foregroundStyle(store.resolvedAccentColor)
                    .frame(width: 56, alignment: .trailing)
            }
            .padding(.horizontal, 16)
            .padding(.top, 16)
            .padding(.bottom, 12)

            HStack(spacing: 8) {
                Image(systemName: "magnifyingglass")
                    .foregroundStyle(.secondary)
                TextField("Filter folders...", text: $filterText)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 10)
            .background(Color(.tertiarySystemFill), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
            .padding(.horizontal, 16)
            .padding(.bottom, 10)

            Divider()

            ScrollView {
                LazyVStack(spacing: 0) {
                    ForEach(destinationFolders, id: \.self) { folder in
                        let isCurrent = folder.caseInsensitiveCompare(entry.parentFolder) == .orderedSame
                        Button {
                            store.moveFile(entry, destinationFolder: folder)
                            dismiss()
                        } label: {
                            HStack(spacing: 12) {
                                Image(systemName: "folder")
                                    .foregroundStyle(.secondary)
                                Text(folder.isEmpty ? "/ (Vault root)" : folder)
                                    .foregroundStyle(.primary)
                                Spacer()
                                if isCurrent {
                                    Text("Current")
                                        .font(.caption)
                                        .foregroundStyle(.secondary)
                                }
                            }
                            .padding(.horizontal, 16)
                            .padding(.vertical, 12)
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .disabled(isCurrent)
                        Divider().padding(.leading, 16)
                    }
                }
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Color(.systemBackground).ignoresSafeArea())
    }
}

struct MergeNoteSheet: View {
    @ObservedObject var store: VaultStore
    let sourceEntry: FileEntry
    @Environment(\.dismiss) private var dismiss
    @State private var filterText = ""

    private var candidateNotes: [FileEntry] {
        let all = (store.listing?.files ?? []).filter {
            $0.kind == "markdown" &&
                $0.path.caseInsensitiveCompare(sourceEntry.path) != .orderedSame
        }
        let trimmed = filterText.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return all }
        return all.filter { $0.path.localizedCaseInsensitiveContains(trimmed) }
    }

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Color.clear.frame(width: 56, height: 1)
                Spacer()
                Text("Merge into note")
                    .font(.headline)
                Spacer()
                Button("Cancel") { dismiss() }
                    .foregroundStyle(store.resolvedAccentColor)
                    .frame(width: 56, alignment: .trailing)
            }
            .padding(.horizontal, 16)
            .padding(.top, 16)
            .padding(.bottom, 12)

            HStack(spacing: 8) {
                Image(systemName: "magnifyingglass")
                    .foregroundStyle(.secondary)
                TextField("Choose target note...", text: $filterText)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 10)
            .background(Color(.tertiarySystemFill), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
            .padding(.horizontal, 16)
            .padding(.bottom, 10)

            Divider()

            ScrollView {
                LazyVStack(spacing: 0) {
                    if candidateNotes.isEmpty {
                        Text("No other notes available to merge into.")
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .padding(16)
                    } else {
                        ForEach(candidateNotes) { target in
                            Button {
                                store.mergeFile(sourceEntry, into: target.path)
                                dismiss()
                            } label: {
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(MarkdownDocumentHTML.displayTitle(for: target.path))
                                        .foregroundStyle(.primary)
                                        .fontWeight(.medium)
                                    Text(target.path)
                                        .font(.caption)
                                        .foregroundStyle(.secondary)
                                }
                                .frame(maxWidth: .infinity, alignment: .leading)
                                .padding(.horizontal, 16)
                                .padding(.vertical, 11)
                                .contentShape(Rectangle())
                            }
                            .buttonStyle(.plain)
                            Divider().padding(.leading, 16)
                        }
                    }
                }
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Color(.systemBackground).ignoresSafeArea())
    }
}

struct ShareActivitySheet: UIViewControllerRepresentable {
    let activityItems: [Any]

    func makeUIViewController(context: Context) -> UIActivityViewController {
        UIActivityViewController(activityItems: activityItems, applicationActivities: nil)
    }

    func updateUIViewController(_ uiViewController: UIActivityViewController, context: Context) {}
}
