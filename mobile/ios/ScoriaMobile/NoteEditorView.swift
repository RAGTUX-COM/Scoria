import SwiftUI
import UIKit

struct EditorActionItem: Identifiable {
    let id: String
    let label: String
    let systemImage: String

    static let obsidianToolbar: [EditorActionItem] = [
        EditorActionItem(id: "checklist", label: "Checklist", systemImage: "checklist"),
        EditorActionItem(id: "bullet", label: "Bullet list", systemImage: "list.bullet"),
        EditorActionItem(id: "ordered", label: "Numbered list", systemImage: "list.number"),
        EditorActionItem(id: "bold", label: "Bold", systemImage: "bold"),
        EditorActionItem(id: "italic", label: "Italic", systemImage: "italic"),
        EditorActionItem(id: "strikethrough", label: "Strikethrough", systemImage: "strikethrough"),
        EditorActionItem(id: "highlight", label: "Highlight", systemImage: "highlighter"),
        EditorActionItem(id: "code", label: "Inline code", systemImage: "chevron.left.forwardslash.chevron.right"),
        EditorActionItem(id: "wikilink", label: "Wikilink", systemImage: "link"),
        EditorActionItem(id: "link", label: "Markdown link", systemImage: "link.badge.plus"),
        EditorActionItem(id: "heading_1", label: "Heading 1", systemImage: "h.square"),
        EditorActionItem(id: "heading_2", label: "Heading 2", systemImage: "h.square.fill"),
        EditorActionItem(id: "blockquote", label: "Quote", systemImage: "text.quote"),
        EditorActionItem(id: "code_block", label: "Code block", systemImage: "curlybraces.square"),
        EditorActionItem(id: "callout", label: "Callout", systemImage: "exclamationmark.bubble"),
        EditorActionItem(id: "hr", label: "Divider", systemImage: "minus"),
        EditorActionItem(id: "outdent", label: "Outdent", systemImage: "decrease.indent"),
        EditorActionItem(id: "indent", label: "Indent", systemImage: "increase.indent"),
    ]
}

struct NoteEditorView: View {
    @ObservedObject var store: VaultStore
    let state: EditorState

    @State private var showingFormatStrip = false

    var body: some View {
        ZStack(alignment: .bottom) {
            MarkdownTextView(
                text: state.text,
                fontSize: CGFloat(store.settings?.baseFontSize ?? 16),
                accentColor: UIColor(store.resolvedAccentColor),
                selStartUTF16: store.editorSelectionStartUTF16,
                selEndUTF16: store.editorSelectionEndUTF16,
                programmaticVersion: store.editorProgrammaticVersion,
                focusVersion: store.editorFocusVersion,
                onTextOrSelectionChange: { updatedText, selStart, selEnd in
                    store.syncEditorInput(text: updatedText, selStart: selStart, selEnd: selEnd)
                }
            )
            .frame(maxWidth: .infinity, maxHeight: .infinity)

            VStack(alignment: .leading, spacing: 8) {
                if showingFormatStrip {
                    EditorFormatPopupBar { actionID in
                        store.runEditorAction(actionID)
                    }
                    .transition(.opacity.combined(with: .move(edge: .bottom)))
                }

                EditorFloatingToolbar(
                    canUndo: state.canUndo,
                    canRedo: state.canRedo,
                    isFormatStripOpen: showingFormatStrip,
                    onAction: { actionID in
                        store.runEditorAction(actionID)
                    },
                    onOpenCommandPalette: {
                        store.openCommandPalette()
                    },
                    onToggleFormatStrip: {
                        withAnimation(.easeInOut(duration: 0.16)) {
                            showingFormatStrip.toggle()
                        }
                    },
                    onDismissEditor: {
                        UIApplication.shared.sendAction(#selector(UIResponder.resignFirstResponder), to: nil, from: nil, for: nil)
                        store.saveAndExitEditMode()
                    }
                )
            }
            .padding(.horizontal, 16)
            .padding(.bottom, 8)
        }
        .background(Color(.systemBackground).ignoresSafeArea())
    }
}

private struct EditorFloatingToolbar: View {
    let canUndo: Bool
    let canRedo: Bool
    let isFormatStripOpen: Bool
    let onAction: (String) -> Void
    let onOpenCommandPalette: () -> Void
    let onToggleFormatStrip: () -> Void
    let onDismissEditor: () -> Void

    var body: some View {
        HStack(spacing: 10) {
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 2) {
                    ToolbarIconButton(systemImage: "paperclip", label: "Insert attachment link", disabled: false) {
                        onAction("embed")
                    }
                    ToolbarIconButton(systemImage: "command", label: "Command palette", disabled: false) {
                        onOpenCommandPalette()
                    }
                    ToolbarIconButton(systemImage: "link", label: "Insert wikilink", disabled: false) {
                        onAction("wikilink")
                    }
                    ToolbarIconButton(systemImage: "arrow.uturn.backward", label: "Undo", disabled: !canUndo) {
                        onAction("undo")
                    }
                    ToolbarIconButton(systemImage: "arrow.uturn.forward", label: "Redo", disabled: !canRedo) {
                        onAction("redo")
                    }
                    Button(action: onToggleFormatStrip) {
                        Text("Aa")
                            .font(.system(size: 16, weight: .medium))
                            .foregroundStyle(.primary)
                            .frame(width: 40, height: 36)
                            .background(
                                isFormatStripOpen ? Color(.tertiarySystemFill) : Color.clear,
                                in: Capsule()
                            )
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Text formatting")

                    ToolbarIconButton(systemImage: "checklist", label: "Checklist", disabled: false) {
                        onAction("checklist")
                    }
                    ToolbarIconButton(systemImage: "list.bullet", label: "Bullet list", disabled: false) {
                        onAction("bullet")
                    }
                    ToolbarIconButton(systemImage: "list.number", label: "Numbered list", disabled: false) {
                        onAction("ordered")
                    }
                    ToolbarIconButton(systemImage: "decrease.indent", label: "Outdent", disabled: false) {
                        onAction("outdent")
                    }
                    ToolbarIconButton(systemImage: "increase.indent", label: "Indent", disabled: false) {
                        onAction("indent")
                    }
                }
                .padding(.horizontal, 8)
            }
            .frame(height: 44)
            .background(Color(.secondarySystemBackground).opacity(0.92), in: Capsule())
            .overlay(Capsule().stroke(Color.primary.opacity(0.10), lineWidth: 0.75))

            Button(action: onDismissEditor) {
                Image(systemName: "xmark")
                    .font(.system(size: 15, weight: .medium))
                    .foregroundStyle(.primary)
                    .frame(width: 44, height: 44)
                    .background(Color(.secondarySystemBackground).opacity(0.92), in: Circle())
                    .overlay(Circle().stroke(Color.primary.opacity(0.10), lineWidth: 0.75))
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Done editing")
        }
    }
}

private struct EditorFormatPopupBar: View {
    let onAction: (String) -> Void

    private static let formatItems: [EditorActionItem] = EditorActionItem.obsidianToolbar.filter {
        ["bold", "italic", "strikethrough", "highlight", "code", "heading_1", "heading_2", "blockquote", "code_block", "callout", "hr", "link"].contains($0.id)
    }

    var body: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 2) {
                ForEach(Self.formatItems) { item in
                    ToolbarIconButton(systemImage: item.systemImage, label: item.label, disabled: false) {
                        onAction(item.id)
                    }
                }
            }
            .padding(.horizontal, 8)
        }
        .frame(height: 42)
        .background(Color(.secondarySystemBackground).opacity(0.94), in: Capsule())
        .overlay(Capsule().stroke(Color.primary.opacity(0.10), lineWidth: 0.75))
    }
}

private struct ToolbarIconButton: View {
    let systemImage: String
    let label: String
    let disabled: Bool
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Image(systemName: systemImage)
                .font(.system(size: 16, weight: .regular))
                .foregroundStyle(disabled ? .tertiary : .primary)
                .frame(width: 38, height: 36)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .disabled(disabled)
        .accessibilityLabel(label)
    }
}

private final class FocusableTextView: UITextView {
    var pendingAutoFocus = false

    override func didMoveToWindow() {
        super.didMoveToWindow()
        focusIfPending()
    }

    func focusIfPending() {
        guard pendingAutoFocus, window != nil else { return }
        pendingAutoFocus = false
        DispatchQueue.main.async { [weak self] in
            guard let self, self.window != nil else { return }
            if !self.isFirstResponder {
                self.becomeFirstResponder()
            }
            self.scrollRangeToVisible(self.selectedRange)
        }
    }
}

private struct MarkdownTextView: UIViewRepresentable {
    let text: String
    let fontSize: CGFloat
    let accentColor: UIColor
    let selStartUTF16: Int
    let selEndUTF16: Int
    let programmaticVersion: Int
    let focusVersion: Int
    let onTextOrSelectionChange: (String, Int, Int) -> Void

    func makeCoordinator() -> Coordinator {
        Coordinator(onTextOrSelectionChange: onTextOrSelectionChange)
    }

    func makeUIView(context: Context) -> FocusableTextView {
        let view = FocusableTextView(usingTextLayoutManager: false)
        view.delegate = context.coordinator
        view.font = UIFont.systemFont(ofSize: fontSize, weight: .regular)
        view.tintColor = accentColor
        view.adjustsFontForContentSizeCategory = true
        view.autocapitalizationType = .sentences
        view.autocorrectionType = .default
        view.smartQuotesType = .no
        view.smartDashesType = .no
        view.smartInsertDeleteType = .no
        view.alwaysBounceVertical = true
        view.keyboardDismissMode = .interactive
        view.textContainerInset = UIEdgeInsets(top: 64, left: 20, bottom: 96, right: 20)
        view.backgroundColor = .systemBackground
        return view
    }

    func updateUIView(_ uiView: FocusableTextView, context: Context) {
        context.coordinator.onTextOrSelectionChange = onTextOrSelectionChange
        if uiView.font?.pointSize != fontSize {
            uiView.font = UIFont.systemFont(ofSize: fontSize, weight: .regular)
        }
        if uiView.tintColor != accentColor {
            uiView.tintColor = accentColor
        }

        var needsStyling = false
        if context.coordinator.appliedVersion != programmaticVersion {
            context.coordinator.isApplyingProgrammaticUpdate = true
            if uiView.text != text {
                uiView.text = text
            }
            let maxLen = (uiView.text as NSString).length
            let start = max(0, min(selStartUTF16, maxLen))
            let end = max(start, min(selEndUTF16, maxLen))
            uiView.selectedRange = NSRange(location: start, length: end - start)
            context.coordinator.isApplyingProgrammaticUpdate = false
            context.coordinator.appliedVersion = programmaticVersion
            needsStyling = true
        }

        if needsStyling || context.coordinator.lastStyledFontSize != fontSize || context.coordinator.lastStyledAccent != accentColor {
            context.coordinator.applyLivePreview(to: uiView, fontSize: fontSize, accentColor: accentColor)
        }

        if context.coordinator.appliedFocusVersion != focusVersion {
            context.coordinator.appliedFocusVersion = focusVersion
            uiView.pendingAutoFocus = true
            uiView.focusIfPending()
        }
    }

    final class Coordinator: NSObject, UITextViewDelegate {
        var appliedVersion = -1
        var appliedFocusVersion = -1
        var isApplyingProgrammaticUpdate = false
        var lastStyledFontSize: CGFloat = 0
        var lastStyledAccent: UIColor?
        var onTextOrSelectionChange: (String, Int, Int) -> Void

        init(onTextOrSelectionChange: @escaping (String, Int, Int) -> Void) {
            self.onTextOrSelectionChange = onTextOrSelectionChange
        }

        func textViewDidChange(_ textView: UITextView) {
            guard !isApplyingProgrammaticUpdate else { return }
            let range = textView.selectedRange
            let baseSize = textView.font?.pointSize ?? 16
            applyLivePreview(to: textView, fontSize: baseSize, accentColor: textView.tintColor ?? .systemOrange)
            onTextOrSelectionChange(textView.text ?? "", range.location, range.location + range.length)
        }

        func textViewDidChangeSelection(_ textView: UITextView) {
            guard !isApplyingProgrammaticUpdate else { return }
            let range = textView.selectedRange
            let baseSize = textView.font?.pointSize ?? 16
            applyLivePreview(to: textView, fontSize: baseSize, accentColor: textView.tintColor ?? .systemOrange)
            onTextOrSelectionChange(textView.text ?? "", range.location, range.location + range.length)
        }

        func applyLivePreview(to textView: UITextView, fontSize: CGFloat, accentColor: UIColor) {
            lastStyledFontSize = fontSize
            lastStyledAccent = accentColor
            let savedSelection = textView.selectedRange
            let wasProgrammatic = isApplyingProgrammaticUpdate
            isApplyingProgrammaticUpdate = true
            defer {
                textView.selectedRange = savedSelection
                isApplyingProgrammaticUpdate = wasProgrammatic
            }

            let nsText = (textView.text ?? "") as NSString
            let docLength = nsText.length
            let baseFont = UIFont.systemFont(ofSize: fontSize, weight: .regular)
            let defaultTypingAttrs: [NSAttributedString.Key: Any] = [
                .font: baseFont,
                .foregroundColor: UIColor.label,
            ]
            textView.typingAttributes = defaultTypingAttrs

            guard docLength > 0 else { return }

            let plan = LivePreviewFormatter.buildPlan(
                text: nsText as String,
                selectionStart: savedSelection.location,
                selectionEnd: savedSelection.location + savedSelection.length
            )

            let storage = textView.textStorage
            storage.beginEditing()
            let basePara = NSMutableParagraphStyle()
            basePara.lineSpacing = 4
            storage.setAttributes(
                [
                    .font: baseFont,
                    .foregroundColor: UIColor.label,
                    .paragraphStyle: basePara,
                ],
                range: NSRange(location: 0, length: docLength)
            )

            let hiddenFont = UIFont.systemFont(ofSize: 0.01, weight: .regular)
            for span in plan.styles {
                guard span.range.location >= 0, NSMaxRange(span.range) <= docLength else { continue }
                switch span.kind {
                case let .heading(level):
                    let hFont = LivePreviewFormatter.headingFont(level: level, baseSize: fontSize)
                    let para = NSMutableParagraphStyle()
                    para.lineSpacing = 3
                    para.paragraphSpacing = 6
                    storage.addAttributes([.font: hFont, .paragraphStyle: para], range: span.range)
                case .blockquote:
                    let qFont = UIFont.italicSystemFont(ofSize: fontSize)
                    storage.addAttributes([.font: qFont, .foregroundColor: UIColor.secondaryLabel], range: span.range)
                case let .bold(headingLevel):
                    let size = headingLevel.map { LivePreviewFormatter.headingPointSize(level: $0, baseSize: fontSize) } ?? fontSize
                    let bFont = UIFont.systemFont(ofSize: size, weight: .bold)
                    storage.addAttribute(.font, value: bFont, range: span.range)
                case let .italic(headingLevel):
                    let size = headingLevel.map { LivePreviewFormatter.headingPointSize(level: $0, baseSize: fontSize) } ?? fontSize
                    let iFont = UIFont.italicSystemFont(ofSize: size)
                    storage.addAttribute(.font, value: iFont, range: span.range)
                case let .boldItalic(headingLevel):
                    let size = headingLevel.map { LivePreviewFormatter.headingPointSize(level: $0, baseSize: fontSize) } ?? fontSize
                    let base = UIFont.systemFont(ofSize: size, weight: .bold)
                    if let desc = base.fontDescriptor.withSymbolicTraits([.traitBold, .traitItalic]) {
                        storage.addAttribute(.font, value: UIFont(descriptor: desc, size: size), range: span.range)
                    }
                case .strikethrough:
                    storage.addAttributes(
                        [.strikethroughStyle: NSUnderlineStyle.single.rawValue, .foregroundColor: UIColor.secondaryLabel],
                        range: span.range
                    )
                case .highlight:
                    storage.addAttribute(.backgroundColor, value: accentColor.withAlphaComponent(0.26), range: span.range)
                case .code:
                    let cFont = UIFont.monospacedSystemFont(ofSize: max(12, fontSize - 1), weight: .regular)
                    storage.addAttributes([.font: cFont, .backgroundColor: UIColor.tertiarySystemFill], range: span.range)
                case .math:
                    let mFont = UIFont.monospacedSystemFont(ofSize: max(12, fontSize - 0.5), weight: .regular)
                    storage.addAttributes([.font: mFont, .foregroundColor: accentColor], range: span.range)
                case .link:
                    storage.addAttributes(
                        [
                            .foregroundColor: accentColor,
                            .underlineStyle: NSUnderlineStyle.single.rawValue,
                        ],
                        range: span.range
                    )
                case .syntaxVisible:
                    storage.addAttribute(.foregroundColor, value: UIColor.secondaryLabel, range: span.range)
                case .syntaxHidden:
                    storage.addAttributes(
                        [
                            .font: hiddenFont,
                            .foregroundColor: UIColor.clear,
                            .underlineStyle: 0,
                            .strikethroughStyle: 0,
                            .backgroundColor: UIColor.clear,
                        ],
                        range: span.range
                    )
                }
            }
            storage.endEditing()

            // Match typing attributes at caret with active line heading size so typing on an active heading keeps size cleanly.
            let safeCaret = max(0, min(savedSelection.location, docLength))
            if safeCaret < docLength {
                let lineLevel = plan.headingLevel(at: safeCaret)
                if let level = lineLevel {
                    textView.typingAttributes = [
                        .font: LivePreviewFormatter.headingFont(level: level, baseSize: fontSize),
                        .foregroundColor: UIColor.label,
                    ]
                }
            }
        }
    }
}

enum LivePreviewFormatter {
    enum SpanKind: Equatable {
        case heading(Int)
        case blockquote
        case bold(headingLevel: Int?)
        case italic(headingLevel: Int?)
        case boldItalic(headingLevel: Int?)
        case strikethrough
        case highlight
        case code
        case math
        case link
        case syntaxVisible
        case syntaxHidden
    }

    struct StyledSpan: Equatable {
        let range: NSRange
        let kind: SpanKind
    }

    struct Plan {
        let styles: [StyledSpan]
        let headingLines: [(range: NSRange, level: Int)]

        func headingLevel(at location: Int) -> Int? {
            headingLines.first { location >= $0.range.location && location <= NSMaxRange($0.range) }?.level
        }
    }

    private struct LineEntry {
        let range: NSRange
        let isActive: Bool
    }

    private static let headingRegex = try! NSRegularExpression(pattern: #"^(#{1,6})([ \t]+)"#)
    private static let blockquoteRegex = try! NSRegularExpression(pattern: #"^(>[ \t]?)"#)
    private static let mathBlockRegex = try! NSRegularExpression(pattern: #"^\s*\$\$\s*$"#)
    private static let inlineRegex = try! NSRegularExpression(
        pattern: #"\$\$(.+?)\$\$|\$([^\$\n]+?)\$|`([^`\n]+?)`|!?\[\[([^\]\|\n]+?)\|([^\]\n]+?)\]\]|!?\[\[([^\]\n]+?)\]\]|\[([^\]\n]+?)\]\(([^)\n]+?)\)|==([^=\n]+?)==|~~([^~\n]+?)~~|\*\*\*([^\*\n]+?)\*\*\*|___([^_\n]+?)___|\*\*([^\*\n]+?)\*\*|__([^_\n]+?)__|(?<![A-Za-z0-9_])\*([^\*\n]+?)\*(?![A-Za-z0-9_])|(?<![A-Za-z0-9_])_([^_\n]+?)_(?![A-Za-z0-9_])"#
    )

    static func headingPointSize(level: Int, baseSize: CGFloat) -> CGFloat {
        switch level {
        case 1: return round(baseSize * 1.65)
        case 2: return round(baseSize * 1.38)
        case 3: return round(baseSize * 1.2)
        case 4: return round(baseSize * 1.1)
        default: return baseSize
        }
    }

    static func headingFont(level: Int, baseSize: CGFloat) -> UIFont {
        UIFont.systemFont(ofSize: headingPointSize(level: level, baseSize: baseSize), weight: .bold)
    }

    static func buildPlan(text: String, selectionStart: Int, selectionEnd: Int) -> Plan {
        let ns = text as NSString
        let docLen = ns.length
        guard docLen > 0 else { return Plan(styles: [], headingLines: []) }

        let selMin = max(0, min(selectionStart, docLen))
        let selMax = max(selMin, min(selectionEnd, docLen))

        var lines: [LineEntry] = []
        var pos = 0
        while pos < docLen {
            let lineRange = ns.lineRange(for: NSRange(location: pos, length: 0))
            var contentEnd = NSMaxRange(lineRange)
            while contentEnd > lineRange.location {
                let ch = ns.character(at: contentEnd - 1)
                if ch == 10 || ch == 13 {
                    contentEnd -= 1
                } else {
                    break
                }
            }
            let contentRange = NSRange(location: lineRange.location, length: contentEnd - lineRange.location)
            let active = (selMin == selMax)
                ? (selMin >= contentRange.location && selMin <= contentRange.upperBound)
                : (max(selMin, contentRange.location) <= min(selMax, contentRange.upperBound))
            lines.append(LineEntry(range: contentRange, isActive: active))
            pos = NSMaxRange(lineRange)
        }
        if docLen > 0 {
            let lastChar = ns.character(at: docLen - 1)
            if lastChar == 10 || lastChar == 13 {
                let trailingActive = (selMin >= docLen) || (selMax >= docLen)
                lines.append(LineEntry(range: NSRange(location: docLen, length: 0), isActive: trailingActive))
            }
        }

        // Pair multi-line $$ ... $$ math formula blocks so editing any line in a formula reveals its delimiters.
        var mathFenceLineIndices: Set<Int> = []
        var mathBodyLineIndices: Set<Int> = []
        var activeFormulaLineIndices: Set<Int> = []
        var openFenceIdx: Int?
        for idx in lines.indices {
            let lineRange = lines[idx].range
            let isFence = mathBlockRegex.firstMatch(in: text, range: lineRange) != nil
            if isFence {
                if let startIdx = openFenceIdx {
                    let anyActive = (startIdx...idx).contains { lines[$0].isActive }
                    mathFenceLineIndices.insert(startIdx)
                    mathFenceLineIndices.insert(idx)
                    if idx > startIdx + 1 {
                        for bodyIdx in (startIdx + 1)..<idx {
                            mathBodyLineIndices.insert(bodyIdx)
                        }
                    }
                    if anyActive {
                        for blockIdx in startIdx...idx {
                            activeFormulaLineIndices.insert(blockIdx)
                        }
                    }
                    openFenceIdx = nil
                } else {
                    openFenceIdx = idx
                }
            }
        }

        var spans: [StyledSpan] = []
        var headingLines: [(range: NSRange, level: Int)] = []

        for idx in lines.indices {
            let line = lines[idx]
            let lineRange = line.range
            guard lineRange.length > 0 else { continue }

            let isActive = line.isActive || activeFormulaLineIndices.contains(idx)
            let syntaxKind: SpanKind = isActive ? .syntaxVisible : .syntaxHidden

            if mathFenceLineIndices.contains(idx) {
                spans.append(StyledSpan(range: lineRange, kind: syntaxKind))
                continue
            }
            if mathBodyLineIndices.contains(idx) {
                spans.append(StyledSpan(range: lineRange, kind: .math))
                continue
            }

            var headingLevel: Int?
            var bodyRange = lineRange
            if let hMatch = headingRegex.firstMatch(in: text, range: lineRange) {
                let hashes = hMatch.range(at: 1)
                let prefixRange = NSRange(location: lineRange.location, length: NSMaxRange(hMatch.range(at: 2)) - lineRange.location)
                let level = hashes.length
                headingLevel = level
                headingLines.append((range: lineRange, level: level))
                spans.append(StyledSpan(range: lineRange, kind: .heading(level)))
                spans.append(StyledSpan(range: prefixRange, kind: syntaxKind))
                bodyRange = NSRange(
                    location: NSMaxRange(prefixRange),
                    length: NSMaxRange(lineRange) - NSMaxRange(prefixRange)
                )
            } else if let qMatch = blockquoteRegex.firstMatch(in: text, range: lineRange) {
                let prefixRange = qMatch.range(at: 1)
                bodyRange = NSRange(
                    location: NSMaxRange(prefixRange),
                    length: NSMaxRange(lineRange) - NSMaxRange(prefixRange)
                )
                if bodyRange.length > 0 {
                    spans.append(StyledSpan(range: bodyRange, kind: .blockquote))
                }
                spans.append(StyledSpan(range: prefixRange, kind: syntaxKind))
            }

            guard bodyRange.length > 0 else { continue }
            let matches = inlineRegex.matches(in: text, range: bodyRange)
            for m in matches {
                let full = m.range(at: 0)
                if m.range(at: 1).location != NSNotFound {
                    // $$formula$$
                    let content = m.range(at: 1)
                    spans.append(StyledSpan(range: content, kind: .math))
                    addWrapperSyntax(full: full, content: content, kind: syntaxKind, to: &spans)
                } else if m.range(at: 2).location != NSNotFound {
                    // $formula$
                    let content = m.range(at: 2)
                    spans.append(StyledSpan(range: content, kind: .math))
                    addWrapperSyntax(full: full, content: content, kind: syntaxKind, to: &spans)
                } else if m.range(at: 3).location != NSNotFound {
                    // `code`
                    let content = m.range(at: 3)
                    spans.append(StyledSpan(range: content, kind: .code))
                    addWrapperSyntax(full: full, content: content, kind: syntaxKind, to: &spans)
                } else if m.range(at: 4).location != NSNotFound {
                    // [[target|alias]] / ![[target|alias]]
                    let alias = m.range(at: 5)
                    spans.append(StyledSpan(range: alias, kind: .link))
                    addWrapperSyntax(full: full, content: alias, kind: syntaxKind, to: &spans)
                } else if m.range(at: 6).location != NSNotFound {
                    // [[target]] / ![[target]]
                    let target = m.range(at: 6)
                    spans.append(StyledSpan(range: target, kind: .link))
                    addWrapperSyntax(full: full, content: target, kind: syntaxKind, to: &spans)
                } else if m.range(at: 7).location != NSNotFound {
                    // [label](url)
                    let label = m.range(at: 7)
                    spans.append(StyledSpan(range: label, kind: .link))
                    addWrapperSyntax(full: full, content: label, kind: syntaxKind, to: &spans)
                } else if m.range(at: 9).location != NSNotFound {
                    // ==highlight==
                    let content = m.range(at: 9)
                    spans.append(StyledSpan(range: content, kind: .highlight))
                    addWrapperSyntax(full: full, content: content, kind: syntaxKind, to: &spans)
                } else if m.range(at: 10).location != NSNotFound {
                    // ~~strike~~
                    let content = m.range(at: 10)
                    spans.append(StyledSpan(range: content, kind: .strikethrough))
                    addWrapperSyntax(full: full, content: content, kind: syntaxKind, to: &spans)
                } else if let content = firstValidRange(in: m, groups: [11, 12]) {
                    spans.append(StyledSpan(range: content, kind: .boldItalic(headingLevel: headingLevel)))
                    addWrapperSyntax(full: full, content: content, kind: syntaxKind, to: &spans)
                } else if let content = firstValidRange(in: m, groups: [13, 14]) {
                    spans.append(StyledSpan(range: content, kind: .bold(headingLevel: headingLevel)))
                    addWrapperSyntax(full: full, content: content, kind: syntaxKind, to: &spans)
                } else if let content = firstValidRange(in: m, groups: [15, 16]) {
                    spans.append(StyledSpan(range: content, kind: .italic(headingLevel: headingLevel)))
                    addWrapperSyntax(full: full, content: content, kind: syntaxKind, to: &spans)
                }
            }
        }

        return Plan(styles: spans, headingLines: headingLines)
    }

    private static func firstValidRange(in match: NSTextCheckingResult, groups: [Int]) -> NSRange? {
        for g in groups {
            let r = match.range(at: g)
            if r.location != NSNotFound {
                return r
            }
        }
        return nil
    }

    private static func addWrapperSyntax(
        full: NSRange,
        content: NSRange,
        kind: SpanKind,
        to spans: inout [StyledSpan]
    ) {
        if content.location > full.location {
            spans.append(
                StyledSpan(
                    range: NSRange(location: full.location, length: content.location - full.location),
                    kind: kind
                )
            )
        }
        let fullEnd = NSMaxRange(full)
        let contentEnd = NSMaxRange(content)
        if fullEnd > contentEnd {
            spans.append(
                StyledSpan(
                    range: NSRange(location: contentEnd, length: fullEnd - contentEnd),
                    kind: kind
                )
            )
        }
    }
}
