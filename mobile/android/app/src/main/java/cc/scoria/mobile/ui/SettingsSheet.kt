package cc.scoria.mobile.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Add
import androidx.compose.material.icons.outlined.Remove
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import cc.scoria.mobile.MobileSettings
import cc.scoria.mobile.ScoriaBridge
import cc.scoria.mobile.SettingsPatch
import cc.scoria.mobile.VaultInfo

private val AccentPresets = listOf(
    "#ff5721" to 0xFFFF5721L,
    "#ca2b27" to 0xFFCA2B27L,
    "#a6462c" to 0xFFA6462CL,
    "#3b82f6" to 0xFF3B82F6L,
    "#8b5cf6" to 0xFF8B5CF6L,
    "#10b981" to 0xFF10B981L,
)

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SettingsBottomSheet(
    settings: MobileSettings?,
    info: VaultInfo?,
    onPatch: (SettingsPatch) -> Unit,
    onDismiss: () -> Unit,
) {
    ModalBottomSheet(onDismissRequest = onDismiss) {
        LazyColumn(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 20.dp),
            contentPadding = PaddingValues(bottom = 32.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            item {
                Text("Settings", style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Bold)
            }

            if (settings == null) {
                item {
                    Text(
                        "Open a vault to configure settings.",
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            } else {
                item { SectionLabel("Appearance") }

                item {
                    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        Text("Base color scheme", style = MaterialTheme.typography.bodyMedium)
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            listOf("system" to "System", "moonstone" to "Light", "obsidian" to "Dark").forEach { (id, label) ->
                                FilterChip(
                                    selected = settings.theme == id,
                                    onClick = { onPatch(SettingsPatch(theme = id)) },
                                    label = { Text(label) },
                                )
                            }
                        }
                    }
                }

                item {
                    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.SpaceBetween,
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Text("Accent color", style = MaterialTheme.typography.bodyMedium)
                            if (settings.accentColor != null) {
                                TextButton(onClick = { onPatch(SettingsPatch(accentColor = "")) }) {
                                    Text("Reset")
                                }
                            }
                        }
                        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                            AccentPresets.forEach { (hex, argb) ->
                                val selected = settings.accentColor.equals(hex, ignoreCase = true)
                                Surface(
                                    shape = CircleShape,
                                    color = Color(argb),
                                    border = if (selected) BorderStroke(2.dp, MaterialTheme.colorScheme.onSurface) else null,
                                    modifier = Modifier
                                        .size(30.dp)
                                        .clickable { onPatch(SettingsPatch(accentColor = hex)) },
                                ) {}
                            }
                        }
                    }
                }

                item {
                    StepperRow(
                        label = "Font size",
                        valueText = "${settings.baseFontSize} px",
                        canDecrement = settings.baseFontSize > 12,
                        canIncrement = settings.baseFontSize < 28,
                        onDecrement = { onPatch(SettingsPatch(baseFontSize = settings.baseFontSize - 1)) },
                        onIncrement = { onPatch(SettingsPatch(baseFontSize = settings.baseFontSize + 1)) },
                    )
                }

                if (settings.availableThemes.isNotEmpty()) {
                    item {
                        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                            Text("Community theme", style = MaterialTheme.typography.bodyMedium)
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                FilterChip(
                                    selected = settings.cssTheme == null,
                                    onClick = { onPatch(SettingsPatch(cssTheme = "")) },
                                    label = { Text("Default") },
                                )
                                settings.availableThemes.forEach { name ->
                                    FilterChip(
                                        selected = settings.cssTheme == name,
                                        onClick = { onPatch(SettingsPatch(cssTheme = name)) },
                                        label = { Text(name) },
                                    )
                                }
                            }
                        }
                    }
                }

                settings.availableSnippets.forEach { snippet ->
                    item(key = "snippet:$snippet") {
                        val enabled = snippet in settings.enabledCssSnippets
                        SwitchRow(
                            label = "Snippet: $snippet",
                            checked = enabled,
                            onCheckedChange = { on ->
                                val next = settings.enabledCssSnippets.toMutableList()
                                if (on && snippet !in next) next.add(snippet) else next.remove(snippet)
                                onPatch(SettingsPatch(enabledCssSnippets = next))
                            },
                        )
                    }
                }

                item { HorizontalDivider() }
                item { SectionLabel("Editor & Reading View") }

                item {
                    SwitchRow(
                        label = "Show inline title",
                        checked = settings.showInlineTitle,
                        onCheckedChange = { onPatch(SettingsPatch(showInlineTitle = it)) },
                    )
                }
                item {
                    SwitchRow(
                        label = "Readable line length",
                        checked = settings.readableLineLength,
                        onCheckedChange = { onPatch(SettingsPatch(readableLineLength = it)) },
                    )
                }
                item {
                    SwitchRow(
                        label = "Strict line breaks",
                        checked = settings.strictLineBreaks,
                        onCheckedChange = { onPatch(SettingsPatch(strictLineBreaks = it)) },
                    )
                }
                item {
                    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        Text("Properties in document", style = MaterialTheme.typography.bodyMedium)
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            listOf("visible" to "Visible", "hidden" to "Hidden", "source" to "Source").forEach { (id, label) ->
                                FilterChip(
                                    selected = settings.propertiesInDocument == id,
                                    onClick = { onPatch(SettingsPatch(propertiesInDocument = id)) },
                                    label = { Text(label) },
                                )
                            }
                        }
                    }
                }
                item {
                    SwitchRow(
                        label = "Smart indent lists",
                        checked = settings.smartIndentList,
                        onCheckedChange = { onPatch(SettingsPatch(smartIndentList = it)) },
                    )
                }
                item {
                    SwitchRow(
                        label = "Indent using tabs",
                        checked = settings.useTab,
                        onCheckedChange = { onPatch(SettingsPatch(useTab = it)) },
                    )
                }
                item {
                    StepperRow(
                        label = "Tab size",
                        valueText = "${settings.tabSize}",
                        canDecrement = settings.tabSize > 1,
                        canIncrement = settings.tabSize < 8,
                        onDecrement = { onPatch(SettingsPatch(tabSize = settings.tabSize - 1)) },
                        onIncrement = { onPatch(SettingsPatch(tabSize = settings.tabSize + 1)) },
                    )
                }
            }

            item { HorizontalDivider() }
            item {
                Text(
                    text = "scoria-mobile v${ScoriaBridge.version}" +
                        (info?.let { " · ${it.configDir}" } ?: ""),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
    }
}

@Composable
private fun SectionLabel(title: String) {
    Text(
        text = title,
        style = MaterialTheme.typography.labelLarge,
        color = MaterialTheme.colorScheme.primary,
    )
}

@Composable
private fun SwitchRow(
    label: String,
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
) {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
        modifier = Modifier.fillMaxWidth(),
    ) {
        Text(label, style = MaterialTheme.typography.bodyMedium)
        Switch(checked = checked, onCheckedChange = onCheckedChange)
    }
}

@Composable
private fun StepperRow(
    label: String,
    valueText: String,
    canDecrement: Boolean,
    canIncrement: Boolean,
    onDecrement: () -> Unit,
    onIncrement: () -> Unit,
) {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
        modifier = Modifier.fillMaxWidth(),
    ) {
        Text(label, style = MaterialTheme.typography.bodyMedium)
        Row(verticalAlignment = Alignment.CenterVertically) {
            IconButton(onClick = onDecrement, enabled = canDecrement) {
                Icon(Icons.Outlined.Remove, contentDescription = "Decrease")
            }
            Text(valueText, style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.SemiBold)
            IconButton(onClick = onIncrement, enabled = canIncrement) {
                Icon(Icons.Outlined.Add, contentDescription = "Increase")
            }
        }
    }
}
