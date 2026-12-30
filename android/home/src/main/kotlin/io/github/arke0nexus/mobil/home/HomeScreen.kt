package io.github.arke0nexus.mobil.home

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.arke0nexus.mobil.kit.Icons
import io.github.arke0nexus.mobil.kit.Mobil
import io.github.arke0nexus.mobil.kit.SearchField
import io.github.arke0nexus.mobil.kit.wallpaper
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.format.DateTimeFormatter
import java.util.Locale

private const val COLUMNS = 4
private val RowHeight = 106.dp

@Composable
fun HomeScreen(
    apps: List<App>?,
    dock: List<App>,
    now: LocalDateTime,
    nextAlarm: LocalDateTime?,
    homePresses: Int,
    keepBack: Boolean,
    onOpen: (App) -> Unit,
    onDetails: (App) -> Unit,
    onRemove: (App) -> Unit,
    onCalendar: () -> Unit,
    onClock: () -> Unit,
) {
    var words by rememberSaveable { mutableStateOf("") }
    val focus = LocalFocusManager.current
    val searching = words.isNotBlank()

    LaunchedEffect(homePresses) {
        words = ""
        focus.clearFocus()
    }
    // There is nothing behind a home screen, so the back key only leaves the search
    BackHandler(enabled = searching || keepBack) {
        words = ""
        focus.clearFocus()
    }

    val icon: @Composable (App, Dp, Boolean) -> Unit = { app, size, named ->
        AppIcon(app, size, named, onOpen, onDetails, onRemove)
    }

    Column(
        Modifier.fillMaxSize().wallpaper().safeDrawingPadding().imePadding(),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Box(Modifier.weight(1f).fillMaxWidth()) {
            when {
                apps == null -> {}
                searching -> Results(search(apps, words), icon)
                else -> Column {
                    Glance(now, nextAlarm, onCalendar, onClock)
                    Pages(apps, homePresses, icon, Modifier.weight(1f))
                }
            }
        }
        SearchField(
            value = words,
            onValueChange = { words = it },
            hint = stringResource(R.string.search_apps),
            clear = stringResource(R.string.clear),
            onDone = { apps?.let { search(it, words).firstOrNull() }?.let(onOpen) },
            modifier = Modifier.padding(horizontal = 24.dp, vertical = 10.dp).widthIn(max = 480.dp),
        )
        if (!searching && dock.isNotEmpty()) Dock(dock, icon)
    }
}

/** Date on the left (opens the calendar), clock and next alarm on the right (open the clock). */
@Composable
private fun Glance(
    now: LocalDateTime,
    nextAlarm: LocalDateTime?,
    onCalendar: () -> Unit,
    onClock: () -> Unit,
) {
    val locale = LocalConfiguration.current.locales[0]
    fun part(pattern: String) = now.format(DateTimeFormatter.ofPattern(pattern, locale))
    Row(
        Modifier.fillMaxWidth().padding(start = 16.dp, end = 14.dp, top = 12.dp, bottom = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(
            Modifier
                .weight(1f)
                .clip(RoundedCornerShape(20.dp))
                .clickable(role = Role.Button, onClickLabel = stringResource(R.string.open_calendar), onClick = onCalendar)
                .semantics(mergeDescendants = true) {}
                .padding(horizontal = 12.dp, vertical = 6.dp),
        ) {
            Text(part("EEEE"), fontSize = 15.sp, fontWeight = FontWeight.SemiBold, color = Mobil.colors.accent)
            Text(part("d"), fontSize = 42.sp, lineHeight = 46.sp, fontWeight = FontWeight.Bold)
            Text(part("LLLL"), fontSize = 15.sp, fontWeight = FontWeight.Medium, color = Mobil.colors.muted)
        }
        Column(horizontalAlignment = Alignment.CenterHorizontally) {
            AnalogClock(
                now,
                Modifier
                    .size(84.dp)
                    .clip(CircleShape)
                    .clickable(role = Role.Button, onClickLabel = stringResource(R.string.open_clock), onClick = onClock),
            )
            if (nextAlarm != null) {
                Spacer(Modifier.height(8.dp))
                AlarmChip(nextAlarm, now.toLocalDate(), locale, onClock)
            }
        }
    }
}

/** A small badge with the time of the next alarm; a tap opens the clock. */
@Composable
private fun AlarmChip(at: LocalDateTime, today: LocalDate, locale: Locale, onClock: () -> Unit) {
    fun text(pattern: String) = at.format(DateTimeFormatter.ofPattern(pattern, locale))
    val sameDay = at.toLocalDate() == today
    val shown = if (sameDay) text("HH:mm") else text("EEE HH:mm")
    val spoken = stringResource(R.string.next_alarm, if (sameDay) text("HH:mm") else text("EEEE HH:mm"))
    val shape = RoundedCornerShape(14.dp)
    Row(
        Modifier
            .clip(shape)
            .background(Mobil.colors.surface.copy(alpha = if (Mobil.colors.dark) 0.6f else 0.75f))
            .clickable(role = Role.Button, onClickLabel = stringResource(R.string.open_clock), onClick = onClock)
            .semantics(mergeDescendants = true) { contentDescription = spoken }
            .padding(horizontal = 10.dp, vertical = 5.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(5.dp),
    ) {
        Icon(Icons.Alarm, contentDescription = null, tint = Mobil.colors.accent, modifier = Modifier.size(15.dp))
        Text(shown, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
    }
}

@Composable
private fun Pages(
    apps: List<App>,
    homePresses: Int,
    icon: @Composable (App, Dp, Boolean) -> Unit,
    modifier: Modifier,
) {
    BoxWithConstraints(modifier.fillMaxWidth()) {
        val dots = 24.dp
        val rows = rowsFor((maxHeight - dots).value, RowHeight.value)
        // Rows share the height that is left, but stay close enough to read as one group
        val rowHeight = ((maxHeight - dots) / rows).coerceIn(RowHeight, 128.dp)
        val pages = remember(apps, rows) { apps.chunked(rows * COLUMNS) }
        if (pages.isEmpty()) {
            Text(
                stringResource(R.string.no_apps),
                Modifier.align(Alignment.Center).padding(32.dp),
                color = Mobil.colors.muted,
                textAlign = TextAlign.Center,
            )
            return@BoxWithConstraints
        }
        val pager = rememberPagerState { pages.size }
        var seen by rememberSaveable { mutableIntStateOf(homePresses) }
        LaunchedEffect(homePresses) {
            if (seen != homePresses) {
                seen = homePresses
                pager.animateScrollToPage(0)
            }
        }
        Column {
            HorizontalPager(pager, Modifier.weight(1f), verticalAlignment = Alignment.Top) { index ->
                Column(Modifier.padding(horizontal = 14.dp)) {
                    for (row in pages[index].chunked(COLUMNS)) {
                        Row(Modifier.fillMaxWidth().height(rowHeight)) {
                            for (app in row) {
                                Box(Modifier.weight(1f), contentAlignment = Alignment.TopCenter) { icon(app, 58.dp, true) }
                            }
                            repeat(COLUMNS - row.size) { Box(Modifier.weight(1f)) }
                        }
                    }
                }
            }
            if (pages.size > 1) Dots(pages.size, pager.currentPage, Modifier.align(Alignment.CenterHorizontally))
        }
    }
}

@Composable
private fun Dots(count: Int, current: Int, modifier: Modifier) {
    val label = stringResource(R.string.page_of, current + 1, count)
    Row(
        modifier.height(24.dp).semantics { contentDescription = label },
        horizontalArrangement = Arrangement.spacedBy(6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        repeat(count) { i ->
            val on = i == current
            Box(
                Modifier
                    .size(width = if (on) 18.dp else 6.dp, height = 6.dp)
                    .clip(CircleShape)
                    .background(if (on) Mobil.colors.accent else Mobil.colors.muted.copy(alpha = 0.4f)),
            )
        }
    }
}

@Composable
private fun Results(found: List<App>, icon: @Composable (App, Dp, Boolean) -> Unit) {
    if (found.isEmpty()) {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            Text(stringResource(R.string.nothing_found), fontSize = 17.sp, color = Mobil.colors.muted)
        }
        return
    }
    LazyVerticalGrid(
        GridCells.Fixed(COLUMNS),
        Modifier.fillMaxSize().padding(horizontal = 14.dp),
        contentPadding = PaddingValues(vertical = 16.dp),
    ) {
        items(found, key = { it.id }) { app ->
            Box(Modifier.height(RowHeight), contentAlignment = Alignment.TopCenter) { icon(app, 58.dp, true) }
        }
    }
}

@Composable
private fun Dock(apps: List<App>, icon: @Composable (App, Dp, Boolean) -> Unit) {
    val shape = RoundedCornerShape(28.dp)
    Row(
        Modifier
            .padding(start = 24.dp, end = 24.dp, bottom = 12.dp)
            .widthIn(max = 420.dp)
            .fillMaxWidth()
            .clip(shape)
            .background(Mobil.colors.surface.copy(alpha = if (Mobil.colors.dark) 0.6f else 0.7f))
            .border(1.dp, Mobil.colors.border.copy(alpha = 0.7f), shape)
            .padding(horizontal = 6.dp, vertical = 10.dp),
        horizontalArrangement = Arrangement.SpaceEvenly,
    ) {
        for (app in apps) icon(app, 56.dp, false)
    }
}

@Composable
private fun AppIcon(
    app: App,
    size: Dp,
    named: Boolean,
    onOpen: (App) -> Unit,
    onDetails: (App) -> Unit,
    onRemove: (App) -> Unit,
) {
    var menu by remember { mutableStateOf(false) }
    val haptic = LocalHapticFeedback.current
    Box {
        Column(
            Modifier
                .clip(RoundedCornerShape(16.dp))
                .combinedClickable(
                    role = Role.Button,
                    onLongClickLabel = stringResource(R.string.options),
                    onLongClick = {
                        haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                        menu = true
                    },
                    onClick = { onOpen(app) },
                )
                .padding(if (named) 4.dp else 0.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Image(app.icon, if (named) null else app.label, Modifier.size(size))
            if (named) {
                Text(
                    app.label,
                    Modifier.padding(top = 6.dp).widthIn(max = 78.dp),
                    fontSize = 12.sp,
                    lineHeight = 14.sp,
                    fontWeight = FontWeight.SemiBold,
                    textAlign = TextAlign.Center,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        DropdownMenu(menu, { menu = false }, shape = RoundedCornerShape(18.dp)) {
            DropdownMenuItem(
                text = { Text(stringResource(R.string.app_details), fontSize = 16.sp) },
                onClick = {
                    menu = false
                    onDetails(app)
                },
            )
            if (app.removable) {
                DropdownMenuItem(
                    text = { Text(stringResource(R.string.uninstall), fontSize = 16.sp, color = Mobil.colors.danger) },
                    onClick = {
                        menu = false
                        onRemove(app)
                    },
                )
            }
        }
    }
}
