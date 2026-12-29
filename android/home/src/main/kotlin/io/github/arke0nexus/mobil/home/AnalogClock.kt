package io.github.arke0nexus.mobil.home

import androidx.compose.foundation.Canvas
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import java.time.LocalDateTime
import java.time.format.DateTimeFormatter
import kotlin.math.cos
import kotlin.math.sin

private val Dial = Color(0xFF14233A)
private val Red = Color(0xFFEF4444)

/** Without a second hand: the picture changes once a minute and lets the phone sleep. */
@Composable
fun AnalogClock(now: LocalDateTime, modifier: Modifier = Modifier) {
    val spoken = now.format(DateTimeFormatter.ofPattern("HH:mm"))
    Canvas(modifier.semantics { contentDescription = spoken }) {
        val r = size.minDimension / 2
        drawCircle(Dial, r)
        drawCircle(Color.White.copy(alpha = 0.9f), r - 1.dp.toPx(), style = Stroke(2.dp.toPx()))
        for (i in 0 until 12) {
            val quarter = i % 3 == 0
            hand(i / 12f, r * (if (quarter) 0.72f else 0.78f), r * 0.86f, if (quarter) 2.5f else 1.2f, Color.White.copy(alpha = if (quarter) 1f else 0.6f))
        }
        val hours = (now.hour % 12 + now.minute / 60f) / 12f
        hand(hours, 0f, r * 0.48f, 4.5f, Color.White)
        hand(now.minute / 60f, 0f, r * 0.70f, 3f, Color.White)
        drawCircle(Red, 3.5.dp.toPx())
    }
}

/** A line from the middle outwards; [turn] is the part of the full circle, from twelve o'clock. */
private fun DrawScope.hand(turn: Float, from: Float, to: Float, widthDp: Float, color: Color) {
    val angle = turn * 2 * Math.PI - Math.PI / 2
    val way = Offset(cos(angle).toFloat(), sin(angle).toFloat())
    drawLine(color, center + way * from, center + way * to, widthDp.dp.toPx(), StrokeCap.Round)
}
