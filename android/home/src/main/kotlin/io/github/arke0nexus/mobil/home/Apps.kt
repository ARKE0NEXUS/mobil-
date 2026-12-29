package io.github.arke0nexus.mobil.home

import androidx.compose.runtime.Immutable
import androidx.compose.ui.graphics.ImageBitmap
import java.text.Collator
import java.util.Locale

@Immutable
data class App(
    /** Component name; two programs of one package are two apps here. */
    val id: String,
    val packageName: String,
    val label: String,
    val icon: ImageBitmap,
    val removable: Boolean,
)

private val turkish: Locale = Locale.forLanguageTag("tr")

/** In the order of the Turkish alphabet, which also suits English names. */
fun sorted(apps: List<App>): List<App> = apps.sortedWith(compareBy(Collator.getInstance(turkish)) { it.label })

/** Letters without their marks, so that "is" finds "İş" and "sagl" finds "Sağlık". */
fun plain(text: String): String = buildString {
    for (c in text.trim().lowercase(turkish)) {
        append(
            when (c) {
                'ı', 'î' -> 'i'
                'ş' -> 's'
                'ğ' -> 'g'
                'ü', 'û' -> 'u'
                'ö' -> 'o'
                'ç' -> 'c'
                'â' -> 'a'
                else -> c
            },
        )
    }
}

/** Names that begin with the words come first, then the ones that contain them. */
fun search(apps: List<App>, words: String): List<App> {
    val wanted = plain(words)
    if (wanted.isEmpty()) return apps
    val (first, rest) = apps.filter { wanted in plain(it.label) }.partition { app ->
        plain(app.label).split(' ').any { it.startsWith(wanted) } || plain(app.label).startsWith(wanted)
    }
    return first + rest
}

/** How many rows of icons fit; never so few that a small phone shows a single row per page. */
fun rowsFor(heightDp: Float, rowDp: Float): Int = (heightDp / rowDp).toInt().coerceIn(2, 7)
