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
}

struct SettingsSheetView: View {
    @ObservedObject var store: VaultStore
    @Environment(\.dismiss) private var dismiss

    private let accentPresets: [(name: String, hex: String)] = [
        ("Scoria Orange", "#ff5721"),
        ("Clast Red", "#ca2b27"),
        ("Sienna", "#a6462c"),
        ("Cobalt", "#3b82f6"),
        ("Violet", "#8b5cf6"),
        ("Emerald", "#10b981"),
    ]

    var body: some View {
        NavigationStack {
            Form {
                if let s = store.settings {
                    Section("Appearance") {
                        Picker(
                            "Base color scheme",
                            selection: Binding(
                                get: { s.theme },
                                set: { store.applySettingsPatch(SettingsPatch(theme: $0)) }
                            )
                        ) {
                            Text("System").tag("system")
                            Text("Light").tag("moonstone")
                            Text("Dark").tag("obsidian")
                        }

                        VStack(alignment: .leading, spacing: 10) {
                            Text("Accent color")
                                .font(.subheadline)
                            ScrollView(.horizontal, showsIndicators: false) {
                                HStack(spacing: 12) {
                                    ForEach(accentPresets, id: \.hex) { preset in
                                        Button {
                                            store.applySettingsPatch(SettingsPatch(accentColor: preset.hex))
                                        } label: {
                                            Circle()
                                                .fill(Color(hexString: preset.hex) ?? Color.accentColor)
                                                .frame(width: 28, height: 28)
                                                .overlay(
                                                    Circle().stroke(
                                                        (s.accentColor?.lowercased() == preset.hex) ? Color.primary : Color.clear,
                                                        lineWidth: 2
                                                    )
                                                )
                                        }
                                        .buttonStyle(.plain)
                                        .accessibilityLabel(preset.name)
                                    }
                                    if s.accentColor != nil {
                                        Button("Reset") {
                                            store.applySettingsPatch(SettingsPatch(accentColor: ""))
                                        }
                                        .font(.caption)
                                    }
                                }
                                .padding(.vertical, 2)
                            }
                        }

                        Stepper(
                            "Font size: \(s.baseFontSize) px",
                            value: Binding(
                                get: { s.baseFontSize },
                                set: { store.applySettingsPatch(SettingsPatch(baseFontSize: $0)) }
                            ),
                            in: 12...28
                        )

                        if !s.availableThemes.isEmpty {
                            Picker(
                                "Community theme",
                                selection: Binding(
                                    get: { s.cssTheme ?? "" },
                                    set: { store.applySettingsPatch(SettingsPatch(cssTheme: $0)) }
                                )
                            ) {
                                Text("Default").tag("")
                                ForEach(s.availableThemes, id: \.self) { name in
                                    Text(name).tag(name)
                                }
                            }
                        }

                        if !s.availableSnippets.isEmpty {
                            ForEach(s.availableSnippets, id: \.self) { snippet in
                                Toggle(
                                    "Snippet: \(snippet)",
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
                            }
                        }
                    }

                    Section("Editor & Reading View") {
                        Toggle(
                            "Show inline title",
                            isOn: Binding(
                                get: { s.showInlineTitle },
                                set: { store.applySettingsPatch(SettingsPatch(showInlineTitle: $0)) }
                            )
                        )

                        Toggle(
                            "Readable line length",
                            isOn: Binding(
                                get: { s.readableLineLength },
                                set: { store.applySettingsPatch(SettingsPatch(readableLineLength: $0)) }
                            )
                        )

                        Toggle(
                            "Strict line breaks",
                            isOn: Binding(
                                get: { s.strictLineBreaks },
                                set: { store.applySettingsPatch(SettingsPatch(strictLineBreaks: $0)) }
                            )
                        )

                        Picker(
                            "Properties in document",
                            selection: Binding(
                                get: { s.propertiesInDocument },
                                set: { store.applySettingsPatch(SettingsPatch(propertiesInDocument: $0)) }
                            )
                        ) {
                            Text("Visible").tag("visible")
                            Text("Hidden").tag("hidden")
                            Text("Source").tag("source")
                        }

                        Picker(
                            "Default view for new notes",
                            selection: Binding(
                                get: { s.defaultViewMode },
                                set: { store.applySettingsPatch(SettingsPatch(defaultViewMode: $0)) }
                            )
                        ) {
                            Text("Reading view").tag("preview")
                            Text("Editing view").tag("source")
                        }

                        Toggle(
                            "Smart indent lists",
                            isOn: Binding(
                                get: { s.smartIndentList },
                                set: { store.applySettingsPatch(SettingsPatch(smartIndentList: $0)) }
                            )
                        )

                        Toggle(
                            "Indent using tabs",
                            isOn: Binding(
                                get: { s.useTab },
                                set: { store.applySettingsPatch(SettingsPatch(useTab: $0)) }
                            )
                        )

                        Stepper(
                            "Tab size: \(s.tabSize)",
                            value: Binding(
                                get: { s.tabSize },
                                set: { store.applySettingsPatch(SettingsPatch(tabSize: $0)) }
                            ),
                            in: 1...8
                        )
                    }
                } else {
                    Text("Open a vault to configure settings.")
                        .foregroundStyle(.secondary)
                }

                Section("About") {
                    LabeledContent("Bridge version", value: "v\(ScoriaBridge.version)")
                    if let info = store.sessionInfo {
                        LabeledContent("Vault config", value: info.configDir)
                    }
                }
            }
            .navigationTitle("Settings")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Button("Done") { dismiss() }
                }
            }
        }
    }
}
