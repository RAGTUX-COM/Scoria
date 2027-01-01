import Foundation

enum MarkdownDocumentHTML {
    private struct EmbedPayload: Encodable {
        let target: String
        let displayText: String?
        let resolvedPath: String?
        let kind: String?
        let embeddedHtml: String?
    }

    static func wrap(
        note: NoteView,
        info: VaultInfo,
        settings: MobileSettings? = nil,
        themeCss: String = "",
        assetScheme: String,
        topSafeInset: Double = 0,
        bottomSafeInset: Double = 0
    ) -> String {
        let showTitle = settings?.showInlineTitle ?? true
        let propertiesMode = settings?.propertiesInDocument ?? "visible"
        let readable = settings?.readableLineLength ?? info.readableLineLength
        let themeMode = settings?.theme ?? info.theme ?? "system"

        let propertiesHTML = renderPropertiesSection(
            note: note,
            mode: propertiesMode
        )
        let noteTitle = displayTitle(for: note.path)
        let hasDuplicateLeadingHeading: Bool = {
            guard let first = note.headings.first, first.level == 1 else { return false }
            let trimmedHeading = first.heading.trimmingCharacters(in: .whitespacesAndNewlines)
            guard trimmedHeading.caseInsensitiveCompare(noteTitle) == .orderedSame else { return false }
            return note.html.trimmingCharacters(in: .whitespacesAndNewlines).lowercased().hasPrefix("<h1")
        }()
        let titleHTML = (showTitle && !hasDuplicateLeadingHeading)
            ? "<div class=\"inline-title\">\(escapeHTML(noteTitle))</div>"
            : ""
        let topPadPx = Int(max(0, topSafeInset).rounded()) + 58
        let bottomPadPx = Int(max(0, bottomSafeInset).rounded()) + 88
        let maxWidthRule = readable ? "max-width: 720px;" : "max-width: none;"
        let themeBlock = themeStylesBlock(for: themeMode)
        let bodyClass = switch themeMode {
        case "moonstone": "theme-light"
        case "obsidian": "theme-dark"
        default: ""
        }
        let safeCustomCSS = themeCss.replacingOccurrences(of: "</style", with: "<\\/style")

        let embedsJSON = encodeJSONForScriptTag(note.embeds.map {
            EmbedPayload(
                target: $0.target,
                displayText: $0.displayText,
                resolvedPath: $0.resolvedPath,
                kind: $0.kind,
                embeddedHtml: $0.embeddedHtml
            )
        })
        let resolvedLinksJSON = encodeJSONForScriptTag(
            Dictionary(
                uniqueKeysWithValues: note.links.compactMap { link in
                    link.resolvedPath.map { (link.link, $0) }
                }
            )
        )

        return """
        <!DOCTYPE html>
        <html>
        <head>
        <meta charset="utf-8">
        <meta name="viewport" content="width=device-width, initial-scale=1.0, maximum-scale=5.0, viewport-fit=cover">
        <style>
          \(themeBlock)
          * { box-sizing: border-box; }
          html, body {
            margin: 0;
            padding: 0;
            background: var(--bg);
            color: var(--fg);
            font-family: -apple-system, BlinkMacSystemFont, "SF Pro Text", sans-serif;
            font-size: var(--font-text-size, 16px);
            line-height: 1.65;
            -webkit-text-size-adjust: 100%;
          }
          main.note-reader {
            \(maxWidthRule)
            min-height: 100vh;
            margin: 0 auto;
            padding: max(\(topPadPx)px, calc(env(safe-area-inset-top, 0px) + 58px)) 20px max(\(bottomPadPx)px, calc(env(safe-area-inset-bottom, 0px) + 88px)) 20px;
          }
          article#note-body > :first-child {
            margin-top: 0;
          }
          .inline-title {
            font-size: 1.75em;
            font-weight: 700;
            line-height: 1.25;
            margin: 0 0 14px 0;
            letter-spacing: -0.02em;
          }
          details.metadata-container {
            background: var(--surface);
            border: 1px solid var(--border);
            border-radius: 10px;
            padding: 8px 12px;
            margin: 0 0 18px 0;
            font-size: 0.9em;
          }
          details.metadata-container summary {
            cursor: pointer;
            font-weight: 600;
            color: var(--muted);
            list-style-position: inside;
          }
          .metadata-grid {
            display: grid;
            grid-template-columns: minmax(90px, auto) 1fr;
            gap: 8px 12px;
            margin-top: 10px;
            align-items: start;
          }
          .metadata-key {
            color: var(--muted);
            font-weight: 500;
            word-break: break-word;
          }
          .metadata-val {
            display: flex;
            flex-wrap: wrap;
            gap: 6px;
            align-items: center;
          }
          .metadata-pill {
            background: var(--accent-soft);
            color: var(--accent);
            border-radius: 999px;
            padding: 2px 9px;
            font-size: 0.82em;
            font-weight: 500;
          }
          h1, h2, h3, h4, h5, h6 {
            line-height: 1.3;
            margin: 1.35em 0 0.55em 0;
            font-weight: 700;
            scroll-margin-top: 16px;
          }
          h1 { font-size: 1.55em; }
          h2 { font-size: 1.32em; }
          h3 { font-size: 1.15em; }
          p { margin: 0 0 0.95em 0; }
          a { color: var(--accent); text-decoration: none; }
          a.internal-link { text-decoration: underline; text-decoration-color: color-mix(in srgb, var(--accent) 48%, transparent); }
          a.internal-link.is-unresolved { opacity: 0.62; }
          a.tag {
            display: inline-block;
            background: var(--accent-soft);
            color: var(--accent);
            border-radius: 999px;
            padding: 1px 8px;
            font-size: 0.85em;
            font-weight: 500;
          }
          blockquote {
            margin: 0.9em 0;
            padding: 2px 0 2px 14px;
            border-left: 3px solid var(--accent);
            color: var(--muted);
          }
          .callout {
            background: var(--callout-bg);
            border-left: 4px solid var(--accent);
            border-radius: 8px;
            padding: 10px 14px;
            margin: 1em 0;
          }
          .callout-title { font-weight: 700; margin-bottom: 4px; }
          pre {
            background: var(--code-bg);
            border: 1px solid var(--border);
            border-radius: 8px;
            padding: 12px;
            overflow-x: auto;
            font-size: 0.88em;
            line-height: 1.45;
          }
          code {
            font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
            background: var(--code-bg);
            padding: 1px 5px;
            border-radius: 4px;
            font-size: 0.9em;
          }
          pre code { background: transparent; padding: 0; }
          table {
            width: 100%;
            border-collapse: collapse;
            margin: 1em 0;
            display: block;
            overflow-x: auto;
          }
          th, td {
            border: 1px solid var(--border);
            padding: 7px 10px;
            text-align: left;
          }
          th { background: var(--surface); font-weight: 600; }
          hr { border: 0; border-top: 1px solid var(--border); margin: 1.5em 0; }
          img, .internal-embed-image {
            max-width: 100%;
            height: auto;
            border-radius: 8px;
            display: block;
            margin: 10px 0;
          }
          .markdown-embed {
            border-left: 3px solid var(--accent);
            background: var(--surface);
            border-radius: 8px;
            padding: 10px 14px;
            margin: 12px 0;
          }
          .markdown-embed-header {
            display: flex;
            justify-content: space-between;
            align-items: center;
            font-size: 0.85em;
            font-weight: 600;
            color: var(--muted);
            margin-bottom: 6px;
          }
          .markdown-embed-content > :last-child { margin-bottom: 0; }
          .embed-placeholder {
            display: inline-flex;
            align-items: center;
            gap: 6px;
            background: var(--surface);
            border: 1px dashed var(--border);
            border-radius: 8px;
            padding: 6px 10px;
            font-size: 0.88em;
            color: var(--muted);
            margin: 6px 0;
          }
          ul.contains-task-list { list-style: none; padding-left: 6px; }
          li.task-list-item input[type="checkbox"] { margin-right: 6px; accent-color: var(--accent); }
          .heading-highlight {
            background: var(--accent-soft);
            border-radius: 6px;
            transition: background 0.6s ease;
          }
        </style>
        <style id="scoria-vault-theme">
        \(safeCustomCSS)
        </style>
        </head>
        <body class="\(bodyClass)">
        <main class="note-reader">
          \(titleHTML)
          \(propertiesHTML)
          <article id="note-body">
            \(note.html)
          </article>
        </main>
        <script id="scoria-embeds" type="application/json">\(embedsJSON)</script>
        <script id="scoria-links" type="application/json">\(resolvedLinksJSON)</script>
        <script>
        (function () {
          var assetScheme = \(encodeJSONForScriptTag(assetScheme));
          if (!document.body.classList.contains('theme-light') && !document.body.classList.contains('theme-dark')) {
            var isDark = window.matchMedia && window.matchMedia('(prefers-color-scheme: dark)').matches;
            document.body.classList.add(isDark ? 'theme-dark' : 'theme-light');
          }
          var embeds = JSON.parse(document.getElementById('scoria-embeds').textContent || '[]');
          var resolvedLinks = JSON.parse(document.getElementById('scoria-links').textContent || '{}');
          var embedByTarget = Object.create(null);
          embeds.forEach(function (item) { embedByTarget[item.target] = item; });

          document.querySelectorAll('a.internal-link').forEach(function (a) {
            var href = a.getAttribute('data-href') || a.getAttribute('href') || '';
            if (!href.startsWith('#') && !Object.prototype.hasOwnProperty.call(resolvedLinks, href)) {
              a.classList.add('is-unresolved');
            }
          });

          document.querySelectorAll('span.internal-embed').forEach(function (span) {
            var src = span.getAttribute('src') || '';
            var alt = span.getAttribute('alt') || src;
            var meta = embedByTarget[src];
            if (!meta || !meta.resolvedPath) {
              var missing = document.createElement('span');
              missing.className = 'embed-placeholder';
              missing.textContent = (alt || src) + ' (unresolved)';
              span.replaceWith(missing);
              return;
            }
            if (meta.kind === 'image') {
              var img = document.createElement('img');
              img.className = 'internal-embed-image';
              img.alt = alt;
              var encodedPath = meta.resolvedPath.split('/').map(encodeURIComponent).join('/');
              img.src = assetScheme + '://asset/' + encodedPath;
              span.replaceWith(img);
              return;
            }
            if (meta.kind === 'markdown' && meta.embeddedHtml) {
              var box = document.createElement('div');
              box.className = 'markdown-embed';
              var hdr = document.createElement('div');
              hdr.className = 'markdown-embed-header';
              var title = document.createElement('span');
              title.textContent = src;
              var openLink = document.createElement('a');
              openLink.className = 'internal-link';
              openLink.setAttribute('data-href', src);
              openLink.setAttribute('href', src);
              openLink.textContent = 'Open';
              hdr.appendChild(title);
              hdr.appendChild(openLink);
              var content = document.createElement('div');
              content.className = 'markdown-embed-content';
              content.innerHTML = meta.embeddedHtml;
              box.appendChild(hdr);
              box.appendChild(content);
              span.replaceWith(box);
              return;
            }
            var card = document.createElement('a');
            card.className = 'embed-placeholder internal-link';
            card.setAttribute('data-href', src);
            card.setAttribute('href', src);
            card.textContent = (meta.displayText || src) + ' [' + (meta.kind || 'file') + ']';
            span.replaceWith(card);
          });

          document.addEventListener('click', function (ev) {
            var anchor = ev.target && ev.target.closest ? ev.target.closest('a') : null;
            if (anchor) {
              if (anchor.classList.contains('internal-link')) {
                ev.preventDefault();
                var target = anchor.getAttribute('data-href') || anchor.getAttribute('href') || '';
                if (target.startsWith('#')) {
                  window.scoriaScrollToHeading(target.slice(1));
                  return;
                }
                window.location.href = 'scoria-nav://internal?href=' + encodeURIComponent(target);
                return;
              }
              if (anchor.classList.contains('tag')) {
                ev.preventDefault();
                var tag = anchor.textContent || anchor.getAttribute('href') || '';
                window.location.href = 'scoria-nav://tag?name=' + encodeURIComponent(tag);
              }
              return;
            }
            if (ev.target && ev.target.closest && ev.target.closest('summary, details > summary, input, button, select, textarea')) {
              return;
            }
            var sel = window.getSelection ? window.getSelection().toString() : '';
            if (sel && sel.trim().length > 0) {
              return;
            }
            var block = ev.target && ev.target.closest
              ? ev.target.closest('p, h1, h2, h3, h4, h5, h6, li, blockquote, pre, td, th, .inline-title')
              : null;
            var hint = block ? (block.textContent || '').trim().slice(0, 120) : '';
            window.location.href = 'scoria-nav://edit?hint=' + encodeURIComponent(hint);
          });

          window.scoriaScrollToHeading = function (rawHeading) {
            var needle = (rawHeading || '').trim().toLowerCase();
            if (!needle) return;
            var headings = document.querySelectorAll('h1, h2, h3, h4, h5, h6');
            for (var i = 0; i < headings.length; i++) {
              var h = headings[i];
              var attr = (h.getAttribute('data-heading') || '').trim().toLowerCase();
              var text = (h.textContent || '').trim().toLowerCase();
              if (attr === needle || text === needle) {
                h.scrollIntoView({ behavior: 'smooth', block: 'start' });
                h.classList.add('heading-highlight');
                setTimeout(function () { h.classList.remove('heading-highlight'); }, 900);
                return;
              }
            }
          };
        })();
        </script>
        </body>
        </html>
        """
    }

    static func displayTitle(for path: String) -> String {
        let last = (path as NSString).lastPathComponent
        return last.hasSuffix(".md") ? String(last.dropLast(3)) : last
    }

    private static func themeStylesBlock(for themeMode: String) -> String {
        let lightVars = """
          --bg: #ffffff;
          --fg: #221f1f;
          --muted: #6b6b6b;
          --surface: #f5f4f2;
          --border: rgba(34, 31, 31, 0.12);
          --accent: #ff5721;
          --accent-soft: color-mix(in srgb, var(--accent) 14%, transparent);
          --code-bg: #f3f1ee;
          --callout-bg: color-mix(in srgb, var(--accent) 9%, transparent);
        """
        let darkVars = """
          --bg: transparent;
          --fg: #ece9e6;
          --muted: #9e9a95;
          --surface: #1c1c1e;
          --border: rgba(255, 255, 255, 0.12);
          --accent: #ff6f21;
          --accent-soft: color-mix(in srgb, var(--accent) 18%, transparent);
          --code-bg: #1c1c1e;
          --callout-bg: color-mix(in srgb, var(--accent) 12%, transparent);
        """

        switch themeMode {
        case "moonstone":
            return ":root { color-scheme: light;\n\(lightVars)\n}"
        case "obsidian":
            return ":root { color-scheme: dark;\n\(darkVars)\n}"
        default:
            return """
            :root {
              color-scheme: light dark;
              \(lightVars)
            }
            @media (prefers-color-scheme: dark) {
              :root {
                \(darkVars)
              }
            }
            """
        }
    }

    private static func renderPropertiesSection(note: NoteView, mode: String) -> String {
        guard !note.properties.isEmpty else { return "" }
        if mode == "hidden" {
            return ""
        }
        if mode == "source", let rawYaml = extractRawFrontmatterBlock(note.content) {
            return "<pre class=\"frontmatter-source\"><code>\(escapeHTML(rawYaml))</code></pre>"
        }

        let rows = note.properties.map { item in
            let valueMarkup: String
            switch item.valueType {
            case "checkbox":
                let checked = item.values.first == "true" ? "checked" : ""
                valueMarkup = "<input type=\"checkbox\" disabled \(checked)>"
            case "empty":
                valueMarkup = "<span style=\"color:var(--muted)\">Empty</span>"
            case "tags", "aliases", "multitext":
                valueMarkup = item.values.map { "<span class=\"metadata-pill\">\(escapeHTML($0))</span>" }.joined()
            default:
                valueMarkup = "<span>\(escapeHTML(item.values.joined(separator: ", ")))</span>"
            }
            return """
            <div class="metadata-key">\(escapeHTML(item.key))</div>
            <div class="metadata-val">\(valueMarkup)</div>
            """
        }.joined(separator: "\n")

        return """
        <details class="metadata-container" open>
          <summary>Properties (\(note.properties.count))</summary>
          <div class="metadata-grid">
            \(rows)
          </div>
        </details>
        """
    }

    private static func extractRawFrontmatterBlock(_ content: String) -> String? {
        let normalized = content.replacingOccurrences(of: "\u{feff}", with: "")
            .replacingOccurrences(of: "\r\n", with: "\n")
        guard normalized.hasPrefix("---\n") else { return nil }
        let rest = String(normalized.dropFirst(4))
        guard let closeRange = rest.range(of: "\n---") else { return nil }
        return "---\n\(rest[..<closeRange.lowerBound])\n---"
    }

    private static func encodeJSONForScriptTag<T: Encodable>(_ value: T) -> String {
        guard let data = try? JSONEncoder().encode(value),
              let raw = String(data: data, encoding: .utf8) else {
            return "null"
        }
        return raw.replacingOccurrences(of: "</", with: "<\\/")
    }

    private static func escapeHTML(_ text: String) -> String {
        text
            .replacingOccurrences(of: "&", with: "&amp;")
            .replacingOccurrences(of: "<", with: "&lt;")
            .replacingOccurrences(of: ">", with: "&gt;")
            .replacingOccurrences(of: "\"", with: "&quot;")
    }
}
