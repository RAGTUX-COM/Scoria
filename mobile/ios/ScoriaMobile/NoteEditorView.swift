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

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 12) {
                Text("\(state.words) words · \(state.chars) chars")
                    .font(.caption.monospacedDigit())
                    .foregroundStyle(.secondary)
                Spacer()
                if state.crlf {
                    Text("CRLF")
                        .font(.caption2.monospaced())
                        .padding(.horizontal, 6)
                        .padding(.vertical, 2)
                        .background(Color(.tertiarySystemFill), in: Capsule())
                }
                if state.bom {
                    Text("BOM")
                        .font(.caption2.monospaced())
                        .padding(.horizontal, 6)
                        .padding(.vertical, 2)
                        .background(Color(.tertiarySystemFill), in: Capsule())
                }
                if state.dirty {
                    Text("Unsaved")
                        .font(.caption.weight(.medium))
                        .foregroundStyle(Color.accentColor)
                } else {
                    Text("Saved")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 6)
            .background(Color(.secondarySystemBackground))

            Divider()

            MarkdownTextView(
                text: state.text,
                fontSize: CGFloat(store.settings?.baseFontSize ?? 15),
                selStartUTF16: store.editorSelectionStartUTF16,
                selEndUTF16: store.editorSelectionEndUTF16,
                programmaticVersion: store.editorProgrammaticVersion,
                onTextOrSelectionChange: { updatedText, selStart, selEnd in
                    store.syncEditorInput(text: updatedText, selStart: selStart, selEnd: selEnd)
                }
            )
            .frame(maxWidth: .infinity, maxHeight: .infinity)

            Divider()

            EditorFormattingToolbar(
                canUndo: state.canUndo,
                canRedo: state.canRedo,
                onAction: { actionID in
                    store.runEditorAction(actionID)
                }
            )
        }
    }
}

private struct EditorFormattingToolbar: View {
    let canUndo: Bool
    let canRedo: Bool
    let onAction: (String) -> Void

    var body: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 4) {
                ToolbarIconButton(systemImage: "arrow.uturn.backward", label: "Undo", disabled: !canUndo) {
                    onAction("undo")
                }
                ToolbarIconButton(systemImage: "arrow.uturn.forward", label: "Redo", disabled: !canRedo) {
                    onAction("redo")
                }

                Divider()
                    .frame(height: 22)
                    .padding(.horizontal, 4)

                ForEach(EditorActionItem.obsidianToolbar) { item in
                    ToolbarIconButton(systemImage: item.systemImage, label: item.label, disabled: false) {
                        onAction(item.id)
                    }
                }
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 6)
        }
        .background(.bar)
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
                .font(.system(size: 16, weight: .medium))
                .frame(width: 36, height: 34)
                .contentShape(Rectangle())
        }
        .disabled(disabled)
        .accessibilityLabel(label)
    }
}

private struct MarkdownTextView: UIViewRepresentable {
    let text: String
    let fontSize: CGFloat
    let selStartUTF16: Int
    let selEndUTF16: Int
    let programmaticVersion: Int
    let onTextOrSelectionChange: (String, Int, Int) -> Void

    func makeCoordinator() -> Coordinator {
        Coordinator(onTextOrSelectionChange: onTextOrSelectionChange)
    }

    func makeUIView(context: Context) -> UITextView {
        let view = UITextView()
        view.delegate = context.coordinator
        view.font = UIFont.monospacedSystemFont(ofSize: fontSize, weight: .regular)
        view.adjustsFontForContentSizeCategory = true
        view.autocapitalizationType = .sentences
        view.autocorrectionType = .default
        view.smartQuotesType = .no
        view.smartDashesType = .no
        view.smartInsertDeleteType = .no
        view.alwaysBounceVertical = true
        view.keyboardDismissMode = .interactive
        view.textContainerInset = UIEdgeInsets(top: 16, left: 14, bottom: 96, right: 14)
        view.backgroundColor = .systemBackground
        return view
    }

    func updateUIView(_ uiView: UITextView, context: Context) {
        context.coordinator.onTextOrSelectionChange = onTextOrSelectionChange
        if uiView.font?.pointSize != fontSize {
            uiView.font = UIFont.monospacedSystemFont(ofSize: fontSize, weight: .regular)
        }
        guard context.coordinator.appliedVersion != programmaticVersion else {
            return
        }
        context.coordinator.isApplyingProgrammaticUpdate = true
        defer {
            context.coordinator.isApplyingProgrammaticUpdate = false
            context.coordinator.appliedVersion = programmaticVersion
        }

        if uiView.text != text {
            uiView.text = text
        }
        let maxLen = (uiView.text as NSString).length
        let start = max(0, min(selStartUTF16, maxLen))
        let end = max(start, min(selEndUTF16, maxLen))
        uiView.selectedRange = NSRange(location: start, length: end - start)
    }

    final class Coordinator: NSObject, UITextViewDelegate {
        var appliedVersion = -1
        var isApplyingProgrammaticUpdate = false
        var onTextOrSelectionChange: (String, Int, Int) -> Void

        init(onTextOrSelectionChange: @escaping (String, Int, Int) -> Void) {
            self.onTextOrSelectionChange = onTextOrSelectionChange
        }

        func textViewDidChange(_ textView: UITextView) {
            guard !isApplyingProgrammaticUpdate else { return }
            let range = textView.selectedRange
            onTextOrSelectionChange(textView.text ?? "", range.location, range.location + range.length)
        }

        func textViewDidChangeSelection(_ textView: UITextView) {
            guard !isApplyingProgrammaticUpdate else { return }
            let range = textView.selectedRange
            onTextOrSelectionChange(textView.text ?? "", range.location, range.location + range.length)
        }
    }
}
