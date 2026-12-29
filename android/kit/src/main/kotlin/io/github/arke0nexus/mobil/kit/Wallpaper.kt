package io.github.arke0nexus.mobil.kit

import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.unit.dp

/**
 * The wallpaper of the shell (uygulamalar/pardusm-kabuk/src/common/painter_utils.cpp): soft light
 * and three folded planes. Drawn, so it is sharp on every screen and has a night version.
 */
@Composable
fun Modifier.wallpaper(): Modifier {
    val dark = Mobil.colors.dark
    return drawWithCache {
        val w = size.width
        val h = size.height
        val sky = Brush.linearGradient(
            if (dark) {
                listOf(Color(0xFF0B1220), Color(0xFF10243C), Color(0xFF0B1220))
            } else {
                listOf(Color(0xFFE8F3FD), Color(0xFFCBE5FB), Color(0xFFF4F8FD))
            },
            start = Offset.Zero,
            end = Offset(w * 0.4f, h),
        )
        val azure = glow(Color(0xFF0EA5E9), if (dark) 0.30f else 0.52f, Offset(0.84f * w, 0.22f * h), 0.62f * h)
        val turquoise = glow(Color(0xFF14B8A6), if (dark) 0.22f else 0.32f, Offset(0.10f * w, 0.42f * h), 0.46f * h)
        val light = if (dark) 0.05f else 0.55f
        val planes = listOf(
            fold(w, h, 0.31f, 0.56f, 0.22f, 0.35f) to Color(0xFF0284C7).copy(alpha = 0.13f),
            fold(w, h, 0.59f, 0.38f, 0.67f, 0.54f) to Color.White.copy(alpha = light),
            fold(w, h, 0.75f, 0.65f, 0.82f, 0.74f) to Color.White.copy(alpha = light),
        )
        val edge = Color.White.copy(alpha = if (dark) 0.10f else 0.75f)
        val lines = listOf(
            listOf(Offset(0f, 0.31f * h), Offset(0.56f * w, 0.22f * h), Offset(w, 0.35f * h)),
            listOf(Offset(0f, 0.59f * h), Offset(0.38f * w, 0.67f * h), Offset(w, 0.54f * h)),
            listOf(Offset(0f, 0.75f * h), Offset(0.65f * w, 0.82f * h), Offset(w, 0.74f * h)),
        )
        val stroke = 1.dp.toPx()
        onDrawBehind {
            drawRect(sky)
            drawRect(azure)
            drawRect(turquoise)
            planes.forEachIndexed { i, (path, color) ->
                drawPath(path, color)
                lines[i].zipWithNext { a, b -> drawLine(edge, a, b, stroke) }
            }
        }
    }
}

private fun glow(color: Color, alpha: Float, center: Offset, radius: Float): Brush = Brush.radialGradient(
    0f to color.copy(alpha = alpha),
    0.55f to color.copy(alpha = alpha * 0.45f),
    1f to color.copy(alpha = 0f),
    center = center,
    radius = radius.coerceAtLeast(1f),
)

/** Everything below a bent line from the left edge over ([x], [y2]) to the right edge. */
private fun fold(w: Float, h: Float, y1: Float, x: Float, y2: Float, y3: Float) = Path().apply {
    moveTo(0f, y1 * h)
    lineTo(x * w, y2 * h)
    lineTo(w, y3 * h)
    lineTo(w, h)
    lineTo(0f, h)
    close()
}
