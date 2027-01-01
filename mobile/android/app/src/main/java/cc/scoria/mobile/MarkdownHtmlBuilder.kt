package cc.scoria.mobile

import kotlinx.serialization.Serializable
import kotlinx.serialization.encodeToString

object MarkdownHtmlBuilder {
    const val ASSET_BASE_URL = "https://scoria.local/vault/"

    @Serializable
    private data class EmbedPayload(
        val target: String,
        val displayText: String?,
        val resolvedPath: String?,
        val kind: String?,
        val embeddedHtml: String?,
    )

    fun displayTitle(path: String): String {
        val last = path.substringAfterLast('/')
        return if (last.endsWith(".md")) last.dropLast(3) else last
    }

    fun wrap(
        note: NoteView,
        info: VaultInfo,
        settings: MobileSettings? = null,
        themeCss: String = "",
        assetBaseUrl: String = ASSET_BASE_URL,
        topSafeInsetDp: Int = 0,
        bottomSafeInsetDp: Int = 0,
    ): String {
        val showTitle = settings?.showInlineTitle ?: true
        val propertiesMode = settings?.propertiesInDocument ?: "visible"
        val readable = settings?.readableLineLength ?: info.readableLineLength
        val themeMode = settings?.theme ?: info.theme ?: "system"

        val propertiesHtml = renderProperties(note, propertiesMode)
        val noteTitle = displayTitle(note.path)
        val firstHeading = note.headings.firstOrNull()
        val hasDuplicateLeadingHeading = firstHeading != null &&
            firstHeading.level == 1 &&
            firstHeading.heading.trim().equals(noteTitle, ignoreCase = true) &&
            note.html.trimStart().startsWith("<h1", ignoreCase = true)
        val titleHtml = if (showTitle && !hasDuplicateLeadingHeading) {
            "<div class=\"inline-title\">${escapeHtml(noteTitle)}</div>"
        } else {
            ""
        }
        val topPadPx = maxOf(0, topSafeInsetDp) + 60
        val bottomPadPx = maxOf(0, bottomSafeInsetDp) + 92
        val maxWidthRule = if (readable) "max-width: 720px;" else "max-width: none;"
        val themeBlock = themeStylesBlock(themeMode)
        val bodyClass = when (themeMode) {
            "moonstone" -> "theme-light"
            "obsidian" -> "theme-dark"
            else -> ""
        }
        val safeCustomCss = themeCss.replace("</style", "<\\/style")

        val embedsJson = ScoriaJson.codec.encodeToString(
            note.embeds.map {
                EmbedPayload(
                    target = it.target,
                    displayText = it.displayText,
                    resolvedPath = it.resolvedPath,
                    kind = it.kind,
                    embeddedHtml = it.embeddedHtml,
                )
            }
        ).replace("</", "<\\/")
        val resolvedLinksJson = ScoriaJson.codec.encodeToString(
            note.links.mapNotNull { link -> link.resolvedPath?.let { link.link to it } }.toMap()
        ).replace("</", "<\\/")
        val baseUrlLiteral = ScoriaJson.codec.encodeToString(assetBaseUrl).replace("</", "<\\/")

        return """
        <!DOCTYPE html>
        <html>
        <head>
        <meta charset="utf-8">
        <meta name="viewport" content="width=device-width, initial-scale=1.0, maximum-scale=5.0">
        <style>
          $themeBlock
          * { box-sizing: border-box; }
          html, body {
            margin: 0;
            padding: 0;
            background: var(--bg);
            color: var(--fg);
            font-family: sans-serif;
            font-size: var(--font-text-size, 16px);
            line-height: 1.65;
          }
          main.note-reader {
            $maxWidthRule
            min-height: 100vh;
            margin: 0 auto;
            padding: ${topPadPx}px 20px ${bottomPadPx}px 20px;
          }
          article#note-body > :first-child {
            margin-top: 0;
          }
          .inline-title {
            font-size: 1.75em;
            font-weight: 700;
            line-height: 1.25;
            margin: 0 0 14px 0;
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
          }
          .metadata-grid {
            display: grid;
            grid-template-columns: minmax(90px, auto) 1fr;
            gap: 8px 12px;
            margin-top: 10px;
            align-items: start;
          }
          .metadata-key { color: var(--muted); font-weight: 500; word-break: break-word; }
          .metadata-val { display: flex; flex-wrap: wrap; gap: 6px; align-items: center; }
          .metadata-pill {
            background: var(--accent-soft);
            color: var(--accent);
            border-radius: 999px;
            padding: 2px 9px;
            font-size: 0.82em;
            font-weight: 500;
          }
          h1, h2, h3, h4, h5, h6 { line-height: 1.3; margin: 1.35em 0 0.55em 0; font-weight: 700; }
          h1 { font-size: 1.55em; }
          h2 { font-size: 1.32em; }
          h3 { font-size: 1.15em; }
          p { margin: 0 0 0.95em 0; }
          a { color: var(--accent); text-decoration: none; }
          a.internal-link { text-decoration: underline; text-decoration-color: rgba(255, 87, 33, 0.45); }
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
          }
          code {
            font-family: monospace;
            background: var(--code-bg);
            padding: 1px 5px;
            border-radius: 4px;
            font-size: 0.9em;
          }
          pre code { background: transparent; padding: 0; }
          table { width: 100%; border-collapse: collapse; margin: 1em 0; display: block; overflow-x: auto; }
          th, td { border: 1px solid var(--border); padding: 7px 10px; text-align: left; }
          th { background: var(--surface); font-weight: 600; }
          hr { border: 0; border-top: 1px solid var(--border); margin: 1.5em 0; }
          img, .internal-embed-image { max-width: 100%; height: auto; border-radius: 8px; display: block; margin: 10px 0; }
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
          .embed-placeholder {
            display: inline-flex;
            align-items: center;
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
          .heading-highlight { background: var(--accent-soft); border-radius: 6px; }
        </style>
        <style id="scoria-vault-theme">
        $safeCustomCss
        </style>
        </head>
        <body class="$bodyClass">
        <main class="note-reader">
          $titleHtml
          $propertiesHtml
          <article id="note-body">
            ${note.html}
          </article>
        </main>
        <script id="scoria-embeds" type="application/json">$embedsJson</script>
        <script id="scoria-links" type="application/json">$resolvedLinksJson</script>
        <script>
        (function () {
          var assetBaseUrl = $baseUrlLiteral;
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
              img.src = assetBaseUrl + meta.resolvedPath.split('/').map(encodeURIComponent).join('/');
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
        """.trimIndent()
    }

    private fun themeStylesBlock(themeMode: String): String {
        val lightVars = """
          --bg: #ffffff;
          --fg: #221f1f;
          --muted: #6b6b6b;
          --surface: #f5f4f2;
          --border: rgba(34, 31, 31, 0.12);
          --accent: #ff5721;
          --accent-soft: rgba(255, 87, 33, 0.14);
          --code-bg: #f3f1ee;
          --callout-bg: rgba(255, 87, 33, 0.09);
        """.trimIndent()
        val darkVars = """
          --bg: transparent;
          --fg: #ece9e6;
          --muted: #9e9a95;
          --surface: #1c1c1e;
          --border: rgba(255, 255, 255, 0.12);
          --accent: #ff6f21;
          --accent-soft: rgba(255, 111, 33, 0.18);
          --code-bg: #1c1c1e;
          --callout-bg: rgba(255, 111, 33, 0.12);
        """.trimIndent()

        return when (themeMode) {
            "moonstone" -> ":root { color-scheme: light;\n$lightVars\n}"
            "obsidian" -> ":root { color-scheme: dark;\n$darkVars\n}"
            else -> """
            :root {
              color-scheme: light dark;
              $lightVars
            }
            @media (prefers-color-scheme: dark) {
              :root {
                $darkVars
              }
            }
            """.trimIndent()
        }
    }

    private fun renderProperties(note: NoteView, mode: String): String {
        if (note.properties.isEmpty() || mode == "hidden") return ""
        if (mode == "source") {
            extractRawFrontmatterBlock(note.content)?.let { raw ->
                return "<pre class=\"frontmatter-source\"><code>${escapeHtml(raw)}</code></pre>"
            }
        }
        val rows = note.properties.joinToString("\n") { item ->
            val valueMarkup = when (item.valueType) {
                "checkbox" -> {
                    val checked = if (item.values.firstOrNull() == "true") "checked" else ""
                    "<input type=\"checkbox\" disabled $checked>"
                }
                "empty" -> "<span style=\"color:var(--muted)\">Empty</span>"
                "tags", "aliases", "multitext" -> item.values.joinToString("") {
                    "<span class=\"metadata-pill\">${escapeHtml(it)}</span>"
                }
                else -> "<span>${escapeHtml(item.values.joinToString(", "))}</span>"
            }
            "<div class=\"metadata-key\">${escapeHtml(item.key)}</div><div class=\"metadata-val\">$valueMarkup</div>"
        }
        return """
        <details class="metadata-container" open>
          <summary>Properties (${note.properties.size})</summary>
          <div class="metadata-grid">
            $rows
          </div>
        </details>
        """.trimIndent()
    }

    private fun extractRawFrontmatterBlock(content: String): String? {
        val normalized = content.removePrefix("\uFEFF").replace("\r\n", "\n")
        if (!normalized.startsWith("---\n")) return null
        val rest = normalized.removePrefix("---\n")
        val endIdx = rest.indexOf("\n---")
        if (endIdx < 0) return null
        return "---\n${rest.substring(0, endIdx)}\n---"
    }

    private fun escapeHtml(text: String): String = text
        .replace("&", "&amp;")
        .replace("<", "&lt;")
        .replace(">", "&gt;")
        .replace("\"", "&quot;")
}
