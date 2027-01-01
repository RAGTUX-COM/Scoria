package cc.scoria.mobile.ui

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

private val ScoriaOrange = Color(0xFFFF5721)
private val ScoriaShadow = Color(0xFFEE3300)

private val LightColors = lightColorScheme(
    primary = ScoriaOrange,
    onPrimary = Color.White,
    secondary = ScoriaShadow,
    onSecondary = Color.White,
)

private val DarkColors = darkColorScheme(
    primary = ScoriaOrange,
    onPrimary = Color(0xFF1F1B1A),
    secondary = ScoriaShadow,
    onSecondary = Color.White,
)

@Composable
fun ScoriaTheme(
    darkTheme: Boolean = isSystemInDarkTheme(),
    content: @Composable () -> Unit,
) {
    MaterialTheme(
        colorScheme = if (darkTheme) DarkColors else LightColors,
        content = content,
    )
}
