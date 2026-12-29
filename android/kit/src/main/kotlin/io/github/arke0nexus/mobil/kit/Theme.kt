package io.github.arke0nexus.mobil.kit

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight

/** The colours of the Linux edition (uygulamalar/mobil/kit/theme.slint), so both look the same. */
@Immutable
class MobilColors(
    val dark: Boolean,
    val background: Color,
    val surface: Color,
    val field: Color,
    val border: Color,
    val text: Color,
    val muted: Color,
    val accent: Color,
    val onAccent: Color,
    val good: Color,
    val warning: Color,
    val danger: Color,
)

val LightColors = MobilColors(
    dark = false,
    background = Color(0xFFF3F6FA),
    surface = Color(0xFFFFFFFF),
    field = Color(0xFFEEF2F7),
    border = Color(0xFFE1E8F0),
    text = Color(0xFF0F172A),
    muted = Color(0xFF475569),
    accent = Color(0xFF0369A1),
    onAccent = Color(0xFFFFFFFF),
    good = Color(0xFF15803D),
    warning = Color(0xFFB45309),
    danger = Color(0xFFB91C1C),
)

val DarkColors = MobilColors(
    dark = true,
    background = Color(0xFF0B1220),
    surface = Color(0xFF162033),
    field = Color(0xFF0F1828),
    border = Color(0xFF26344E),
    text = Color(0xFFF1F5F9),
    muted = Color(0xFFA3B1C6),
    accent = Color(0xFF38BDF8),
    onAccent = Color(0xFF0F172A),
    good = Color(0xFF4ADE80),
    warning = Color(0xFFFBBF24),
    danger = Color(0xFFF87171),
)

val Inter = FontFamily(
    Font(R.font.inter_regular, FontWeight.Normal),
    Font(R.font.inter_medium, FontWeight.Medium),
    Font(R.font.inter_semibold, FontWeight.SemiBold),
    Font(R.font.inter_bold, FontWeight.Bold),
)

private val LocalColors = staticCompositionLocalOf { LightColors }

object Mobil {
    val colors: MobilColors
        @Composable @ReadOnlyComposable
        get() = LocalColors.current
}

@Composable
fun MobilTheme(dark: Boolean = isSystemInDarkTheme(), content: @Composable () -> Unit) {
    val c = if (dark) DarkColors else LightColors
    val scheme = if (dark) darkColorScheme() else lightColorScheme()
    MaterialTheme(
        colorScheme = scheme.copy(
            primary = c.accent,
            onPrimary = c.onAccent,
            background = c.background,
            onBackground = c.text,
            surface = c.surface,
            onSurface = c.text,
            onSurfaceVariant = c.muted,
            surfaceContainer = c.surface,
            outline = c.border,
            error = c.danger,
        ),
    ) {
        CompositionLocalProvider(
            LocalColors provides c,
            LocalTextStyle provides TextStyle(fontFamily = Inter, color = c.text),
            content = content,
        )
    }
}
