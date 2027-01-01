package cc.scoria.mobile.ui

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
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.AlternateEmail
import androidx.compose.material.icons.outlined.Checklist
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
import androidx.compose.material.icons.outlined.Link
import androidx.compose.material.icons.outlined.Redo
import androidx.compose.material.icons.outlined.Title
import androidx.compose.material.icons.outlined.Undo
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.VerticalDivider
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import cc.scoria.mobile.EditorState

private data class ToolbarAction(
    val id: String,
    val label: String,
    val icon: ImageVector,
)

private val ObsidianMobileToolbarActions = listOf(
    ToolbarAction("checklist", "Checklist", Icons.Outlined.Checklist),
    ToolbarAction("bullet", "Bullet list", Icons.Outlined.FormatListBulleted),
    ToolbarAction("ordered", "Numbered list", Icons.Outlined.FormatListNumbered),
    ToolbarAction("bold", "Bold", Icons.Outlined.FormatBold),
    ToolbarAction("italic", "Italic", Icons.Outlined.FormatItalic),
    ToolbarAction("strikethrough", "Strikethrough", Icons.Outlined.FormatStrikethrough),
    ToolbarAction("highlight", "Highlight", Icons.Outlined.Highlight),
    ToolbarAction("code", "Inline code", Icons.Outlined.Code),
    ToolbarAction("wikilink", "Wikilink", Icons.Outlined.Link),
    ToolbarAction("link", "Markdown link", Icons.Outlined.AlternateEmail),
    ToolbarAction("heading_1", "Heading 1", Icons.Outlined.Title),
    ToolbarAction("blockquote", "Quote", Icons.Outlined.FormatQuote),
    ToolbarAction("code_block", "Code block", Icons.Outlined.DataObject),
    ToolbarAction("hr", "Divider", Icons.Outlined.HorizontalRule),
    ToolbarAction("outdent", "Outdent", Icons.Outlined.FormatIndentDecrease),
    ToolbarAction("indent", "Indent", Icons.Outlined.FormatIndentIncrease),
)

@Composable
fun NoteEditorPane(
    state: EditorState,
    fontSizeSp: Int,
    selStartUtf16: Int,
    selEndUtf16: Int,
    programmaticVersion: Int,
    onTextOrSelectionChange: (String, Int, Int) -> Unit,
    onAction: (String) -> Unit,
    modifier: Modifier = Modifier,
) {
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

    Column(modifier = modifier.imePadding()) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            modifier = Modifier
                .fillMaxWidth()
                .background(MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.4f))
                .padding(horizontal = 16.dp, vertical = 6.dp),
        ) {
            Text(
                text = "${state.words} words · ${state.chars} chars",
                style = MaterialTheme.typography.labelSmall.copy(fontFamily = FontFamily.Monospace),
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Spacer(modifier = Modifier.weight(1f))
            if (state.crlf) {
                FormatBadge("CRLF")
            }
            if (state.bom) {
                FormatBadge("BOM")
            }
            Text(
                text = if (state.dirty) "Unsaved" else "Saved",
                style = MaterialTheme.typography.labelSmall,
                fontWeight = if (state.dirty) FontWeight.SemiBold else FontWeight.Normal,
                color = if (state.dirty) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }

        HorizontalDivider()

        Box(
            modifier = Modifier
                .weight(1f)
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(PaddingValues(start = 16.dp, top = 16.dp, end = 16.dp, bottom = 96.dp)),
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
                    fontFamily = FontFamily.Monospace,
                    fontSize = fontSizeSp.coerceIn(12, 28).sp,
                    lineHeight = (fontSizeSp.coerceIn(12, 28) + 7).sp,
                    color = MaterialTheme.colorScheme.onSurface,
                ),
                cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
                modifier = Modifier.fillMaxSize(),
            )
        }

        HorizontalDivider()

        Surface(tonalElevation = 2.dp) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier
                    .fillMaxWidth()
                    .horizontalScroll(rememberScrollState())
                    .padding(horizontal = 8.dp, vertical = 4.dp),
            ) {
                IconButton(onClick = { onAction("undo") }, enabled = state.canUndo) {
                    Icon(Icons.Outlined.Undo, contentDescription = "Undo")
                }
                IconButton(onClick = { onAction("redo") }, enabled = state.canRedo) {
                    Icon(Icons.Outlined.Redo, contentDescription = "Redo")
                }
                VerticalDivider(
                    modifier = Modifier
                        .height(22.dp)
                        .padding(horizontal = 4.dp),
                )
                ObsidianMobileToolbarActions.forEach { item ->
                    IconButton(onClick = { onAction(item.id) }) {
                        Icon(item.icon, contentDescription = item.label)
                    }
                }
            }
        }
    }
}

@Composable
private fun FormatBadge(label: String) {
    Surface(
        shape = RoundedCornerShape(999.dp),
        color = MaterialTheme.colorScheme.surfaceVariant,
    ) {
        Text(
            text = label,
            style = MaterialTheme.typography.labelSmall.copy(fontFamily = FontFamily.Monospace),
            modifier = Modifier.padding(horizontal = 6.dp, vertical = 2.dp),
        )
    }
}
