import SwiftUI

extension MobileSettings {
    var hashToken: Int {
        var hasher = Hasher()
        hasher.combine(theme)
        hasher.combine(cssTheme)
        hasher.combine(accentColor)
        hasher.combine(baseFontSize)
        hasher.combine(enabledCssSnippets)
        hasher.combine(readableLineLength)
        hasher.combine(strictLineBreaks)
        hasher.combine(showInlineTitle)
        hasher.combine(propertiesInDocument)
        return hasher.finalize()
    }

    var preferredSwiftUIColorScheme: ColorScheme? {
        switch theme {
        case "moonstone":
            return .light
        case "obsidian":
            return .dark
        default:
            return nil
        }
    }

    var swiftUIAccentColor: Color {
        if let hex = accentColor, let parsed = Color(hexString: hex) {
            return parsed
        }
        return Color(red: 1.0, green: 0.341, blue: 0.129)
    }
}

extension Color {
    init?(hexString: String) {
        let cleaned = hexString.trimmingCharacters(in: .whitespacesAndNewlines)
            .replacingOccurrences(of: "#", with: "")
        guard cleaned.count == 6 || cleaned.count == 3 else { return nil }
        let expanded: String
        if cleaned.count == 3 {
            expanded = cleaned.map { "\($0)\($0)" }.joined()
        } else {
            expanded = cleaned
        }
        guard let value = UInt64(expanded, radix: 16) else { return nil }
        let r = Double((value >> 16) & 0xFF) / 255.0
        let g = Double((value >> 8) & 0xFF) / 255.0
        let b = Double(value & 0xFF) / 255.0
        self.init(red: r, green: g, blue: b)
    }

    var hexString: String? {
        guard let components = UIColor(self).cgColor.components else { return nil }
        let r = Int(((components.count > 0 ? components[0] : 0) * 255).rounded())
        let g = Int(((components.count > 1 ? components[1] : components[0]) * 255).rounded())
        let b = Int(((components.count > 2 ? components[2] : components[0]) * 255).rounded())
        return String(format: "#%02x%02x%02x", min(255, max(0, r)), min(255, max(0, g)), min(255, max(0, b)))
    }
}

private enum SettingsCategory: String, Hashable, Identifiable {
    case general = "General"
    case appearance = "Appearance"
    case appearanceSnippets = "CSS snippets"
    case interface = "Interface"
    case interfaceNavigation = "Navigation"
    case interfaceEditorToolbar = "Editor toolbar"
    case interfaceEditorCommands = "Editor commands"
    case interfacePullDownCommand = "Pull-down command"
    case editor = "Editor"
    case filesAndLinks = "Files and links"
    case filesExcludedFilters = "Excluded files"
    case keychain = "Keychain"
    case corePlugins = "Core plugins"
    case communityPlugins = "Community plugins"
    case pluginBacklinks = "Backlinks"
    case pluginCanvas = "Canvas"
    case pluginCommandPalette = "Command palette"
    case pluginDailyNotes = "Daily notes"
    case pluginFileRecovery = "File recovery"
    case pluginNoteComposer = "Note composer"
    case pluginPagePreview = "Page preview"
    case pluginQuickSwitcher = "Quick switcher"
    case pluginSync = "Sync"
    case pluginTemplates = "Templates"

    var id: String { rawValue }
}

private struct SettingsRowDescriptor: Identifiable {
    let category: SettingsCategory
    let title: String
    let systemImage: String
    let keywords: String

    var id: String { category.id }
}

struct SettingsSheetView: View {
    @ObservedObject var store: VaultStore
    @Environment(\.dismiss) private var dismiss
    @State private var searchText = ""

    private let accentPresets: [(name: String, hex: String)] = [
        ("Scoria Orange", "#ff5721"),
        ("Clast Red", "#ca2b27"),
        ("Sienna", "#a6462c"),
        ("Cobalt", "#3b82f6"),
        ("Violet", "#8b5cf6"),
        ("Emerald", "#10b981"),
    ]

    private let optionRows: [SettingsRowDescriptor] = [
        SettingsRowDescriptor(
            category: .general,
            title: "General",
            systemImage: "person.circle",
            keywords: "language version vault config about"
        ),
        SettingsRowDescriptor(
            category: .appearance,
            title: "Appearance",
            systemImage: "paintpalette",
            keywords: "theme dark light accent font size css snippet"
        ),
        SettingsRowDescriptor(
            category: .interface,
            title: "Interface",
            systemImage: "iphone",
            keywords: "inline title properties readable line"
        ),
        SettingsRowDescriptor(
            category: .editor,
            title: "Editor",
            systemImage: "pencil.line",
            keywords: "tabs indent tab size strict line breaks default view"
        ),
        SettingsRowDescriptor(
            category: .filesAndLinks,
            title: "Files and links",
            systemImage: "folder.badge.gearshape",
            keywords: "files links markdown wikilinks config"
        ),
        SettingsRowDescriptor(
            category: .keychain,
            title: "Keychain",
            systemImage: "key",
            keywords: "credentials secrets passwords"
        ),
        SettingsRowDescriptor(
            category: .corePlugins,
            title: "Core plugins",
            systemImage: "square.stack.3d.up",
            keywords: "plugins built-in core"
        ),
        SettingsRowDescriptor(
            category: .communityPlugins,
            title: "Community plugins",
            systemImage: "puzzlepiece.extension",
            keywords: "community third party plugins"
        ),
    ]

    private let corePluginRows: [SettingsRowDescriptor] = [
        SettingsRowDescriptor(
            category: .pluginBacklinks,
            title: "Backlinks",
            systemImage: "link",
            keywords: "backlinks linked mentions"
        ),
        SettingsRowDescriptor(
            category: .pluginCanvas,
            title: "Canvas",
            systemImage: "square.grid.2x2",
            keywords: "canvas cards"
        ),
        SettingsRowDescriptor(
            category: .pluginCommandPalette,
            title: "Command palette",
            systemImage: "terminal",
            keywords: "command palette pinned swipe"
        ),
        SettingsRowDescriptor(
            category: .pluginDailyNotes,
            title: "Daily notes",
            systemImage: "calendar",
            keywords: "daily notes journal"
        ),
        SettingsRowDescriptor(
            category: .pluginFileRecovery,
            title: "File recovery",
            systemImage: "clock.arrow.circlepath",
            keywords: "history snapshot recovery"
        ),
        SettingsRowDescriptor(
            category: .pluginNoteComposer,
            title: "Note composer",
            systemImage: "arrow.triangle.merge",
            keywords: "merge notes composer"
        ),
        SettingsRowDescriptor(
            category: .pluginPagePreview,
            title: "Page preview",
            systemImage: "viewfinder",
            keywords: "hover preview"
        ),
        SettingsRowDescriptor(
            category: .pluginQuickSwitcher,
            title: "Quick switcher",
            systemImage: "doc.text.magnifyingglass",
            keywords: "quick switcher jump note"
        ),
        SettingsRowDescriptor(
            category: .pluginSync,
            title: "Sync",
            systemImage: "arrow.triangle.2.circlepath",
            keywords: "sync cloud"
        ),
        SettingsRowDescriptor(
            category: .pluginTemplates,
            title: "Templates",
            systemImage: "doc.on.doc",
            keywords: "templates insert"
        ),
    ]

    private var filteredOptionRows: [SettingsRowDescriptor] {
        filterRows(optionRows)
    }

    private var filteredCorePluginRows: [SettingsRowDescriptor] {
        filterRows(corePluginRows)
    }

    private func filterRows(_ rows: [SettingsRowDescriptor]) -> [SettingsRowDescriptor] {
        let q = searchText.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !q.isEmpty else { return rows }
        return rows.filter {
            $0.title.localizedCaseInsensitiveContains(q)
                || $0.keywords.localizedCaseInsensitiveContains(q)
        }
    }

    var body: some View {
        NavigationStack {
            ZStack(alignment: .bottom) {
                Color(.systemBackground).ignoresSafeArea()

                ScrollView {
                    VStack(alignment: .leading, spacing: 22) {
                        if !filteredOptionRows.isEmpty {
                            settingsSection(title: "Options", rows: filteredOptionRows)
                        }

                        if !filteredCorePluginRows.isEmpty {
                            settingsSection(title: "Core plugins", rows: filteredCorePluginRows)
                        }

                        if filteredOptionRows.isEmpty && filteredCorePluginRows.isEmpty {
                            Text("No matching settings.")
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                                .frame(maxWidth: .infinity, alignment: .center)
                                .padding(.top, 36)
                        }
                    }
                    .padding(.horizontal, 16)
                    .padding(.top, 64)
                    .padding(.bottom, 92)
                }

                VStack {
                    ZStack {
                        Text("Settings")
                            .font(.headline.weight(.semibold))
                            .foregroundStyle(.primary)

                        HStack {
                            Spacer()
                            Button {
                                dismiss()
                            } label: {
                                Image(systemName: "xmark")
                                    .font(.system(size: 16, weight: .medium))
                                    .foregroundStyle(.primary)
                                    .frame(width: 40, height: 40)
                                    .background(
                                        Color(.secondarySystemBackground).opacity(0.92),
                                        in: Circle()
                                    )
                                    .overlay(
                                        Circle().stroke(Color.primary.opacity(0.12), lineWidth: 0.75)
                                    )
                            }
                            .buttonStyle(.plain)
                            .accessibilityLabel("Close settings")
                        }
                    }
                    .padding(.horizontal, 16)
                    .padding(.top, 10)
                    .padding(.bottom, 14)
                    .background(
                        LinearGradient(
                            stops: [
                                .init(color: Color(.systemBackground), location: 0.0),
                                .init(color: Color(.systemBackground).opacity(0.92), location: 0.72),
                                .init(color: Color(.systemBackground).opacity(0.0), location: 1.0),
                            ],
                            startPoint: .top,
                            endPoint: .bottom
                        )
                        .ignoresSafeArea(edges: .top)
                    )

                    Spacer()
                }
                .allowsHitTesting(true)

                HStack(spacing: 8) {
                    Image(systemName: "magnifyingglass")
                        .font(.system(size: 16, weight: .medium))
                        .foregroundStyle(.secondary)
                    TextField("Search settings...", text: $searchText)
                        .font(.body)
                        .foregroundStyle(.primary)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                    if !searchText.isEmpty {
                        Button {
                            searchText = ""
                        } label: {
                            Image(systemName: "xmark.circle.fill")
                                .foregroundStyle(.secondary)
                        }
                    }
                }
                .padding(.horizontal, 14)
                .frame(height: 46)
                .background(Color(.secondarySystemBackground).opacity(0.96), in: Capsule())
                .overlay(Capsule().stroke(Color.primary.opacity(0.14), lineWidth: 0.75))
                .shadow(color: Color.black.opacity(0.22), radius: 12, y: 4)
                .padding(.horizontal, 16)
                .padding(.bottom, 12)
            }
            .toolbar(.hidden, for: .navigationBar)
            .navigationDestination(for: SettingsCategory.self) { category in
                SettingsDetailView(
                    store: store,
                    category: category,
                    accentPresets: accentPresets,
                    corePluginRows: corePluginRows,
                    onCloseSheet: { dismiss() }
                )
            }
        }
    }

    private func settingsSection(title: String, rows: [SettingsRowDescriptor]) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(title)
                .font(.subheadline.weight(.medium))
                .foregroundStyle(.secondary)
                .padding(.horizontal, 8)

            VStack(spacing: 0) {
                ForEach(Array(rows.enumerated()), id: \.element.id) { index, row in
                    NavigationLink(value: row.category) {
                        HStack(spacing: 14) {
                            Image(systemName: row.systemImage)
                                .font(.system(size: 17, weight: .regular))
                                .foregroundStyle(.secondary)
                                .frame(width: 24)
                            Text(row.title)
                                .font(.body)
                                .foregroundStyle(.primary)
                            Spacer()
                            Image(systemName: "chevron.right")
                                .font(.system(size: 13, weight: .semibold))
                                .foregroundStyle(.tertiary)
                        }
                        .padding(.horizontal, 16)
                        .padding(.vertical, 14)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)

                    if index < rows.count - 1 {
                        Divider()
                            .opacity(0.45)
                            .padding(.leading, 54)
                    }
                }
            }
            .background(
                RoundedRectangle(cornerRadius: 22, style: .continuous)
                    .fill(Color(.secondarySystemBackground))
            )
            .overlay(
                RoundedRectangle(cornerRadius: 22, style: .continuous)
                    .stroke(Color.primary.opacity(0.08), lineWidth: 0.75)
            )
        }
    }
}

private struct SettingsDetailView: View {
    @ObservedObject var store: VaultStore
    let category: SettingsCategory
    let accentPresets: [(name: String, hex: String)]
    let corePluginRows: [SettingsRowDescriptor]
    let onCloseSheet: () -> Void

    @Environment(\.dismiss) private var popDetail
    @Environment(\.openURL) private var openURL
    @State private var showingThemesManageInfo = false
    @State private var editingFontKind: FontSettingKind?
    @State private var fontDraftText = ""
    @State private var pluginSearchText = ""
    @State private var newIgnoreFilterText = ""
    @State private var pagePreviewFilterText = ""
    @State private var showingFileRecoveryInfo = false

    @AppStorage("scoria.mobile.defaultFileToOpen") private var defaultFileToOpen = "last"
    @AppStorage("scoria.mobile.defaultNoteTemplate") private var defaultNoteTemplate = ""
    @AppStorage("scoria.mobile.deleteAttachmentsMode") private var deleteAttachmentsMode = "ask"
    @AppStorage("scoria.mobile.allowUriCallbacks") private var allowUriCallbacks = false
    @AppStorage("scoria.mobile.backlinksInDocument") private var backlinksInDocument = false
    @AppStorage("scoria.mobile.dailyNoteDateFormat") private var dailyNoteDateFormat = "YYYY-MM-DD"
    @AppStorage("scoria.mobile.dailyNoteCustomFormat") private var dailyNoteCustomFormat = "YYYY-MM-DD"
    @AppStorage("scoria.mobile.dailyNoteFolder") private var dailyNoteFolder = ""
    @AppStorage("scoria.mobile.dailyNoteTemplate") private var dailyNoteTemplate = ""
    @AppStorage("scoria.mobile.templatesFolder") private var templatesFolder = ""
    @AppStorage("scoria.mobile.templatesDateFormat") private var templatesDateFormat = "YYYY-MM-DD"
    @AppStorage("scoria.mobile.templatesTimeFormat") private var templatesTimeFormat = "HH:mm"
    @AppStorage("scoria.mobile.fileRecoveryInterval") private var fileRecoveryInterval = "5"
    @AppStorage("scoria.mobile.fileRecoveryHistoryDays") private var fileRecoveryHistoryDays = "7"
    @AppStorage("scoria.mobile.noteComposerExtractMode") private var noteComposerExtractMode = "link"
    @AppStorage("scoria.mobile.noteComposerTemplate") private var noteComposerTemplate = ""
    @AppStorage("scoria.mobile.quickSwitcherExistingOnly") private var quickSwitcherExistingOnly = false
    @AppStorage("scoria.mobile.quickSwitcherShowAttachments") private var quickSwitcherShowAttachments = true
    @AppStorage("scoria.mobile.canvasNewFileLocation") private var canvasNewFileLocation = "root"
    @AppStorage("scoria.mobile.canvasWheelBehavior") private var canvasWheelBehavior = "pan"
    @AppStorage("scoria.mobile.canvasDragBehavior") private var canvasDragBehavior = "menu"
    @AppStorage("scoria.mobile.canvasShowCardNames") private var canvasShowCardNames = "always"
    @AppStorage("scoria.mobile.canvasSnapToGrid") private var canvasSnapToGrid = true
    @AppStorage("scoria.mobile.canvasSnapToObjects") private var canvasSnapToObjects = true
    @AppStorage("scoria.mobile.canvasHideThresholdPercent") private var canvasHideThresholdPercent = 100.0

    private enum FontSettingKind: String, Identifiable {
        case interfaceFont = "Interface font"
        case textFont = "Text font"
        case monospaceFont = "Monospace font"
        var id: String { rawValue }
    }

    private var appVersionLabel: String {
        let short = Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? ScoriaBridge.version
        let build = Bundle.main.infoDictionary?["CFBundleVersion"] as? String
        if let build, !build.isEmpty, build != short {
            return "Version \(short) (\(build))"
        }
        return "Version \(short)"
    }

    var body: some View {
        ZStack(alignment: .top) {
            Color(.systemBackground).ignoresSafeArea()

            ScrollView {
                VStack(alignment: .leading, spacing: 22) {
                    detailContent
                }
                .padding(.horizontal, 16)
                .padding(.top, 66)
                .padding(.bottom, 32)
            }

            ZStack {
                Text(category.rawValue)
                    .font(.headline.weight(.semibold))
                    .foregroundStyle(.primary)

                HStack {
                    Button {
                        popDetail()
                    } label: {
                        Image(systemName: "chevron.left")
                            .font(.system(size: 16, weight: .semibold))
                            .foregroundStyle(.primary)
                            .frame(width: 40, height: 40)
                            .background(Color(.secondarySystemBackground).opacity(0.92), in: Circle())
                            .overlay(Circle().stroke(Color.primary.opacity(0.12), lineWidth: 0.75))
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Back")

                    Spacer()

                    Button(action: onCloseSheet) {
                        Image(systemName: "xmark")
                            .font(.system(size: 16, weight: .medium))
                            .foregroundStyle(.primary)
                            .frame(width: 40, height: 40)
                            .background(Color(.secondarySystemBackground).opacity(0.92), in: Circle())
                            .overlay(Circle().stroke(Color.primary.opacity(0.12), lineWidth: 0.75))
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Close settings")
                }
            }
            .padding(.horizontal, 16)
            .padding(.top, 10)
            .padding(.bottom, 14)
            .background(
                LinearGradient(
                    stops: [
                        .init(color: Color(.systemBackground), location: 0.0),
                        .init(color: Color(.systemBackground).opacity(0.92), location: 0.72),
                        .init(color: Color(.systemBackground).opacity(0.0), location: 1.0),
                    ],
                    startPoint: .top,
                    endPoint: .bottom
                )
                .ignoresSafeArea(edges: .top)
            )
        }
        .toolbar(.hidden, for: .navigationBar)
        .alert("Manage themes", isPresented: $showingThemesManageInfo) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(
                store.settings?.availableThemes.isEmpty == false
                    ? "Installed themes appear in the dropdown menu. Place Obsidian theme folders under .obsidian/themes/."
                    : "No community themes installed yet. Place Obsidian theme folders under .obsidian/themes/ to use them here."
            )
        }
        .alert(
            editingFontKind?.rawValue ?? "Font",
            isPresented: Binding(
                get: { editingFontKind != nil },
                set: { if !$0 { editingFontKind = nil } }
            ),
            presenting: editingFontKind
        ) { kind in
            TextField("Font family name(s)", text: $fontDraftText)
            Button("Reset") {
                applyFontFamily("", for: kind)
            }
            Button("Cancel", role: .cancel) {}
            Button("Save") {
                applyFontFamily(fontDraftText, for: kind)
            }
        } message: { kind in
            Text("Enter a comma-separated font family list for \(kind.rawValue.lowercased()), or reset to default.")
        }
    }

    private func applyFontFamily(_ raw: String, for kind: FontSettingKind) {
        switch kind {
        case .interfaceFont:
            store.applySettingsPatch(SettingsPatch(interfaceFontFamily: raw))
        case .textFont:
            store.applySettingsPatch(SettingsPatch(textFontFamily: raw))
        case .monospaceFont:
            store.applySettingsPatch(SettingsPatch(monospaceFontFamily: raw))
        }
    }

    @ViewBuilder
    private var detailContent: some View {
        switch category {
        case .general:
            settingsCard {
                Text(appVersionLabel)
                    .font(.body)
                    .foregroundStyle(.primary)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(16)

                cardDivider

                VStack(alignment: .leading, spacing: 12) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("Language")
                            .font(.body)
                            .foregroundStyle(.primary)
                        Text("Change the display language.")
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                    }

                    Menu {
                        ForEach(AppLanguage.allCases) { lang in
                            Button {
                                store.setLanguage(lang)
                            } label: {
                                if store.selectedLanguage == lang {
                                    Label(lang.displayName, systemImage: "checkmark")
                                } else {
                                    Text(lang.displayName)
                                }
                            }
                        }
                    } label: {
                        pillDropdownLabel(title: store.selectedLanguage.displayName)
                    }
                    .buttonStyle(.plain)
                }
                .padding(16)

                cardDivider

                VStack(alignment: .leading, spacing: 12) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("Help")
                            .font(.body)
                            .foregroundStyle(.primary)
                        Text("Learn how to use Scoria and get help from the community.")
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                    }

                    Button {
                        if let url = URL(string: "https://github.com/MarsLuay/Scoria") {
                            openURL(url)
                        }
                    } label: {
                        Text("Open")
                            .font(.body.weight(.medium))
                            .foregroundStyle(.primary)
                            .frame(maxWidth: .infinity)
                            .frame(height: 44)
                            .background(
                                Color(.tertiarySystemFill),
                                in: RoundedRectangle(cornerRadius: 14, style: .continuous)
                            )
                    }
                    .buttonStyle(.plain)
                }
                .padding(16)
            }

            sectionHeader("Formats")

            settingsCard {
                VStack(alignment: .leading, spacing: 12) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("Date format")
                            .font(.body)
                            .foregroundStyle(.primary)
                        Text("Choose how dates are displayed throughout the app.")
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                    }

                    Menu {
                        ForEach(AppDateFormat.allCases) { format in
                            Button {
                                store.setDateFormat(format)
                            } label: {
                                if store.dateFormat == format {
                                    Label(format.displayName, systemImage: "checkmark")
                                } else {
                                    Text(format.displayName)
                                }
                            }
                        }
                    } label: {
                        pillDropdownLabel(title: store.dateFormat.displayName)
                    }
                    .buttonStyle(.plain)
                }
                .padding(16)

                cardDivider

                Toggle(
                    "24-hour time",
                    isOn: Binding(
                        get: { store.use24HourTime },
                        set: { store.setUse24HourTime($0) }
                    )
                )
                .tint(store.resolvedAccentColor)
                .padding(.horizontal, 16)
                .padding(.vertical, 13)
            }

            sectionHeader("Advanced")

            settingsCard {
                HStack(alignment: .center, spacing: 12) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("Notify if startup takes longer than expected")
                            .font(.body)
                            .foregroundStyle(.primary)
                        Text("Diagnose issues with your app by seeing what is causing the app to load slowly.")
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                    }

                    Spacer(minLength: 6)

                    Image(systemName: "timer")
                        .font(.system(size: 16))
                        .foregroundStyle(.secondary)

                    Toggle(
                        "",
                        isOn: Binding(
                            get: { store.notifySlowStartup },
                            set: { store.setNotifySlowStartup($0) }
                        )
                    )
                    .labelsHidden()
                    .tint(store.resolvedAccentColor)
                }
                .padding(16)
            }

        case .appearance:
            if let s = store.settings {
                settingsCard {
                    VStack(alignment: .leading, spacing: 12) {
                        VStack(alignment: .leading, spacing: 4) {
                            Text("Base color scheme")
                                .font(.body)
                            Text("Choose Scoria's default color scheme.")
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                        }
                        Menu {
                            Button("Adapt to system") { store.applySettingsPatch(SettingsPatch(theme: "system")) }
                            Button("Light") { store.applySettingsPatch(SettingsPatch(theme: "moonstone")) }
                            Button("Dark") { store.applySettingsPatch(SettingsPatch(theme: "obsidian")) }
                        } label: {
                            pillDropdownLabel(
                                title: s.theme == "moonstone" ? "Light" : (s.theme == "obsidian" ? "Dark" : "Adapt to system")
                            )
                        }
                        .buttonStyle(.plain)
                    }
                    .padding(16)

                    cardDivider

                    HStack(alignment: .center, spacing: 12) {
                        VStack(alignment: .leading, spacing: 4) {
                            Text("Accent color")
                                .font(.body)
                            Text("Choose the accent color used throughout the app.")
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                        }

                        Spacer(minLength: 8)

                        Button {
                            store.applySettingsPatch(SettingsPatch(accentColor: ""))
                        } label: {
                            Image(systemName: "arrow.counterclockwise")
                                .font(.system(size: 16, weight: .medium))
                                .foregroundStyle(.secondary)
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel("Reset accent color")

                        ColorPicker(
                            "",
                            selection: Binding(
                                get: { store.resolvedAccentColor },
                                set: { next in
                                    if let hex = next.hexString {
                                        store.applySettingsPatch(SettingsPatch(accentColor: hex))
                                    }
                                }
                            ),
                            supportsOpacity: false
                        )
                        .labelsHidden()
                        .scaleEffect(1.12)
                    }
                    .padding(16)

                    cardDivider

                    VStack(alignment: .leading, spacing: 12) {
                        VStack(alignment: .leading, spacing: 4) {
                            Text("Themes")
                                .font(.body)
                            Text("Manage installed themes and browse community themes.")
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                        }
                        HStack(spacing: 10) {
                            Menu {
                                Button("Default") { store.applySettingsPatch(SettingsPatch(cssTheme: "")) }
                                ForEach(s.availableThemes, id: \.self) { name in
                                    Button(name) { store.applySettingsPatch(SettingsPatch(cssTheme: name)) }
                                }
                            } label: {
                                pillDropdownLabel(title: s.cssTheme ?? "Default")
                            }
                            .buttonStyle(.plain)
                            .frame(maxWidth: .infinity)

                            Button {
                                showingThemesManageInfo = true
                            } label: {
                                Text("Manage")
                                    .font(.body.weight(.medium))
                                    .foregroundStyle(.primary)
                                    .frame(maxWidth: .infinity)
                                    .frame(height: 44)
                                    .background(
                                        Color(.tertiarySystemFill),
                                        in: RoundedRectangle(cornerRadius: 14, style: .continuous)
                                    )
                            }
                            .buttonStyle(.plain)
                        }
                    }
                    .padding(16)

                    cardDivider

                    VStack(alignment: .leading, spacing: 4) {
                        Text("Current community themes")
                            .font(.body)
                        Text(
                            s.availableThemes.count == 1
                                ? "You currently have 1 theme installed."
                                : "You currently have \(s.availableThemes.count) themes installed."
                        )
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(16)

                    cardDivider

                    NavigationLink(value: SettingsCategory.appearanceSnippets) {
                        HStack(alignment: .center, spacing: 12) {
                            VStack(alignment: .leading, spacing: 4) {
                                Text("CSS snippets")
                                    .font(.body)
                                    .foregroundStyle(.primary)
                                Text("Manage your collection of CSS files for tweaking the app's appearance.")
                                    .font(.subheadline)
                                    .foregroundStyle(.secondary)
                            }
                            Spacer(minLength: 8)
                            Text("\(s.enabledCssSnippets.count) enabled")
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                            Image(systemName: "chevron.right")
                                .font(.system(size: 13, weight: .semibold))
                                .foregroundStyle(.tertiary)
                        }
                        .padding(16)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                }

                sectionHeader("Font")

                settingsCard {
                    fontNavigationRow(
                        title: "Interface font",
                        subtitle: "Set base font for all of Scoria.",
                        current: s.interfaceFontFamily
                    ) {
                        fontDraftText = s.interfaceFontFamily ?? ""
                        editingFontKind = .interfaceFont
                    }

                    cardDivider

                    fontNavigationRow(
                        title: "Text font",
                        subtitle: "Set font for editing and reading views.",
                        current: s.textFontFamily
                    ) {
                        fontDraftText = s.textFontFamily ?? ""
                        editingFontKind = .textFont
                    }

                    cardDivider

                    fontNavigationRow(
                        title: "Monospace font",
                        subtitle: "Set font for places like code blocks and frontmatter.",
                        current: s.monospaceFontFamily
                    ) {
                        fontDraftText = s.monospaceFontFamily ?? ""
                        editingFontKind = .monospaceFont
                    }

                    cardDivider

                    HStack(alignment: .center, spacing: 10) {
                        VStack(alignment: .leading, spacing: 4) {
                            Text("Font size")
                                .font(.body)
                            Text("Font size in pixels that affects editing and reading views.")
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                        }

                        Spacer(minLength: 6)

                        Button {
                            store.applySettingsPatch(SettingsPatch(baseFontSize: 16))
                        } label: {
                            Image(systemName: "arrow.counterclockwise")
                                .font(.system(size: 15, weight: .medium))
                                .foregroundStyle(.secondary)
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel("Reset font size")

                        Text("\(s.baseFontSize)")
                            .font(.body)
                            .monospacedDigit()
                            .frame(minWidth: 24, alignment: .trailing)

                        capsuleStepper(
                            canDecrement: s.baseFontSize > 12,
                            canIncrement: s.baseFontSize < 28,
                            onDecrement: { store.applySettingsPatch(SettingsPatch(baseFontSize: s.baseFontSize - 1)) },
                            onIncrement: { store.applySettingsPatch(SettingsPatch(baseFontSize: s.baseFontSize + 1)) }
                        )
                    }
                    .padding(16)

                    cardDivider

                    descriptionToggleRow(
                        title: "Quick font size adjustment",
                        subtitle: "Adjust the font size using Ctrl + Scroll, or using the trackpad pinch-zoom gesture.",
                        isOn: Binding(
                            get: { s.baseFontSizeAction },
                            set: { store.applySettingsPatch(SettingsPatch(baseFontSizeAction: $0)) }
                        )
                    )
                }
            } else {
                emptyVaultCard("Open a vault to configure appearance settings.")
            }

        case .appearanceSnippets:
            if let s = store.settings {
                if s.availableSnippets.isEmpty {
                    emptyVaultCard("No CSS snippets found. Add .css files to .obsidian/snippets/ to toggle them here.")
                } else {
                    settingsCard {
                        ForEach(Array(s.availableSnippets.enumerated()), id: \.element) { index, snippet in
                            Toggle(
                                snippet,
                                isOn: Binding(
                                    get: { s.enabledCssSnippets.contains(snippet) },
                                    set: { enabled in
                                        var updated = s.enabledCssSnippets
                                        if enabled {
                                            if !updated.contains(snippet) {
                                                updated.append(snippet)
                                            }
                                        } else {
                                            updated.removeAll { $0 == snippet }
                                        }
                                        store.applySettingsPatch(SettingsPatch(enabledCssSnippets: updated))
                                    }
                                )
                            )
                            .tint(store.resolvedAccentColor)
                            .padding(.horizontal, 16)
                            .padding(.vertical, 13)

                            if index < s.availableSnippets.count - 1 {
                                cardDivider
                            }
                        }
                    }
                }
            } else {
                emptyVaultCard("Open a vault to manage CSS snippets.")
            }

        case .interface:
            settingsCard {
                descriptionToggleRow(
                    title: "Native interface",
                    subtitle: "Use iOS buttons, menus, and search fields. They will not be affected by your theme.",
                    isOn: Binding(
                        get: { store.nativeInterface },
                        set: { store.setNativeInterface($0) }
                    )
                )

                cardDivider

                descriptionToggleRow(
                    title: "Full screen",
                    subtitle: "Automatically hide interface elements while reading.",
                    isOn: Binding(
                        get: { store.fullScreenMode },
                        set: { store.setFullScreenMode($0) }
                    )
                )
            }

            sectionHeader("Controls")

            settingsCard {
                disclosureDescriptionRow(
                    title: "Navigation",
                    subtitle: "Choose the buttons along the bottom of the screen.",
                    destination: .interfaceNavigation
                )

                cardDivider

                disclosureDescriptionRow(
                    title: "Editor toolbar",
                    subtitle: "Choose the buttons above the keyboard.",
                    destination: .interfaceEditorToolbar
                )

                cardDivider

                disclosureDescriptionRow(
                    title: "Editor commands",
                    subtitle: "Manage toolbar options",
                    destination: .interfaceEditorCommands
                )

                cardDivider

                VStack(alignment: .leading, spacing: 12) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("Pull-down command")
                            .font(.body)
                        Text("Configure which command to trigger when pulling down from the top. The current command is set to \"\(store.pullDownCommandName)\".")
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                    }

                    NavigationLink(value: SettingsCategory.interfacePullDownCommand) {
                        Text("Configure")
                            .font(.body.weight(.medium))
                            .foregroundStyle(.primary)
                            .frame(maxWidth: .infinity)
                            .frame(height: 44)
                            .background(
                                Color(.tertiarySystemFill),
                                in: RoundedRectangle(cornerRadius: 14, style: .continuous)
                            )
                    }
                    .buttonStyle(.plain)
                }
                .padding(16)
            }

        case .interfacePullDownCommand:
            let presetCommands: [(id: String, name: String)] = [
                ("command-palette:open", "Command palette: Open command palette"),
                ("switcher:open", "Quick switcher: Open quick switcher"),
                ("file-explorer:new-file", "Create new note"),
                ("global-search:open", "Search: Search in all files"),
                ("app:open-settings", "Open settings"),
                ("markdown:toggle-preview", "Toggle reading view"),
            ]
            settingsCard {
                ForEach(Array(presetCommands.enumerated()), id: \.element.id) { index, item in
                    Button {
                        store.setPullDownCommand(id: item.id, name: item.name)
                        popDetail()
                    } label: {
                        HStack(spacing: 12) {
                            Text(item.name)
                                .font(.body)
                                .foregroundStyle(.primary)
                                .multilineTextAlignment(.leading)
                            Spacer()
                            if store.pullDownCommandId == item.id {
                                Image(systemName: "checkmark")
                                    .font(.subheadline.weight(.semibold))
                                    .foregroundStyle(store.resolvedAccentColor)
                            }
                        }
                        .padding(16)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    if index < presetCommands.count - 1 {
                        cardDivider
                    }
                }
            }

        case .interfaceNavigation:
            emptyVaultCard("Bottom navigation includes Open tabs, Quick switcher, and New note.")

        case .interfaceEditorToolbar, .interfaceEditorCommands:
            emptyVaultCard("The mobile editor toolbar includes Embed, Command palette, Wikilink, Undo, Redo, Formatting strip, Lists, and Indentation actions.")

        case .editor:
            if let s = store.settings {
                settingsCard {
                    VStack(alignment: .leading, spacing: 12) {
                        VStack(alignment: .leading, spacing: 4) {
                            Text("Default view for new tabs")
                                .font(.body)
                            Text("The default view that a new Markdown tab gets opened in.")
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                        }
                        Menu {
                            Button("Edit") { store.applySettingsPatch(SettingsPatch(defaultViewMode: "source")) }
                            Button("Reading") { store.applySettingsPatch(SettingsPatch(defaultViewMode: "preview")) }
                        } label: {
                            pillDropdownLabel(title: s.defaultViewMode == "source" ? "Edit" : "Reading")
                        }
                        .buttonStyle(.plain)
                    }
                    .padding(16)

                    cardDivider

                    descriptionToggleRow(
                        title: "Show editing mode in status bar",
                        subtitle: "Show the editing mode toggle in the status bar.",
                        isOn: Binding(
                            get: { store.showEditingModeInStatusBar },
                            set: { store.setShowEditingModeInStatusBar($0) }
                        )
                    )
                }

                sectionHeader("Display")

                settingsCard {
                    descriptionToggleRow(
                        title: "Inline title",
                        subtitle: "Display the filename as an editable title inline with the file contents.",
                        isOn: Binding(
                            get: { s.showInlineTitle },
                            set: { store.applySettingsPatch(SettingsPatch(showInlineTitle: $0)) }
                        )
                    )

                    cardDivider

                    descriptionToggleRow(
                        title: "Readable line length",
                        subtitle: "Limit maximum line length. Less content fits onscreen, but long blocks of text are more readable.",
                        isOn: Binding(
                            get: { s.readableLineLength },
                            set: { store.applySettingsPatch(SettingsPatch(readableLineLength: $0)) }
                        )
                    )

                    cardDivider

                    descriptionToggleRow(
                        title: "Strict line breaks",
                        subtitle: "Markdown specs ignore single line breaks in reading view. Turn this off to make single line breaks visible.",
                        isOn: Binding(
                            get: { s.strictLineBreaks },
                            set: { store.applySettingsPatch(SettingsPatch(strictLineBreaks: $0)) }
                        )
                    )

                    cardDivider

                    VStack(alignment: .leading, spacing: 12) {
                        VStack(alignment: .leading, spacing: 4) {
                            Text("Properties in document")
                                .font(.body)
                            Text("Choose how properties are displayed at the top of notes. Select \"source\" to show properties as raw YAML.")
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                        }
                        Menu {
                            Button("Visible") { store.applySettingsPatch(SettingsPatch(propertiesInDocument: "visible")) }
                            Button("Hidden") { store.applySettingsPatch(SettingsPatch(propertiesInDocument: "hidden")) }
                            Button("Source") { store.applySettingsPatch(SettingsPatch(propertiesInDocument: "source")) }
                        } label: {
                            pillDropdownLabel(title: s.propertiesInDocument.capitalized)
                        }
                        .buttonStyle(.plain)
                    }
                    .padding(16)

                    cardDivider

                    descriptionToggleRow(
                        title: "Fold heading",
                        subtitle: "Lets you fold all content under a heading.",
                        isOn: Binding(
                            get: { s.foldHeading },
                            set: { store.applySettingsPatch(SettingsPatch(foldHeading: $0)) }
                        )
                    )

                    cardDivider

                    descriptionToggleRow(
                        title: "Fold indent",
                        subtitle: "Lets you fold part of an indentation, such as lists.",
                        isOn: Binding(
                            get: { s.foldIndent },
                            set: { store.applySettingsPatch(SettingsPatch(foldIndent: $0)) }
                        )
                    )

                    cardDivider

                    descriptionToggleRow(
                        title: "Line numbers",
                        subtitle: "Show line numbers in the gutter.",
                        isOn: Binding(
                            get: { s.showLineNumber },
                            set: { store.applySettingsPatch(SettingsPatch(showLineNumber: $0)) }
                        )
                    )

                    cardDivider

                    descriptionToggleRow(
                        title: "Indentation guides",
                        subtitle: "Show vertical relationship lines between list items.",
                        isOn: Binding(
                            get: { s.showIndentGuide },
                            set: { store.applySettingsPatch(SettingsPatch(showIndentGuide: $0)) }
                        )
                    )

                    cardDivider

                    descriptionToggleRow(
                        title: "Right-to-left (RTL)",
                        subtitle: "Sets the default text direction of notes to right-to-left.",
                        isOn: Binding(
                            get: { s.rightToLeft },
                            set: { store.applySettingsPatch(SettingsPatch(rightToLeft: $0)) }
                        )
                    )
                }

                sectionHeader("Behavior")

                settingsCard {
                    descriptionToggleRow(
                        title: "Spellcheck",
                        subtitle: "Turn on the spellchecker.",
                        isOn: Binding(
                            get: { s.spellcheck },
                            set: { store.applySettingsPatch(SettingsPatch(spellcheck: $0)) }
                        )
                    )

                    cardDivider

                    descriptionToggleRow(
                        title: "Auto-pair brackets",
                        subtitle: "Pair brackets and quotes automatically.",
                        isOn: Binding(
                            get: { s.autoPairBrackets },
                            set: { store.applySettingsPatch(SettingsPatch(autoPairBrackets: $0)) }
                        )
                    )

                    cardDivider

                    descriptionToggleRow(
                        title: "Auto-pair Markdown syntax",
                        subtitle: "Pair symbols automatically for bold, italic, code, and more.",
                        isOn: Binding(
                            get: { s.autoPairMarkdown },
                            set: { store.applySettingsPatch(SettingsPatch(autoPairMarkdown: $0)) }
                        )
                    )

                    cardDivider

                    descriptionToggleRow(
                        title: "Smart lists",
                        subtitle: "Automatically set indentation and place list items correctly.",
                        isOn: Binding(
                            get: { s.smartIndentList },
                            set: { store.applySettingsPatch(SettingsPatch(smartIndentList: $0)) }
                        )
                    )

                    cardDivider

                    descriptionToggleRow(
                        title: "Indent using tabs",
                        subtitle: "Use tabs to indent by pressing the \"Tab\" key. Turn this off to indent using 4 spaces.",
                        isOn: Binding(
                            get: { s.useTab },
                            set: { store.applySettingsPatch(SettingsPatch(useTab: $0)) }
                        )
                    )

                    cardDivider

                    HStack(alignment: .center, spacing: 10) {
                        VStack(alignment: .leading, spacing: 4) {
                            Text("Indent visual width")
                                .font(.body)
                            Text("Number of spaces a tab character will render as.")
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                        }

                        Spacer(minLength: 6)

                        Button {
                            store.applySettingsPatch(SettingsPatch(tabSize: 4))
                        } label: {
                            Image(systemName: "arrow.counterclockwise")
                                .font(.system(size: 15, weight: .medium))
                                .foregroundStyle(.secondary)
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel("Reset indent visual width")

                        Text("\(s.tabSize)")
                            .font(.body)
                            .monospacedDigit()
                            .frame(minWidth: 16, alignment: .trailing)

                        capsuleStepper(
                            canDecrement: s.tabSize > 1,
                            canIncrement: s.tabSize < 8,
                            onDecrement: { store.applySettingsPatch(SettingsPatch(tabSize: s.tabSize - 1)) },
                            onIncrement: { store.applySettingsPatch(SettingsPatch(tabSize: s.tabSize + 1)) }
                        )
                    }
                    .padding(16)
                }

                sectionHeader("Advanced")

                settingsCard {
                    descriptionToggleRow(
                        title: "Convert pasted HTML to Markdown",
                        subtitle: "Automatically convert HTML to Markdown when pasting and drag-and-drop from web pages. Use Ctrl/Cmd+Shift+V to paste HTML without converting.",
                        isOn: Binding(
                            get: { s.autoConvertHtml },
                            set: { store.applySettingsPatch(SettingsPatch(autoConvertHtml: $0)) }
                        )
                    )

                    cardDivider

                    descriptionToggleRow(
                        title: "Vim key bindings",
                        subtitle: "Use Vim key bindings when editing. On mobile devices, this setting is per-device and is not synchronized through the config file.",
                        isOn: Binding(
                            get: { s.vimMode },
                            set: { store.applySettingsPatch(SettingsPatch(vimMode: $0)) }
                        )
                    )
                }
            } else {
                emptyVaultCard("Open a vault to configure editor settings.")
            }

        case .filesAndLinks:
            if let s = store.settings {
                settingsCard {
                    VStack(alignment: .leading, spacing: 12) {
                        VStack(alignment: .leading, spacing: 4) {
                            Text("Default file to open")
                                .font(.body)
                            Text("Choose which file to open when the app starts.")
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                        }
                        Menu {
                            Button("Last opened") { defaultFileToOpen = "last" }
                            Button("New tab") { defaultFileToOpen = "new_tab" }
                            Button("Specific file") { defaultFileToOpen = "specific" }
                        } label: {
                            pillDropdownLabel(
                                title: defaultFileToOpen == "new_tab"
                                    ? "New tab"
                                    : (defaultFileToOpen == "specific" ? "Specific file" : "Last opened")
                            )
                        }
                        .buttonStyle(.plain)
                    }
                    .padding(16)

                    cardDivider

                    descriptionToggleRow(
                        title: "Always focus new tabs",
                        subtitle: "When you open a link in a new tab, switch to it immediately.",
                        isOn: Binding(
                            get: { s.focusNewTab },
                            set: { store.applySettingsPatch(SettingsPatch(focusNewTab: $0)) }
                        )
                    )

                    cardDivider

                    VStack(alignment: .leading, spacing: 12) {
                        VStack(alignment: .leading, spacing: 4) {
                            Text("Default location for new notes")
                                .font(.body)
                            Text("Where newly created notes are placed.")
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                        }
                        Menu {
                            Button("Vault folder") { store.applySettingsPatch(SettingsPatch(newFileLocation: "root")) }
                            Button("Same folder as current file") { store.applySettingsPatch(SettingsPatch(newFileLocation: "current")) }
                            Button("In the folder specified below") { store.applySettingsPatch(SettingsPatch(newFileLocation: "folder")) }
                        } label: {
                            pillDropdownLabel(
                                title: s.newFileLocation == "current"
                                    ? "Same folder as current file"
                                    : (s.newFileLocation == "folder" ? "In the folder specified below" : "Vault folder")
                            )
                        }
                        .buttonStyle(.plain)
                    }
                    .padding(16)

                    cardDivider

                    VStack(alignment: .leading, spacing: 12) {
                        VStack(alignment: .leading, spacing: 4) {
                            Text("Default template for new notes")
                                .font(.body)
                            Text("Used whenever you create a blank note, such as with New note, the file explorer, Canvas and links to notes that don't exist yet. Daily notes and Unique notes use their own templates.")
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                        }
                        Menu {
                            Button("None") { defaultNoteTemplate = "" }
                            ForEach((store.listing?.files ?? []).filter { $0.kind == "markdown" }.prefix(30)) { file in
                                Button(file.path) { defaultNoteTemplate = file.path }
                            }
                        } label: {
                            pillDropdownLabel(
                                title: defaultNoteTemplate.isEmpty ? "Example: folder/note" : defaultNoteTemplate,
                                muted: defaultNoteTemplate.isEmpty
                            )
                        }
                        .buttonStyle(.plain)
                    }
                    .padding(16)

                    cardDivider

                    VStack(alignment: .leading, spacing: 12) {
                        VStack(alignment: .leading, spacing: 4) {
                            Text("Default location for new attachments")
                                .font(.body)
                            Text("Where newly added attachments are placed.")
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                        }
                        let attachmentLabel = (s.attachmentFolderPath ?? "").isEmpty
                            ? "Vault folder"
                            : (s.attachmentFolderPath == "./" ? "Same folder as current file" : s.attachmentFolderPath ?? "Vault folder")
                        Menu {
                            Button("Vault folder") { store.applySettingsPatch(SettingsPatch(attachmentFolderPath: "")) }
                            Button("Same folder as current file") { store.applySettingsPatch(SettingsPatch(attachmentFolderPath: "./")) }
                            Button("attachments") { store.applySettingsPatch(SettingsPatch(attachmentFolderPath: "attachments")) }
                        } label: {
                            pillDropdownLabel(title: attachmentLabel)
                        }
                        .buttonStyle(.plain)
                    }
                    .padding(16)
                }

                sectionHeader("Links")

                settingsCard {
                    VStack(alignment: .leading, spacing: 12) {
                        VStack(alignment: .leading, spacing: 4) {
                            Text("New link format")
                                .font(.body)
                            Text("What links to insert when auto-generating internal links.")
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                        }
                        Menu {
                            Button("Shortest path when possible") { store.applySettingsPatch(SettingsPatch(newLinkFormat: "shortest")) }
                            Button("Relative path to file") { store.applySettingsPatch(SettingsPatch(newLinkFormat: "relative")) }
                            Button("Absolute path in vault") { store.applySettingsPatch(SettingsPatch(newLinkFormat: "absolute")) }
                        } label: {
                            pillDropdownLabel(
                                title: s.newLinkFormat == "relative"
                                    ? "Relative path to file"
                                    : (s.newLinkFormat == "absolute" ? "Absolute path in vault" : "Shortest path when possible")
                            )
                        }
                        .buttonStyle(.plain)
                    }
                    .padding(16)

                    cardDivider

                    descriptionToggleRow(
                        title: "Automatically update internal links",
                        subtitle: "Turn off to be prompted to update links after renaming a file.",
                        isOn: Binding(
                            get: { s.alwaysUpdateLinks },
                            set: { store.applySettingsPatch(SettingsPatch(alwaysUpdateLinks: $0)) }
                        )
                    )

                    cardDivider

                    descriptionToggleRow(
                        title: "Use [[Wikilinks]]",
                        subtitle: "Auto-generate Wikilinks for [[links]] and ![[images]] instead of Markdown links and images. Disable this option to generate Markdown links instead.",
                        isOn: Binding(
                            get: { !s.useMarkdownLinks },
                            set: { store.applySettingsPatch(SettingsPatch(useMarkdownLinks: !$0)) }
                        )
                    )

                    cardDivider

                    descriptionToggleRow(
                        title: "Show all file types",
                        subtitle: "Show files with any extension even if Scoria can't open them natively, so you can link to them and see them in File Explorer and Quick Switcher.",
                        isOn: Binding(
                            get: { s.showUnsupportedFiles },
                            set: { store.applySettingsPatch(SettingsPatch(showUnsupportedFiles: $0)) }
                        )
                    )
                }

                sectionHeader("Trash")

                settingsCard {
                    descriptionToggleRow(
                        title: "Confirm before deleting files",
                        subtitle: "Avoid accidentally deleting files.",
                        isOn: Binding(
                            get: { s.promptDelete },
                            set: { store.applySettingsPatch(SettingsPatch(promptDelete: $0)) }
                        )
                    )

                    cardDivider

                    VStack(alignment: .leading, spacing: 12) {
                        VStack(alignment: .leading, spacing: 4) {
                            Text("Delete attachments when deleting files")
                                .font(.body)
                            Text("Automatically remove attachments linked to the deleted file if they're not used elsewhere.")
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                        }
                        Menu {
                            Button("Ask each time") { deleteAttachmentsMode = "ask" }
                            Button("Always delete") { deleteAttachmentsMode = "always" }
                            Button("Never delete") { deleteAttachmentsMode = "never" }
                        } label: {
                            pillDropdownLabel(
                                title: deleteAttachmentsMode == "always"
                                    ? "Always delete"
                                    : (deleteAttachmentsMode == "never" ? "Never delete" : "Ask each time")
                            )
                        }
                        .buttonStyle(.plain)
                    }
                    .padding(16)

                    cardDivider

                    VStack(alignment: .leading, spacing: 12) {
                        VStack(alignment: .leading, spacing: 4) {
                            Text("Deleted files")
                                .font(.body)
                            Text("What happens to a file after you delete it.")
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                        }
                        Menu {
                            Button("Move to system trash") { store.applySettingsPatch(SettingsPatch(trashOption: "system")) }
                            Button("Move to Obsidian trash (.trash folder)") { store.applySettingsPatch(SettingsPatch(trashOption: "local")) }
                            Button("Permanently delete") { store.applySettingsPatch(SettingsPatch(trashOption: "none")) }
                        } label: {
                            pillDropdownLabel(
                                title: s.trashOption == "local"
                                    ? "Move to Obsidian trash (.trash folder)"
                                    : (s.trashOption == "none" ? "Permanently delete" : "Move to system trash")
                            )
                        }
                        .buttonStyle(.plain)
                    }
                    .padding(16)
                }

                sectionHeader("Advanced")

                settingsCard {
                    disclosureDescriptionRow(
                        title: "Excluded files",
                        subtitle: "Excluded files will be hidden in Search, Graph View, and Unlinked Mentions, less noticeable in Quick Switcher and link suggestions.",
                        destination: .filesExcludedFilters
                    )

                    cardDivider

                    VStack(alignment: .leading, spacing: 12) {
                        VStack(alignment: .leading, spacing: 4) {
                            Text("Override config folder")
                                .font(.body)
                            Text("Use a different config folder than the default one. Must start with a dot.")
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                        }
                        Text(store.sessionInfo?.configDir ?? ".obsidian")
                            .font(.body)
                            .foregroundStyle(.secondary)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .padding(.horizontal, 14)
                            .frame(height: 44)
                            .background(Color(.tertiarySystemFill), in: RoundedRectangle(cornerRadius: 14, style: .continuous))
                    }
                    .padding(16)

                    cardDivider

                    descriptionToggleRow(
                        title: "Allow URI callbacks",
                        subtitle: "Enable the use of x-callback-url through x-success or x-error when handling Obsidian URIs.",
                        isOn: $allowUriCallbacks
                    )

                    cardDivider

                    VStack(alignment: .leading, spacing: 12) {
                        VStack(alignment: .leading, spacing: 4) {
                            Text("Rebuild vault cache")
                                .font(.body)
                            Text("Rebuilding the cache could take a few seconds depending on the size of your vault.")
                                .font(.subheadline)
                                .foregroundStyle(.orange)
                        }
                        Button {
                            store.refresh()
                        } label: {
                            Text("Rebuild")
                                .font(.body.weight(.medium))
                                .foregroundStyle(.primary)
                                .frame(maxWidth: .infinity)
                                .frame(height: 44)
                                .background(Color(.tertiarySystemFill), in: RoundedRectangle(cornerRadius: 14, style: .continuous))
                        }
                        .buttonStyle(.plain)
                    }
                    .padding(16)
                }
            } else {
                emptyVaultCard("Open a vault to configure file and link settings.")
            }

        case .filesExcludedFilters:
            if let s = store.settings {
                settingsCard {
                    HStack(spacing: 8) {
                        TextField("Add path or regex filter...", text: $newIgnoreFilterText)
                            .textInputAutocapitalization(.never)
                            .autocorrectionDisabled()
                            .padding(.horizontal, 12)
                            .frame(height: 42)
                            .background(Color(.tertiarySystemFill), in: RoundedRectangle(cornerRadius: 12, style: .continuous))

                        Button("Add") {
                            let trimmed = newIgnoreFilterText.trimmingCharacters(in: .whitespacesAndNewlines)
                            guard !trimmed.isEmpty else { return }
                            var next = s.userIgnoreFilters
                            if !next.contains(trimmed) {
                                next.append(trimmed)
                                store.applySettingsPatch(SettingsPatch(userIgnoreFilters: next))
                            }
                            newIgnoreFilterText = ""
                        }
                        .buttonStyle(.borderedProminent)
                    }
                    .padding(16)

                    if s.userIgnoreFilters.isEmpty {
                        cardDivider
                        Text("No excluded file filters configured.")
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .padding(16)
                    } else {
                        ForEach(s.userIgnoreFilters, id: \.self) { pattern in
                            cardDivider
                            HStack {
                                Text(pattern)
                                    .font(.body)
                                Spacer()
                                Button {
                                    let next = s.userIgnoreFilters.filter { $0 != pattern }
                                    store.applySettingsPatch(SettingsPatch(userIgnoreFilters: next))
                                } label: {
                                    Image(systemName: "trash")
                                        .foregroundStyle(.red)
                                }
                                .buttonStyle(.plain)
                            }
                            .padding(16)
                        }
                    }
                }
            } else {
                emptyVaultCard("Open a vault to manage excluded files.")
            }

        case .keychain:
            emptyVaultCard("Keychain stores saved credentials and tokens used by mobile vault integrations.")

        case .corePlugins:
            if let s = store.settings {
                HStack(spacing: 8) {
                    Image(systemName: "magnifyingglass")
                        .foregroundStyle(.secondary)
                    TextField("Search plugins...", text: $pluginSearchText)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                    if !pluginSearchText.isEmpty {
                        Button {
                            pluginSearchText = ""
                        } label: {
                            Image(systemName: "xmark.circle.fill")
                                .foregroundStyle(.secondary)
                        }
                    }
                }
                .padding(.horizontal, 14)
                .frame(height: 44)
                .background(Color(.secondarySystemBackground), in: Capsule())
                .overlay(Capsule().stroke(Color.primary.opacity(0.10), lineWidth: 0.75))

                let q = pluginSearchText.trimmingCharacters(in: .whitespacesAndNewlines)
                let visiblePlugins = q.isEmpty
                    ? s.corePlugins
                    : s.corePlugins.filter {
                        $0.name.localizedCaseInsensitiveContains(q)
                            || $0.description.localizedCaseInsensitiveContains(q)
                    }

                settingsCard {
                    if visiblePlugins.isEmpty {
                        Text("No matching core plugins.")
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .padding(16)
                    } else {
                        ForEach(Array(visiblePlugins.enumerated()), id: \.element.id) { index, plugin in
                            HStack(alignment: .center, spacing: 12) {
                                VStack(alignment: .leading, spacing: 4) {
                                    Text(plugin.name)
                                        .font(.body)
                                        .foregroundStyle(.primary)
                                    Text(plugin.description)
                                        .font(.subheadline)
                                        .foregroundStyle(.secondary)
                                }

                                Spacer(minLength: 6)

                                if let target = categoryForCorePlugin(id: plugin.id) {
                                    NavigationLink(value: target) {
                                        Image(systemName: "gearshape")
                                            .font(.system(size: 16))
                                            .foregroundStyle(.secondary)
                                            .frame(width: 28, height: 28)
                                    }
                                    .buttonStyle(.plain)
                                }

                                Toggle(
                                    "",
                                    isOn: Binding(
                                        get: { plugin.enabled },
                                        set: { next in
                                            store.applySettingsPatch(SettingsPatch(corePlugins: [plugin.id: next]))
                                        }
                                    )
                                )
                                .labelsHidden()
                                .tint(store.resolvedAccentColor)
                            }
                            .padding(16)

                            if index < visiblePlugins.count - 1 {
                                cardDivider
                            }
                        }
                    }
                }
            } else {
                emptyVaultCard("Open a vault to manage core plugins.")
            }

        case .communityPlugins:
            emptyVaultCard("Community JavaScript plugins are disabled in Scoria Mobile.")

        case .pluginBacklinks:
            settingsCard {
                descriptionToggleRow(
                    title: "Show backlinks at the bottom of notes",
                    subtitle: "Changing this setting shows or hides backlinks in all open note tabs and sets the default for new tabs.",
                    isOn: $backlinksInDocument
                )

                cardDivider

                Button {
                    onCloseSheet()
                    store.openRightSideView(.backlinks)
                } label: {
                    Text("Open Backlinks panel")
                        .font(.body.weight(.medium))
                        .foregroundStyle(.primary)
                        .frame(maxWidth: .infinity)
                        .frame(height: 44)
                        .background(Color(.tertiarySystemFill), in: RoundedRectangle(cornerRadius: 14, style: .continuous))
                }
                .buttonStyle(.plain)
                .padding(16)
            }

        case .pluginCommandPalette:
            sectionHeader("Pinned commands")

            if let s = store.settings {
                let candidateCommands: [(id: String, name: String)] = [
                    ("markdown:toggle-preview", "Toggle reading view"),
                    ("switcher:open", "Quick switcher: Open quick switcher"),
                    ("file-explorer:new-file", "Create new note"),
                    ("global-search:open", "Search: Search in all files"),
                    ("backlink:open", "Backlinks: Show backlinks"),
                    ("outline:open", "Outline: Show outline"),
                    ("editor:toggle-bold", "Toggle bold"),
                    ("editor:save-file", "Save current file"),
                ]

                settingsCard {
                    if s.pinnedCommands.isEmpty {
                        Text("No commands found.")
                            .font(.body)
                            .foregroundStyle(.secondary)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .padding(16)
                    } else {
                        ForEach(Array(s.pinnedCommands.enumerated()), id: \.element) { index, cmdID in
                            HStack(spacing: 12) {
                                Text(cmdID)
                                    .font(.body)
                                    .foregroundStyle(.primary)
                                Spacer()
                                Button {
                                    let updated = s.pinnedCommands.filter { $0 != cmdID }
                                    store.applySettingsPatch(SettingsPatch(pinnedCommands: updated))
                                } label: {
                                    Image(systemName: "trash")
                                        .foregroundStyle(.secondary)
                                }
                                .buttonStyle(.plain)
                            }
                            .padding(16)
                            if index < s.pinnedCommands.count - 1 {
                                cardDivider
                            }
                        }
                    }

                    cardDivider

                    Menu {
                        ForEach(candidateCommands, id: \.id) { item in
                            if !s.pinnedCommands.contains(item.id) {
                                Button(item.name) {
                                    store.applySettingsPatch(SettingsPatch(pinnedCommands: s.pinnedCommands + [item.id]))
                                }
                            }
                        }
                    } label: {
                        HStack(spacing: 10) {
                            Image(systemName: "plus")
                                .font(.body.weight(.medium))
                            Text("Add a command...")
                                .font(.body)
                            Spacer()
                        }
                        .foregroundStyle(store.resolvedAccentColor)
                        .padding(16)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                }
            } else {
                emptyVaultCard("Open a vault to configure pinned commands.")
            }

        case .pluginQuickSwitcher:
            settingsCard {
                descriptionToggleRow(
                    title: "Show existing only",
                    subtitle: "Only show results from existing files. Links to files that are not yet created will be hidden.",
                    isOn: $quickSwitcherExistingOnly
                )

                cardDivider

                descriptionToggleRow(
                    title: "Show attachments",
                    subtitle: "Show attachment files like images, videos, and PDFs.",
                    isOn: $quickSwitcherShowAttachments
                )
            }

        case .pluginNoteComposer:
            settingsCard {
                VStack(alignment: .leading, spacing: 12) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("Text after extraction")
                            .font(.body)
                        Text("What to show in place of the selected text after extracting it.")
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                    }
                    Menu {
                        Button("Link to new file") { noteComposerExtractMode = "link" }
                        Button("Embed new file") { noteComposerExtractMode = "embed" }
                        Button("Nothing") { noteComposerExtractMode = "none" }
                    } label: {
                        pillDropdownLabel(
                            title: noteComposerExtractMode == "embed"
                                ? "Embed new file"
                                : (noteComposerExtractMode == "none" ? "Nothing" : "Link to new file")
                        )
                    }
                    .buttonStyle(.plain)
                }
                .padding(16)

                cardDivider

                VStack(alignment: .leading, spacing: 12) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("Template file location")
                            .font(.body)
                        Text("Template file to use when merging or extracting. Available variables: {{content}}, {{fromTitle}}, {{newTitle}}, {{date:FORMAT}}, e.g. {{date:YYYY-MM-DD}}.")
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                    }
                    Menu {
                        Button("None") { noteComposerTemplate = "" }
                        ForEach((store.listing?.files ?? []).filter { $0.kind == "markdown" }.prefix(30)) { file in
                            Button(file.path) { noteComposerTemplate = file.path }
                        }
                    } label: {
                        pillDropdownLabel(
                            title: noteComposerTemplate.isEmpty ? "Example: folder/note" : noteComposerTemplate,
                            muted: noteComposerTemplate.isEmpty
                        )
                    }
                    .buttonStyle(.plain)
                }
                .padding(16)
            }

        case .pluginCanvas:
            settingsCard {
                VStack(alignment: .leading, spacing: 12) {
                    Text("Default location for new canvas files")
                        .font(.body)
                    Menu {
                        Button("Vault folder") { canvasNewFileLocation = "root" }
                        Button("Same folder as current file") { canvasNewFileLocation = "current" }
                        Button("In specified folder") { canvasNewFileLocation = "folder" }
                    } label: {
                        pillDropdownLabel(
                            title: canvasNewFileLocation == "current"
                                ? "Same folder as current file"
                                : (canvasNewFileLocation == "folder" ? "In specified folder" : "Vault folder")
                        )
                    }
                    .buttonStyle(.plain)
                }
                .padding(16)

                cardDivider

                VStack(alignment: .leading, spacing: 12) {
                    Text("Default mouse wheel behavior")
                        .font(.body)
                    Menu {
                        Button("Pan") { canvasWheelBehavior = "pan" }
                        Button("Zoom") { canvasWheelBehavior = "zoom" }
                    } label: {
                        pillDropdownLabel(title: canvasWheelBehavior == "zoom" ? "Zoom" : "Pan")
                    }
                    .buttonStyle(.plain)
                }
                .padding(16)

                cardDivider

                VStack(alignment: .leading, spacing: 12) {
                    Text("Default ⌘ Drag behavior")
                        .font(.body)
                    Menu {
                        Button("Show menu") { canvasDragBehavior = "menu" }
                        Button("Zoom") { canvasDragBehavior = "zoom" }
                    } label: {
                        pillDropdownLabel(title: canvasDragBehavior == "zoom" ? "Zoom" : "Show menu")
                    }
                    .buttonStyle(.plain)
                }
                .padding(16)

                cardDivider

                VStack(alignment: .leading, spacing: 12) {
                    Text("Show card names")
                        .font(.body)
                    Menu {
                        Button("Always") { canvasShowCardNames = "always" }
                        Button("On hover") { canvasShowCardNames = "hover" }
                        Button("Never") { canvasShowCardNames = "never" }
                    } label: {
                        pillDropdownLabel(title: canvasShowCardNames.capitalized)
                    }
                    .buttonStyle(.plain)
                }
                .padding(16)

                cardDivider

                descriptionToggleRow(
                    title: "Snap to grid",
                    subtitle: "Snap cards to the background grid when moving and resizing.",
                    isOn: $canvasSnapToGrid
                )

                cardDivider

                descriptionToggleRow(
                    title: "Snap to objects",
                    subtitle: "Snap cards to nearby objects when moving and resizing.",
                    isOn: $canvasSnapToObjects
                )

                cardDivider

                VStack(alignment: .leading, spacing: 10) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("Zoom threshold for hiding card content")
                            .font(.body)
                        Text("Lower values will increase performance but hide card content sooner when zooming out.")
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                    }
                    HStack(spacing: 12) {
                        Button {
                            canvasHideThresholdPercent = 100
                        } label: {
                            Image(systemName: "arrow.counterclockwise")
                                .font(.system(size: 15, weight: .medium))
                                .foregroundStyle(.secondary)
                        }
                        .buttonStyle(.plain)

                        Text("\(Int(canvasHideThresholdPercent))%")
                            .font(.body)
                            .monospacedDigit()
                            .frame(minWidth: 44, alignment: .leading)

                        Slider(value: $canvasHideThresholdPercent, in: 10...150, step: 5)
                            .tint(store.resolvedAccentColor)
                    }
                }
                .padding(16)
            }

        case .pluginDailyNotes:
            settingsCard {
                VStack(alignment: .leading, spacing: 12) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("Date format")
                            .font(.body)
                        Text("Choose how daily notes are named in your vault.")
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                    }
                    Menu {
                        Button("YYYY-MM-DD") { dailyNoteDateFormat = "YYYY-MM-DD"; dailyNoteCustomFormat = "YYYY-MM-DD" }
                        Button("MMM D, YYYY") { dailyNoteDateFormat = "MMM D, YYYY"; dailyNoteCustomFormat = "MMM D, YYYY" }
                        Button("DD-MM-YYYY") { dailyNoteDateFormat = "DD-MM-YYYY"; dailyNoteCustomFormat = "DD-MM-YYYY" }
                    } label: {
                        pillDropdownLabel(title: dailyNoteDateFormat)
                    }
                    .buttonStyle(.plain)
                }
                .padding(16)

                cardDivider

                VStack(alignment: .leading, spacing: 12) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("Custom format")
                            .font(.body)
                        Text("Current syntax: \(dailyNoteCustomFormat)")
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                    }
                    TextField("YYYY-MM-DD", text: $dailyNoteCustomFormat)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                        .padding(.horizontal, 14)
                        .frame(height: 44)
                        .background(Color(.tertiarySystemFill), in: RoundedRectangle(cornerRadius: 14, style: .continuous))
                }
                .padding(16)

                cardDivider

                VStack(alignment: .leading, spacing: 12) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("New file location")
                            .font(.body)
                        Text("New daily notes will be placed here.")
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                    }
                    Menu {
                        Button("Vault root") { dailyNoteFolder = "" }
                        ForEach(store.listing?.folders ?? [], id: \.self) { folder in
                            Button(folder) { dailyNoteFolder = folder }
                        }
                    } label: {
                        pillDropdownLabel(
                            title: dailyNoteFolder.isEmpty ? "Example: folder 1/folder 2" : dailyNoteFolder,
                            muted: dailyNoteFolder.isEmpty
                        )
                    }
                    .buttonStyle(.plain)
                }
                .padding(16)

                cardDivider

                VStack(alignment: .leading, spacing: 12) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("Template file location")
                            .font(.body)
                        Text("Choose the file to use as a template.")
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                    }
                    Menu {
                        Button("None") { dailyNoteTemplate = "" }
                        ForEach((store.listing?.files ?? []).filter { $0.kind == "markdown" }.prefix(30)) { file in
                            Button(file.path) { dailyNoteTemplate = file.path }
                        }
                    } label: {
                        pillDropdownLabel(
                            title: dailyNoteTemplate.isEmpty ? "No file selected" : dailyNoteTemplate,
                            muted: dailyNoteTemplate.isEmpty
                        )
                    }
                    .buttonStyle(.plain)
                }
                .padding(16)
            }

        case .pluginFileRecovery:
            settingsCard {
                VStack(alignment: .leading, spacing: 12) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("Snapshot interval")
                            .font(.body)
                        Text("Minimal interval in minutes between two snapshots.")
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                    }
                    TextField("5", text: $fileRecoveryInterval)
                        .keyboardType(.numberPad)
                        .padding(.horizontal, 14)
                        .frame(height: 44)
                        .background(Color(.tertiarySystemFill), in: RoundedRectangle(cornerRadius: 14, style: .continuous))
                }
                .padding(16)

                cardDivider

                VStack(alignment: .leading, spacing: 12) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("History length")
                            .font(.body)
                        Text("Number of days the snapshots are kept for.")
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                    }
                    TextField("7", text: $fileRecoveryHistoryDays)
                        .keyboardType(.numberPad)
                        .padding(.horizontal, 14)
                        .frame(height: 44)
                        .background(Color(.tertiarySystemFill), in: RoundedRectangle(cornerRadius: 14, style: .continuous))
                }
                .padding(16)

                cardDivider

                VStack(alignment: .leading, spacing: 12) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("Snapshots")
                            .font(.body)
                        Text("View and restore saved snapshots.")
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                    }
                    Button {
                        showingFileRecoveryInfo = true
                    } label: {
                        Text("View")
                            .font(.body.weight(.medium))
                            .foregroundStyle(.primary)
                            .frame(maxWidth: .infinity)
                            .frame(height: 44)
                            .background(Color(.tertiarySystemFill), in: RoundedRectangle(cornerRadius: 14, style: .continuous))
                    }
                    .buttonStyle(.plain)
                }
                .padding(16)

                cardDivider

                VStack(alignment: .leading, spacing: 12) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("Clear history")
                            .font(.body)
                        Text("Delete all snapshots.")
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                    }
                    Button(role: .destructive) {
                        showingFileRecoveryInfo = true
                    } label: {
                        Text("Clear")
                            .font(.body.weight(.medium))
                            .foregroundStyle(.red)
                            .frame(maxWidth: .infinity)
                            .frame(height: 44)
                            .background(Color.red.opacity(0.14), in: RoundedRectangle(cornerRadius: 14, style: .continuous))
                    }
                    .buttonStyle(.plain)
                }
                .padding(16)
            }
            .alert("File recovery", isPresented: $showingFileRecoveryInfo) {
                Button("OK", role: .cancel) {}
            } message: {
                Text("No local file recovery snapshots stored yet.")
            }

        case .pluginPagePreview:
            let pagePreviewTargets = [
                "Search, Backlinks, and Outgoing links",
                "Read",
                "Edit and Source",
                "Tab header",
                "Files",
                "Properties view",
                "Bookmarks",
                "Outline",
                "Bases",
                "Graph view",
            ]
            let q = pagePreviewFilterText.trimmingCharacters(in: .whitespacesAndNewlines)
            let filtered = q.isEmpty
                ? pagePreviewTargets
                : pagePreviewTargets.filter { $0.localizedCaseInsensitiveContains(q) }

            sectionHeader("Require ⌘ to trigger page preview on hover")

            settingsCard {
                HStack(spacing: 8) {
                    Image(systemName: "magnifyingglass")
                        .foregroundStyle(.secondary)
                    TextField("Filter...", text: $pagePreviewFilterText)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                }
                .padding(.horizontal, 14)
                .frame(height: 42)
                .background(Color(.tertiarySystemFill), in: Capsule())
                .padding(16)

                ForEach(Array(filtered.enumerated()), id: \.element) { index, label in
                    let key = "scoria.mobile.pagePreview.\(label)"
                    cardDivider
                    Toggle(
                        label,
                        isOn: Binding(
                            get: { UserDefaults.standard.object(forKey: key) as? Bool ?? (label != "Read") },
                            set: { UserDefaults.standard.set($0, forKey: key) }
                        )
                    )
                    .tint(store.resolvedAccentColor)
                    .padding(.horizontal, 16)
                    .padding(.vertical, 13)
                }
            }

        case .pluginTemplates:
            settingsCard {
                VStack(alignment: .leading, spacing: 12) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("Template folder location")
                            .font(.body)
                        Text("Files in this folder will be available as templates.")
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                    }
                    Menu {
                        Button("None") { templatesFolder = "" }
                        ForEach(store.listing?.folders ?? [], id: \.self) { folder in
                            Button(folder) { templatesFolder = folder }
                        }
                    } label: {
                        pillDropdownLabel(
                            title: templatesFolder.isEmpty ? "Example: folder 1/folder 2" : templatesFolder,
                            muted: templatesFolder.isEmpty
                        )
                    }
                    .buttonStyle(.plain)
                }
                .padding(16)

                cardDivider

                VStack(alignment: .leading, spacing: 12) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("Date format")
                            .font(.body)
                        Text("{{date}} in the template file will be replaced with this value. You can also use {{date:YYYY-MM-DD}} to override the format once.")
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                        Text("Current syntax: \(templatesDateFormat)")
                            .font(.caption)
                            .foregroundStyle(store.resolvedAccentColor)
                    }
                    TextField("YYYY-MM-DD", text: $templatesDateFormat)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                        .padding(.horizontal, 14)
                        .frame(height: 44)
                        .background(Color(.tertiarySystemFill), in: RoundedRectangle(cornerRadius: 14, style: .continuous))
                }
                .padding(16)

                cardDivider

                VStack(alignment: .leading, spacing: 12) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("Time format")
                            .font(.body)
                        Text("{{time}} in the template file will be replaced with this value. You can also use {{time:HH:mm}} to override the format once.")
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                        Text("Current syntax: \(templatesTimeFormat)")
                            .font(.caption)
                            .foregroundStyle(store.resolvedAccentColor)
                    }
                    TextField("HH:mm", text: $templatesTimeFormat)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                        .padding(.horizontal, 14)
                        .frame(height: 44)
                        .background(Color(.tertiarySystemFill), in: RoundedRectangle(cornerRadius: 14, style: .continuous))
                }
                .padding(16)
            }

        case .pluginSync:
            emptyVaultCard("\(category.rawValue) respects your vault configuration. Additional mobile controls will appear in incremental updates.")
        }
    }

    private func categoryForCorePlugin(id: String) -> SettingsCategory? {
        switch id {
        case "backlink": return .pluginBacklinks
        case "canvas": return .pluginCanvas
        case "command-palette": return .pluginCommandPalette
        case "daily-notes": return .pluginDailyNotes
        case "file-recovery": return .pluginFileRecovery
        case "note-composer": return .pluginNoteComposer
        case "page-preview": return .pluginPagePreview
        case "switcher": return .pluginQuickSwitcher
        case "sync": return .pluginSync
        case "templates": return .pluginTemplates
        default: return nil
        }
    }

    private func sectionHeader(_ title: String) -> some View {
        Text(title)
            .font(.subheadline.weight(.medium))
            .foregroundStyle(.secondary)
            .padding(.horizontal, 8)
    }

    private var cardDivider: some View {
        Divider()
            .opacity(0.45)
            .padding(.horizontal, 16)
    }

    private func pillDropdownLabel(title: String, muted: Bool = false) -> some View {
        HStack {
            Text(title)
                .font(.body)
                .foregroundStyle(muted ? AnyShapeStyle(.secondary) : AnyShapeStyle(.primary))
                .lineLimit(1)
            Spacer()
            Image(systemName: "chevron.up.chevron.down")
                .font(.caption.weight(.semibold))
                .foregroundStyle(.secondary)
        }
        .padding(.horizontal, 14)
        .frame(height: 44)
        .background(
            Color(.tertiarySystemFill),
            in: RoundedRectangle(cornerRadius: 14, style: .continuous)
        )
    }

    private func settingsCard<Content: View>(@ViewBuilder content: () -> Content) -> some View {
        VStack(spacing: 0) {
            content()
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(
            RoundedRectangle(cornerRadius: 22, style: .continuous)
                .fill(Color(.secondarySystemBackground))
        )
        .overlay(
            RoundedRectangle(cornerRadius: 22, style: .continuous)
                .stroke(Color.primary.opacity(0.08), lineWidth: 0.75)
        )
    }

    private func descriptionToggleRow(
        title: String,
        subtitle: String,
        isOn: Binding<Bool>
    ) -> some View {
        HStack(alignment: .center, spacing: 12) {
            VStack(alignment: .leading, spacing: 4) {
                Text(title)
                    .font(.body)
                    .foregroundStyle(.primary)
                Text(subtitle)
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
            }
            Spacer(minLength: 8)
            Toggle("", isOn: isOn)
                .labelsHidden()
                .tint(store.resolvedAccentColor)
        }
        .padding(16)
    }

    private func disclosureDescriptionRow(
        title: String,
        subtitle: String,
        destination: SettingsCategory
    ) -> some View {
        NavigationLink(value: destination) {
            HStack(alignment: .center, spacing: 12) {
                VStack(alignment: .leading, spacing: 4) {
                    Text(title)
                        .font(.body)
                        .foregroundStyle(.primary)
                    Text(subtitle)
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                }
                Spacer(minLength: 8)
                Image(systemName: "chevron.right")
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundStyle(.tertiary)
            }
            .padding(16)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    private func fontNavigationRow(
        title: String,
        subtitle: String,
        current: String?,
        action: @escaping () -> Void
    ) -> some View {
        Button(action: action) {
            HStack(alignment: .center, spacing: 12) {
                VStack(alignment: .leading, spacing: 4) {
                    Text(title)
                        .font(.body)
                        .foregroundStyle(.primary)
                    Text(current ?? subtitle)
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                        .lineLimit(2)
                }
                Spacer(minLength: 8)
                Image(systemName: "chevron.right")
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundStyle(.tertiary)
            }
            .padding(16)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    private func capsuleStepper(
        canDecrement: Bool,
        canIncrement: Bool,
        onDecrement: @escaping () -> Void,
        onIncrement: @escaping () -> Void
    ) -> some View {
        HStack(spacing: 0) {
            Button(action: onDecrement) {
                Image(systemName: "minus")
                    .font(.system(size: 14, weight: .medium))
                    .foregroundStyle(canDecrement ? .primary : .tertiary)
                    .frame(width: 40, height: 34)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .disabled(!canDecrement)

            Rectangle()
                .fill(Color.primary.opacity(0.14))
                .frame(width: 1, height: 18)

            Button(action: onIncrement) {
                Image(systemName: "plus")
                    .font(.system(size: 14, weight: .medium))
                    .foregroundStyle(canIncrement ? .primary : .tertiary)
                    .frame(width: 40, height: 34)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .disabled(!canIncrement)
        }
        .background(Color(.tertiarySystemFill), in: Capsule())
    }

    private func emptyVaultCard(_ message: String) -> some View {
        settingsCard {
            Text(message)
                .font(.subheadline)
                .foregroundStyle(.secondary)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(16)
        }
    }
}
