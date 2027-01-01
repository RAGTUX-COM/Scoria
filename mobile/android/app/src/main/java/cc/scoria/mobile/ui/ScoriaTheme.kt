package cc.scoria.mobile.ui

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

private val ScoriaOrange = Color(0xFFFF5721)
private val ScoriaShadow = Color(0xFFEE3300)

private fun parseHexColorOrDefault(hex: String?, fallback: Color): Color {
    val raw = hex?.trim()?.removePrefix("#") ?: return fallback
    if (raw.length != 6) return fallback
    return runCatching { Color(("FF$raw").toLong(16)) }.getOrDefault(fallback)
}

@Composable
fun ScoriaTheme(
    themeMode: String = "system",
    accentColorHex: String? = null,
    content: @Composable () -> Unit,
) {
    val darkTheme = when (themeMode) {
        "obsidian" -> true
        "moonstone" -> false
        else -> isSystemInDarkTheme()
    }
    val primary = parseHexColorOrDefault(accentColorHex, ScoriaOrange)
    val scheme = if (darkTheme) {
        darkColorScheme(
            primary = primary,
            onPrimary = Color(0xFF1F1B1A),
            secondary = ScoriaShadow,
            onSecondary = Color.White,
        )
    } else {
        lightColorScheme(
            primary = primary,
            onPrimary = Color.White,
            secondary = ScoriaShadow,
            onSecondary = Color.White,
        )
    }

    MaterialTheme(
        colorScheme = scheme,
        content = content,
    )
}
