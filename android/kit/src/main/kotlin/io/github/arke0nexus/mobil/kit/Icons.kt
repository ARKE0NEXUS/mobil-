package io.github.arke0nexus.mobil.kit

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.unit.dp

/** The line icons of the Linux edition (uygulamalar/mobil), as Compose vectors. */
object Icons {
    val Back = line("back", "M15 5l-7 7 7 7")
    val Next = line("next", "M9 5l7 7-7 7")
    val Search = line("search", "M11 4.5a6.5 6.5 0 1 1 0 13a6.5 6.5 0 1 1 0 -13z", "M16 16l4.5 4.5")
    val Close = line("close", "M6 6l12 12M18 6L6 18")
    val Shield = line("shield", "M12 3l8 3v6c0 5-3.5 8-8 9-4.5-1-8-4-8-9V6z", "M9 12l2 2 4-4")
    val ShieldAlert = line("shield-alert", "M12 3l8 3v6c0 5-3.5 8-8 9-4.5-1-8-4-8-9V6z", "M12 8v4.5M12 16v.01")
    val Lock = line("lock", "M6 11h12v10H6z", "M8.5 11V7a3.5 3.5 0 0 1 7 0v4M12 15v2")
    val Moon = line("moon", "M20 14.5A8.5 8.5 0 1 1 9.5 4a7 7 0 0 0 10.5 10.5z")
    val Phone = line("phone", "M8 2h8a2 2 0 0 1 2 2v16a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2z", "M11 18h2")
    val Update = line("update", "M4 12a8 8 0 0 1 14-5.3L20 9M20 4v5h-5M20 12a8 8 0 0 1-14 5.3L4 15M4 20v-5h5")
    val Home = line("home", "M4 11l8-7 8 7v9H4z", "M10 20v-6h4v6")
    val Cable = line("cable", "M12 3v14M12 21v-.01M9 6l3-3 3 3M7 10v3l5 3 5-4v-3")
    val Sliders = line("sliders", "M4 7h8M16 7h4M4 17h4M12 17h8", "M14 5v4M10 15v4")
    val Alarm = line("alarm", "M12 13m-7 0a7 7 0 1 0 14 0a7 7 0 1 0 -14 0", "M12 9.5V13h3", "M5 4L2.5 6.5M19 4L21.5 6.5")

    private fun line(name: String, vararg paths: String): ImageVector =
        ImageVector.Builder(name, 24.dp, 24.dp, 24f, 24f).apply {
            for (path in paths) {
                addPath(
                    pathData = addPathNodes(path),
                    stroke = SolidColor(Color.Black),
                    strokeLineWidth = 2f,
                    strokeLineCap = StrokeCap.Round,
                    strokeLineJoin = StrokeJoin.Round,
                )
            }
        }.build()
}
