import SwiftUI
import UniformTypeIdentifiers
import WebKit

struct NoteReaderWebView: UIViewRepresentable {
    let note: NoteView
    let info: VaultInfo
    let settings: MobileSettings?
    let themeCss: String
    let vaultRootURL: URL?
    let pendingHeading: String?
    let topSafeInset: CGFloat
    let bottomSafeInset: CGFloat
    let onOpenInternalLink: (String) -> Void
    let onSelectTag: (String) -> Void
    let onConsumedPendingHeading: () -> Void
    let onTapToEdit: (String?) -> Void

    static let assetScheme = "scoria-vault"

    func makeCoordinator() -> Coordinator {
        Coordinator(
            onOpenInternalLink: onOpenInternalLink,
            onSelectTag: onSelectTag,
            onConsumedPendingHeading: onConsumedPendingHeading,
            onTapToEdit: onTapToEdit
        )
    }

    func makeUIView(context: Context) -> WKWebView {
        let config = WKWebViewConfiguration()
        config.setURLSchemeHandler(context.coordinator.schemeHandler, forURLScheme: Self.assetScheme)
        let webView = WKWebView(frame: .zero, configuration: config)
        webView.navigationDelegate = context.coordinator
        webView.isOpaque = false
        webView.backgroundColor = .clear
        webView.scrollView.backgroundColor = .clear
        webView.scrollView.alwaysBounceHorizontal = false
        webView.scrollView.contentInsetAdjustmentBehavior = .never
        return webView
    }

    func updateUIView(_ webView: WKWebView, context: Context) {
        context.coordinator.schemeHandler.vaultRootURL = vaultRootURL
        context.coordinator.onOpenInternalLink = onOpenInternalLink
        context.coordinator.onSelectTag = onSelectTag
        context.coordinator.onConsumedPendingHeading = onConsumedPendingHeading
        context.coordinator.onTapToEdit = onTapToEdit
        context.coordinator.pendingHeading = pendingHeading

        let topInsetPx = Int(max(0, topSafeInset).rounded())
        let bottomInsetPx = Int(max(0, bottomSafeInset).rounded())
        let renderKey = "\(note.path)|\(note.html.hashValue)|\(settings?.hashToken ?? 0)|\(themeCss.hashValue)|\(topInsetPx)|\(bottomInsetPx)"
        if context.coordinator.lastRenderKey != renderKey {
            context.coordinator.lastRenderKey = renderKey
            let doc = MarkdownDocumentHTML.wrap(
                note: note,
                info: info,
                settings: settings,
                themeCss: themeCss,
                assetScheme: Self.assetScheme,
                topSafeInset: Double(topSafeInset),
                bottomSafeInset: Double(bottomSafeInset)
            )
            webView.loadHTMLString(doc, baseURL: nil)
        } else if let heading = pendingHeading, !heading.isEmpty {
            context.coordinator.scrollToHeading(heading, in: webView)
        }
    }

    final class Coordinator: NSObject, WKNavigationDelegate {
        let schemeHandler = VaultAssetSchemeHandler()
        var lastRenderKey: String?
        var pendingHeading: String?
        var onOpenInternalLink: (String) -> Void
        var onSelectTag: (String) -> Void
        var onConsumedPendingHeading: () -> Void
        var onTapToEdit: (String?) -> Void

        init(
            onOpenInternalLink: @escaping (String) -> Void,
            onSelectTag: @escaping (String) -> Void,
            onConsumedPendingHeading: @escaping () -> Void,
            onTapToEdit: @escaping (String?) -> Void
        ) {
            self.onOpenInternalLink = onOpenInternalLink
            self.onSelectTag = onSelectTag
            self.onConsumedPendingHeading = onConsumedPendingHeading
            self.onTapToEdit = onTapToEdit
        }

        func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
            if let heading = pendingHeading, !heading.isEmpty {
                scrollToHeading(heading, in: webView)
            }
        }

        func scrollToHeading(_ heading: String, in webView: WKWebView) {
            guard let data = try? JSONEncoder().encode(heading),
                  let literal = String(data: data, encoding: .utf8) else {
                return
            }
            webView.evaluateJavaScript("window.scoriaScrollToHeading && window.scoriaScrollToHeading(\(literal));")
            DispatchQueue.main.async {
                self.onConsumedPendingHeading()
            }
        }

        func webView(
            _ webView: WKWebView,
            decidePolicyFor navigationAction: WKNavigationAction,
            decisionHandler: @escaping (WKNavigationActionPolicy) -> Void
        ) {
            guard let url = navigationAction.request.url else {
                decisionHandler(.allow)
                return
            }

            if url.scheme == "scoria-nav" {
                let components = URLComponents(url: url, resolvingAgainstBaseURL: false)
                if url.host == "internal",
                   let href = components?.queryItems?.first(where: { $0.name == "href" })?.value {
                    DispatchQueue.main.async {
                        self.onOpenInternalLink(href)
                    }
                } else if url.host == "tag",
                          let tag = components?.queryItems?.first(where: { $0.name == "name" })?.value {
                    DispatchQueue.main.async {
                        self.onSelectTag(tag)
                    }
                } else if url.host == "edit" {
                    let rawHint = components?.queryItems?.first(where: { $0.name == "hint" })?.value
                    let hint = rawHint?.trimmingCharacters(in: .whitespacesAndNewlines)
                    DispatchQueue.main.async {
                        self.onTapToEdit((hint?.isEmpty == false) ? hint : nil)
                    }
                }
                decisionHandler(.cancel)
                return
            }

            if navigationAction.navigationType == .linkActivated,
               let scheme = url.scheme?.lowercased(),
               scheme == "http" || scheme == "https" || scheme == "mailto" {
                UIApplication.shared.open(url)
                decisionHandler(.cancel)
                return
            }

            decisionHandler(.allow)
        }
    }
}

final class VaultAssetSchemeHandler: NSObject, WKURLSchemeHandler {
    var vaultRootURL: URL?

    func webView(_ webView: WKWebView, start urlSchemeTask: WKURLSchemeTask) {
        guard let root = vaultRootURL?.standardizedFileURL,
              let url = urlSchemeTask.request.url else {
            urlSchemeTask.didFailWithError(URLError(.fileDoesNotExist))
            return
        }

        let rawRel = url.path.trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        let decodedRel = rawRel.removingPercentEncoding ?? rawRel
        let candidate = root.appendingPathComponent(decodedRel).standardizedFileURL

        guard candidate.path.hasPrefix(root.path + "/"),
              let data = try? Data(contentsOf: candidate) else {
            urlSchemeTask.didFailWithError(URLError(.fileDoesNotExist))
            return
        }

        let mime = UTType(filenameExtension: candidate.pathExtension)?.preferredMIMEType ?? "application/octet-stream"
        let response = URLResponse(
            url: url,
            mimeType: mime,
            expectedContentLength: data.count,
            textEncodingName: nil
        )
        urlSchemeTask.didReceive(response)
        urlSchemeTask.didReceive(data)
        urlSchemeTask.didFinish()
    }

    func webView(_ webView: WKWebView, stop urlSchemeTask: WKURLSchemeTask) {}
}
