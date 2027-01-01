package cc.scoria.mobile.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.AlternateEmail
import androidx.compose.material.icons.outlined.AttachFile
import androidx.compose.material.icons.outlined.Checklist
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material.icons.outlined.Code
import androidx.compose.material.icons.outlined.DataObject
import androidx.compose.material.icons.outlined.FormatBold
import androidx.compose.material.icons.outlined.FormatIndentDecrease
import androidx.compose.material.icons.outlined.FormatIndentIncrease
import androidx.compose.material.icons.outlined.FormatItalic
import androidx.compose.material.icons.outlined.FormatListBulleted
import androidx.compose.material.icons.outlined.FormatListNumbered
import androidx.compose.material.icons.outlined.FormatQuote
import androidx.compose.material.icons.outlined.FormatStrikethrough
import androidx.compose.material.icons.outlined.Highlight
import androidx.compose.material.icons.outlined.HorizontalRule
import androidx.compose.material.icons.outlined.KeyboardCommandKey
import androidx.compose.material.icons.outlined.Link
import androidx.compose.material.icons.outlined.Redo
import androidx.compose.material.icons.outlined.Title
import androidx.compose.material.icons.outlined.Undo
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.OffsetMapping
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.input.TransformedText
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import cc.scoria.mobile.EditorState

private data class ToolbarAction(
    val id: String,
    val label: String,
    val icon: ImageVector,
)

private val ObsidianFormatStripActions = listOf(
    ToolbarAction("bold", "Bold", Icons.Outlined.FormatBold),
    ToolbarAction("italic", "Italic", Icons.Outlined.FormatItalic),
    ToolbarAction("strikethrough", "Strikethrough", Icons.Outlined.FormatStrikethrough),
    ToolbarAction("highlight", "Highlight", Icons.Outlined.Highlight),
    ToolbarAction("code", "Inline code", Icons.Outlined.Code),
    ToolbarAction("heading_1", "Heading 1", Icons.Outlined.Title),
    ToolbarAction("blockquote", "Quote", Icons.Outlined.FormatQuote),
    ToolbarAction("code_block", "Code block", Icons.Outlined.DataObject),
    ToolbarAction("hr", "Divider", Icons.Outlined.HorizontalRule),
    ToolbarAction("link", "Markdown link", Icons.Outlined.AlternateEmail),
)

@Composable
fun NoteEditorPane(
    state: EditorState,
    fontSizeSp: Int,
    selStartUtf16: Int,
    selEndUtf16: Int,
    programmaticVersion: Int,
    focusVersion: Int,
    onTextOrSelectionChange: (String, Int, Int) -> Unit,
    onAction: (String) -> Unit,
    onOpenCommandPalette: () -> Unit = {},
    onDismissEditor: () -> Unit = {},
    onScrollAtTopChanged: (Boolean) -> Unit = {},
    modifier: Modifier = Modifier,
) {
    val focusRequester = remember { FocusRequester() }
    val scrollState = rememberScrollState()
    val keyboardController = LocalSoftwareKeyboardController.current
    var showFormatStrip by remember { mutableStateOf(false) }

    LaunchedEffect(scrollState.value) {
        onScrollAtTopChanged(scrollState.value <= 4)
    }
    var fieldValue by remember(state.path) {
        val len = state.text.length
        val s = selStartUtf16.coerceIn(0, len)
        val e = selEndUtf16.coerceIn(s, len)
        mutableStateOf(TextFieldValue(text = state.text, selection = TextRange(s, e)))
    }

    LaunchedEffect(programmaticVersion) {
        val len = state.text.length
        val s = selStartUtf16.coerceIn(0, len)
        val e = selEndUtf16.coerceIn(s, len)
        fieldValue = TextFieldValue(text = state.text, selection = TextRange(s, e))
    }

    LaunchedEffect(state.path, focusVersion) {
        focusRequester.requestFocus()
        keyboardController?.show()
    }

    Box(modifier = modifier.imePadding()) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .verticalScroll(scrollState)
                .padding(PaddingValues(start = 20.dp, top = 64.dp, end = 20.dp, bottom = 96.dp)),
        ) {
            BasicTextField(
                value = fieldValue,
                onValueChange = { updated ->
                    fieldValue = updated
                    onTextOrSelectionChange(
                        updated.text,
                        updated.selection.min,
                        updated.selection.max,
                    )
                },
                textStyle = TextStyle(
                    fontFamily = FontFamily.SansSerif,
                    fontSize = fontSizeSp.coerceIn(12, 28).sp,
                    lineHeight = (fontSizeSp.coerceIn(12, 28) + 9).sp,
                    color = MaterialTheme.colorScheme.onSurface,
                ),
                visualTransformation = LivePreviewVisualTransformation(
                    selectionMin = fieldValue.selection.min,
                    selectionMax = fieldValue.selection.max,
                    baseSizeSp = fontSizeSp.coerceIn(12, 28),
                    accentColor = MaterialTheme.colorScheme.primary,
                    mutedColor = MaterialTheme.colorScheme.onSurfaceVariant,
                    codeBgColor = MaterialTheme.colorScheme.surfaceVariant,
                ),
                cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
                modifier = Modifier
                    .fillMaxSize()
                    .focusRequester(focusRequester),
            )
        }

        Column(
            verticalArrangement = Arrangement.spacedBy(8.dp),
            modifier = Modifier
                .align(Alignment.BottomCenter)
                .fillMaxWidth()
                .padding(horizontal = 16.dp, vertical = 8.dp),
        ) {
            if (showFormatStrip) {
                Surface(
                    shape = CircleShape,
                    color = MaterialTheme.colorScheme.surfaceContainerHigh.copy(alpha = 0.94f),
                    border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.4f)),
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier
                            .horizontalScroll(rememberScrollState())
                            .padding(horizontal = 6.dp),
                    ) {
                        ObsidianFormatStripActions.forEach { item ->
                            IconButton(
                                onClick = { onAction(item.id) },
                                modifier = Modifier.size(38.dp),
                            ) {
                                Icon(item.icon, contentDescription = item.label, modifier = Modifier.size(18.dp))
                            }
                        }
                    }
                }
            }

            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
                modifier = Modifier.fillMaxWidth(),
            ) {
                Surface(
                    shape = CircleShape,
                    color = MaterialTheme.colorScheme.surfaceContainerHigh.copy(alpha = 0.92f),
                    border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.4f)),
                    modifier = Modifier.weight(1f),
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier
                            .horizontalScroll(rememberScrollState())
                            .padding(horizontal = 6.dp),
                    ) {
                        IconButton(onClick = { onAction("embed") }, modifier = Modifier.size(38.dp)) {
                            Icon(Icons.Outlined.AttachFile, contentDescription = "Insert embed", modifier = Modifier.size(18.dp))
                        }
                        IconButton(onClick = onOpenCommandPalette, modifier = Modifier.size(38.dp)) {
                            Icon(Icons.Outlined.KeyboardCommandKey, contentDescription = "Command palette", modifier = Modifier.size(18.dp))
                        }
                        IconButton(onClick = { onAction("wikilink") }, modifier = Modifier.size(38.dp)) {
                            Icon(Icons.Outlined.Link, contentDescription = "Insert wikilink", modifier = Modifier.size(18.dp))
                        }
                        IconButton(onClick = { onAction("undo") }, enabled = state.canUndo, modifier = Modifier.size(38.dp)) {
                            Icon(Icons.Outlined.Undo, contentDescription = "Undo", modifier = Modifier.size(18.dp))
                        }
                        IconButton(onClick = { onAction("redo") }, enabled = state.canRedo, modifier = Modifier.size(38.dp)) {
                            Icon(Icons.Outlined.Redo, contentDescription = "Redo", modifier = Modifier.size(18.dp))
                        }
                        TextButton(onClick = { showFormatStrip = !showFormatStrip }) {
                            Text("Aa", color = MaterialTheme.colorScheme.onSurface, fontWeight = FontWeight.Medium)
                        }
                        IconButton(onClick = { onAction("checklist") }, modifier = Modifier.size(38.dp)) {
                            Icon(Icons.Outlined.Checklist, contentDescription = "Checklist", modifier = Modifier.size(18.dp))
                        }
                        IconButton(onClick = { onAction("bullet") }, modifier = Modifier.size(38.dp)) {
                            Icon(Icons.Outlined.FormatListBulleted, contentDescription = "Bullet list", modifier = Modifier.size(18.dp))
                        }
                        IconButton(onClick = { onAction("ordered") }, modifier = Modifier.size(38.dp)) {
                            Icon(Icons.Outlined.FormatListNumbered, contentDescription = "Numbered list", modifier = Modifier.size(18.dp))
                        }
                        IconButton(onClick = { onAction("outdent") }, modifier = Modifier.size(38.dp)) {
                            Icon(Icons.Outlined.FormatIndentDecrease, contentDescription = "Outdent", modifier = Modifier.size(18.dp))
                        }
                        IconButton(onClick = { onAction("indent") }, modifier = Modifier.size(38.dp)) {
                            Icon(Icons.Outlined.FormatIndentIncrease, contentDescription = "Indent", modifier = Modifier.size(18.dp))
                        }
                    }
                }

                Surface(
                    shape = CircleShape,
                    color = MaterialTheme.colorScheme.surfaceContainerHigh.copy(alpha = 0.92f),
                    border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.4f)),
                ) {
                    IconButton(
                        onClick = {
                            keyboardController?.hide()
                            onDismissEditor()
                        },
                        modifier = Modifier.size(44.dp),
                    ) {
                        Icon(Icons.Outlined.Close, contentDescription = "Done editing", modifier = Modifier.size(18.dp))
                    }
                }
            }
        }
    }
}

private class LivePreviewVisualTransformation(
    private val selectionMin: Int,
    private val selectionMax: Int,
    private val baseSizeSp: Int,
    private val accentColor: Color,
    private val mutedColor: Color,
    private val codeBgColor: Color,
) : VisualTransformation {
    override fun filter(text: AnnotatedString): TransformedText {
        val raw = text.text
        val n = raw.length
        if (n == 0) {
            return TransformedText(text, OffsetMapping.Identity)
        }

        val selStart = selectionMin.coerceIn(0, n)
        val selEnd = selectionMax.coerceIn(selStart, n)

        data class LineBounds(val start: Int, val end: Int, val isActive: Boolean)
        val lines = mutableListOf<LineBounds>()
        var idx = 0
        while (idx < n) {
            val nl = raw.indexOf('\n', idx)
            val lineEnd = if (nl >= 0) nl else n
            val contentEnd = if (lineEnd > idx && raw[lineEnd - 1] == '\r') lineEnd - 1 else lineEnd
            val active = if (selStart == selEnd) {
                selStart in idx..contentEnd
            } else {
                maxOf(selStart, idx) <= minOf(selEnd, contentEnd)
            }
            lines.add(LineBounds(idx, contentEnd, active))
            idx = if (nl >= 0) nl + 1 else n
        }
        if (raw.endsWith('\n') || raw.endsWith('\r')) {
            lines.add(LineBounds(n, n, selEnd >= n))
        }

        val mathFenceRegex = Regex("""^\s*\$\$\s*$""")
        val mathFenceIdx = mutableSetOf<Int>()
        val mathBodyIdx = mutableSetOf<Int>()
        val activeFormulaIdx = mutableSetOf<Int>()
        var openFence: Int? = null
        for (i in lines.indices) {
            val segment = raw.substring(lines[i].start, lines[i].end)
            if (mathFenceRegex.matches(segment)) {
                val startIdx = openFence
                if (startIdx != null) {
                    mathFenceIdx.add(startIdx)
                    mathFenceIdx.add(i)
                    for (b in (startIdx + 1) until i) mathBodyIdx.add(b)
                    if ((startIdx..i).any { lines[it].isActive }) {
                        for (b in startIdx..i) activeFormulaIdx.add(b)
                    }
                    openFence = null
                } else {
                    openFence = i
                }
            }
        }

        data class PendingSpan(val start: Int, val end: Int, val style: SpanStyle)
        val hidden = ArrayList<IntRange>()
        val styled = ArrayList<PendingSpan>()

        val headingRegex = Regex("""^(#{1,6})([ \t]+)""")
        val quoteRegex = Regex("""^(>[ \t]?)""")
        val inlineRegex = Regex(
            """\$\$(.+?)\$\$|\$([^\$\n]+?)\$|`([^`\n]+?)`|!?\[\[([^\]\|\n]+?)\|([^\]\n]+?)\]\]|!?\[\[([^\]\n]+?)\]\]|\[([^\]\n]+?)\]\(([^)\n]+?)\)|==([^=\n]+?)==|~~([^~\n]+?)~~|\*\*\*([^\*\n]+?)\*\*\*|___([^_\n]+?)___|\*\*([^\*\n]+?)\*\*|__([^_\n]+?)__|(?<![A-Za-z0-9_])\*([^\*\n]+?)\*(?![A-Za-z0-9_])|(?<![A-Za-z0-9_])_([^_\n]+?)_(?![A-Za-z0-9_])"""
        )

        fun markSyntax(start: Int, end: Int, active: Boolean) {
            if (end <= start) return
            if (active) {
                styled.add(PendingSpan(start, end, SpanStyle(color = mutedColor)))
            } else {
                hidden.add(start until end)
            }
        }

        for (i in lines.indices) {
            val line = lines[i]
            if (line.end <= line.start) continue
            val isActive = line.isActive || i in activeFormulaIdx
            val segment = raw.substring(line.start, line.end)

            if (i in mathFenceIdx) {
                markSyntax(line.start, line.end, isActive)
                continue
            }
            if (i in mathBodyIdx) {
                styled.add(PendingSpan(line.start, line.end, SpanStyle(fontFamily = FontFamily.Monospace, color = accentColor)))
                continue
            }

            var bodyOffset = 0
            val hMatch = headingRegex.find(segment)
            val qMatch = if (hMatch == null) quoteRegex.find(segment) else null
            val headingSizeSp = if (hMatch != null) {
                val lvl = hMatch.groupValues[1].length
                val factor = when (lvl) {
                    1 -> 1.65f
                    2 -> 1.38f
                    3 -> 1.2f
                    4 -> 1.1f
                    else -> 1f
                }
                val prefixLen = hMatch.value.length
                styled.add(PendingSpan(line.start, line.end, SpanStyle(fontSize = (baseSizeSp * factor).sp, fontWeight = FontWeight.Bold)))
                markSyntax(line.start, line.start + prefixLen, isActive)
                bodyOffset = prefixLen
                (baseSizeSp * factor).sp
            } else if (qMatch != null) {
                val prefixLen = qMatch.value.length
                if (line.start + prefixLen < line.end) {
                    styled.add(PendingSpan(line.start + prefixLen, line.end, SpanStyle(fontStyle = FontStyle.Italic, color = mutedColor)))
                }
                markSyntax(line.start, line.start + prefixLen, isActive)
                bodyOffset = prefixLen
                baseSizeSp.sp
            } else {
                baseSizeSp.sp
            }

            val bodySub = segment.substring(bodyOffset)
            for (m in inlineRegex.findAll(bodySub)) {
                val absStart = line.start + bodyOffset + m.range.first
                val absEnd = line.start + bodyOffset + m.range.last + 1
                val g = m.groups
                val contentGroup = when {
                    g[1] != null || g[2] != null -> {
                        val grp = g[1] ?: g[2]!!
                        val cs = line.start + bodyOffset + grp.range.first
                        val ce = line.start + bodyOffset + grp.range.last + 1
                        styled.add(PendingSpan(cs, ce, SpanStyle(fontFamily = FontFamily.Monospace, color = accentColor)))
                        cs to ce
                    }
                    g[3] != null -> {
                        val grp = g[3]!!
                        val cs = line.start + bodyOffset + grp.range.first
                        val ce = line.start + bodyOffset + grp.range.last + 1
                        styled.add(PendingSpan(cs, ce, SpanStyle(fontFamily = FontFamily.Monospace, background = codeBgColor)))
                        cs to ce
                    }
                    g[5] != null || g[6] != null || g[7] != null -> {
                        val grp = g[5] ?: g[6] ?: g[7]!!
                        val cs = line.start + bodyOffset + grp.range.first
                        val ce = line.start + bodyOffset + grp.range.last + 1
                        styled.add(PendingSpan(cs, ce, SpanStyle(color = accentColor, textDecoration = TextDecoration.Underline)))
                        cs to ce
                    }
                    g[9] != null -> {
                        val grp = g[9]!!
                        val cs = line.start + bodyOffset + grp.range.first
                        val ce = line.start + bodyOffset + grp.range.last + 1
                        styled.add(PendingSpan(cs, ce, SpanStyle(background = accentColor.copy(alpha = 0.24f))))
                        cs to ce
                    }
                    g[10] != null -> {
                        val grp = g[10]!!
                        val cs = line.start + bodyOffset + grp.range.first
                        val ce = line.start + bodyOffset + grp.range.last + 1
                        styled.add(PendingSpan(cs, ce, SpanStyle(textDecoration = TextDecoration.LineThrough, color = mutedColor)))
                        cs to ce
                    }
                    g[11] != null || g[12] != null -> {
                        val grp = g[11] ?: g[12]!!
                        val cs = line.start + bodyOffset + grp.range.first
                        val ce = line.start + bodyOffset + grp.range.last + 1
                        styled.add(PendingSpan(cs, ce, SpanStyle(fontSize = headingSizeSp, fontWeight = FontWeight.Bold, fontStyle = FontStyle.Italic)))
                        cs to ce
                    }
                    g[13] != null || g[14] != null -> {
                        val grp = g[13] ?: g[14]!!
                        val cs = line.start + bodyOffset + grp.range.first
                        val ce = line.start + bodyOffset + grp.range.last + 1
                        styled.add(PendingSpan(cs, ce, SpanStyle(fontSize = headingSizeSp, fontWeight = FontWeight.Bold)))
                        cs to ce
                    }
                    g[15] != null || g[16] != null -> {
                        val grp = g[15] ?: g[16]!!
                        val cs = line.start + bodyOffset + grp.range.first
                        val ce = line.start + bodyOffset + grp.range.last + 1
                        styled.add(PendingSpan(cs, ce, SpanStyle(fontSize = headingSizeSp, fontStyle = FontStyle.Italic)))
                        cs to ce
                    }
                    else -> null
                }
                if (contentGroup != null) {
                    markSyntax(absStart, contentGroup.first, isActive)
                    markSyntax(contentGroup.second, absEnd, isActive)
                }
            }
        }

        val isHidden = BooleanArray(n)
        for (r in hidden) {
            val s = r.first.coerceIn(0, n)
            val e = (r.last + 1).coerceIn(s, n)
            for (k in s until e) isHidden[k] = true
        }

        val origToTrans = IntArray(n + 1)
        val outChars = StringBuilder(n)
        for (i in 0 until n) {
            origToTrans[i] = outChars.length
            if (!isHidden[i]) {
                outChars.append(raw[i])
            }
        }
        origToTrans[n] = outChars.length

        val outLen = outChars.length
        val transToOrig = IntArray(outLen + 1)
        var tPos = 0
        for (i in 0 until n) {
            if (!isHidden[i]) {
                transToOrig[tPos++] = i
            }
        }
        transToOrig[outLen] = n

        val annotated = buildAnnotatedString {
            append(outChars.toString())
            for (span in styled) {
                val ts = origToTrans[span.start.coerceIn(0, n)]
                val te = origToTrans[span.end.coerceIn(0, n)]
                if (te > ts) {
                    addStyle(span.style, ts, te)
                }
            }
        }

        val mapping = object : OffsetMapping {
            override fun originalToTransformed(offset: Int): Int =
                origToTrans[offset.coerceIn(0, n)]

            override fun transformedToOriginal(offset: Int): Int =
                transToOrig[offset.coerceIn(0, outLen)]
        }
        return TransformedText(annotated, mapping)
    }
}
