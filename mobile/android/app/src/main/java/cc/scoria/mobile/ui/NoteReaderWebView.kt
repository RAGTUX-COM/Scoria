package cc.scoria.mobile.ui

import android.annotation.SuppressLint
import android.content.Intent
import android.net.Uri
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Modifier
import androidx.compose.ui.viewinterop.AndroidView
import cc.scoria.mobile.MarkdownHtmlBuilder
import cc.scoria.mobile.MobileSettings
import cc.scoria.mobile.NoteView
import cc.scoria.mobile.VaultInfo
import java.io.File
import java.net.URLConnection
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json

@SuppressLint("SetJavaScriptEnabled")
@Composable
fun NoteReaderWebView(
    note: NoteView,
    info: VaultInfo,
    settings: MobileSettings?,
    themeCss: String,
    vaultRootPath: String?,
    pendingHeading: String?,
    onOpenInternalLink: (String) -> Unit,
    onSelectTag: (String) -> Unit,
    onConsumedPendingHeading: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val currentOpenLink by rememberUpdatedState(onOpenInternalLink)
    val currentSelectTag by rememberUpdatedState(onSelectTag)
    val currentConsumedHeading by rememberUpdatedState(onConsumedPendingHeading)
    val currentRootPath by rememberUpdatedState(vaultRootPath)
    val currentPendingHeading by rememberUpdatedState(pendingHeading)

    val stateHolder = remember { WebRenderState() }

    AndroidView(
        modifier = modifier,
        factory = { context ->
            WebView(context).apply {
                this.settings.javaScriptEnabled = true
                this.settings.domStorageEnabled = false
                this.settings.allowFileAccess = false
                webViewClient = object : WebViewClient() {
                    override fun shouldOverrideUrlLoading(
                        view: WebView?,
                        request: WebResourceRequest?,
                    ): Boolean {
                        val url = request?.url ?: return false
                        if (url.scheme == "scoria-nav") {
                            when (url.host) {
                                "internal" -> {
                                    url.getQueryParameter("href")?.let { currentOpenLink(it) }
                                }
                                "tag" -> {
                                    url.getQueryParameter("name")?.let { currentSelectTag(it) }
                                }
                            }
                            return true
                        }
                        val scheme = url.scheme?.lowercase()
                        if (scheme == "http" || scheme == "https" || scheme == "mailto") {
                            context.startActivity(Intent(Intent.ACTION_VIEW, url))
                            return true
                        }
                        return false
                    }

                    override fun shouldInterceptRequest(
                        view: WebView?,
                        request: WebResourceRequest?,
                    ): WebResourceResponse? {
                        val url = request?.url ?: return null
                        val urlString = url.toString()
                        if (!urlString.startsWith(MarkdownHtmlBuilder.ASSET_BASE_URL)) {
                            return null
                        }
                        val root = currentRootPath?.let(::File)?.canonicalFile ?: return null
                        val encodedRel = urlString.removePrefix(MarkdownHtmlBuilder.ASSET_BASE_URL)
                        val rel = Uri.decode(encodedRel)
                        val candidate = File(root, rel).canonicalFile
                        if (!candidate.path.startsWith(root.path + File.separator) || !candidate.isFile) {
                            return null
                        }
                        val mime = URLConnection.guessContentTypeFromName(candidate.name)
                            ?: "application/octet-stream"
                        return WebResourceResponse(mime, null, candidate.inputStream())
                    }

                    override fun onPageFinished(view: WebView?, url: String?) {
                        val heading = currentPendingHeading
                        if (view != null && !heading.isNullOrBlank()) {
                            scrollToHeading(view, heading)
                            currentConsumedHeading()
                        }
                    }
                }
            }
        },
        update = { webView ->
            val key = "${note.path}|${note.html.hashCode()}|${settings?.hashCode() ?: 0}|${themeCss.hashCode()}"
            if (stateHolder.lastRenderKey != key) {
                stateHolder.lastRenderKey = key
                val htmlDoc = MarkdownHtmlBuilder.wrap(note, info, settings = settings, themeCss = themeCss)
                webView.loadDataWithBaseURL(
                    "https://scoria.local/",
                    htmlDoc,
                    "text/html",
                    "UTF-8",
                    null,
                )
            } else if (!pendingHeading.isNullOrBlank()) {
                scrollToHeading(webView, pendingHeading)
                onConsumedPendingHeading()
            }
        },
    )
}

private class WebRenderState {
    var lastRenderKey: String? = null
}

private fun scrollToHeading(webView: WebView, heading: String) {
    val literal = Json.encodeToString(heading)
    webView.evaluateJavascript(
        "window.scoriaScrollToHeading && window.scoriaScrollToHeading($literal);",
        null,
    )
}
