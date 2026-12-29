package io.github.arke0nexus.mobil.center

import android.text.format.Formatter
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.arke0nexus.mobil.kit.Icons
import io.github.arke0nexus.mobil.kit.Mobil
import io.github.arke0nexus.mobil.kit.MobilCard
import io.github.arke0nexus.mobil.kit.MobilRow
import io.github.arke0nexus.mobil.kit.PageTitle
import io.github.arke0nexus.mobil.kit.wallpaper
import java.time.LocalDate
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle

/** Pages of Android itself that we lead to. */
enum class Place { SECURITY, UPDATES, DISPLAY, HOME, STORAGE, DEVELOPER, ALL }

enum class Page { HOME, ABOUT }

@Composable
fun CenterScreen(facts: Facts?, today: LocalDate, open: (Place) -> Unit, first: Page = Page.HOME) {
    var page by rememberSaveable { mutableStateOf(first) }
    BackHandler(enabled = page != Page.HOME) { page = Page.HOME }
    when (page) {
        Page.HOME -> HomePage(facts, today, open) { page = Page.ABOUT }
        Page.ABOUT -> AboutPage(facts, open) { page = Page.HOME }
    }
}

@Composable
private fun Scrolling(modifier: Modifier, content: @Composable ColumnScope.() -> Unit) {
    Box(modifier.fillMaxSize().safeDrawingPadding(), contentAlignment = Alignment.TopCenter) {
        Column(
            Modifier
                .widthIn(max = 560.dp)
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 16.dp, vertical = 8.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp),
            content = content,
        )
    }
}

@Composable
private fun HomePage(facts: Facts?, today: LocalDate, open: (Place) -> Unit, about: () -> Unit) {
    Scrolling(Modifier.background(Mobil.colors.background)) {
        PageTitle(stringResource(R.string.app_name), stringResource(R.string.back), onBack = null)
        if (facts != null) Protection(facts, worries(facts, today), open)
        MobilCard {
            MobilRow(
                stringResource(R.string.security),
                icon = Icons.Shield,
                tint = Mobil.colors.good,
                subtitle = stringResource(R.string.security_hint),
                onClick = { open(Place.SECURITY) },
            )
            MobilRow(
                stringResource(R.string.updates),
                icon = Icons.Update,
                subtitle = facts?.patch?.let { stringResource(R.string.patch_of, day(it)) },
                onClick = { open(Place.UPDATES) },
            )
        }
        MobilCard {
            MobilRow(
                stringResource(R.string.home_screen),
                icon = Icons.Home,
                subtitle = stringResource(R.string.home_screen_hint),
                onClick = { open(Place.HOME) },
            )
            MobilRow(stringResource(R.string.display), icon = Icons.Moon, onClick = { open(Place.DISPLAY) })
        }
        MobilCard {
            MobilRow(
                stringResource(R.string.about),
                icon = Icons.Phone,
                subtitle = facts?.model,
                onClick = about,
            )
            MobilRow(stringResource(R.string.all_settings), icon = Icons.Sliders, onClick = { open(Place.ALL) })
        }
    }
}

/** Says what is wrong first, and leads to the page where it can be put right. */
@Composable
private fun Protection(facts: Facts, worries: List<Worry>, open: (Place) -> Unit) {
    val worst = worries.firstOrNull()
    val tint = if (worst == null) Mobil.colors.good else Mobil.colors.warning
    val text = when (worst) {
        null -> stringResource(R.string.all_good)
        Worry.NO_SCREEN_LOCK -> stringResource(R.string.no_screen_lock)
        Worry.OLD_PATCH -> stringResource(R.string.old_patch, facts.patch?.let { day(it) }.orEmpty())
        Worry.USB_DEBUGGING -> stringResource(R.string.usb_debugging)
    }
    val place = when (worst) {
        null, Worry.NO_SCREEN_LOCK -> Place.SECURITY
        Worry.OLD_PATCH -> Place.UPDATES
        Worry.USB_DEBUGGING -> Place.DEVELOPER
    }
    Row(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(24.dp))
            .background(tint.copy(alpha = 0.14f))
            .clickable(role = Role.Button) { open(place) }
            .padding(18.dp),
        horizontalArrangement = Arrangement.spacedBy(16.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.size(54.dp).clip(CircleShape).background(tint), contentAlignment = Alignment.Center) {
            Icon(
                if (worst == null) Icons.Shield else Icons.ShieldAlert,
                contentDescription = null,
                tint = Mobil.colors.surface,
                modifier = Modifier.size(28.dp),
            )
        }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Text(
                stringResource(if (worst == null) R.string.is_protected else R.string.needs_attention),
                fontSize = 18.sp,
                lineHeight = 23.sp,
                fontWeight = FontWeight.Bold,
            )
            Text(text, fontSize = 14.sp, lineHeight = 19.sp, color = Mobil.colors.muted)
        }
    }
}

@Composable
private fun AboutPage(facts: Facts?, open: (Place) -> Unit, back: () -> Unit) {
    Scrolling(Modifier.wallpaper()) {
        PageTitle("", stringResource(R.string.back), onBack = back)
        Spacer(Modifier.height(48.dp))
        Text(
            stringResource(R.string.product),
            Modifier.fillMaxWidth().semantics { heading() },
            fontSize = 38.sp,
            lineHeight = 44.sp,
            fontWeight = FontWeight.Bold,
            textAlign = TextAlign.Center,
        )
        Text(
            if (facts == null) "" else stringResource(R.string.trial, facts.appVersion, facts.android),
            Modifier.fillMaxWidth(),
            fontSize = 16.sp,
            color = Mobil.colors.muted,
            textAlign = TextAlign.Center,
        )
        Spacer(Modifier.height(48.dp))
        if (facts == null) return@Scrolling
        val unknown = stringResource(R.string.unknown)
        MobilCard {
            MobilRow(stringResource(R.string.device_name), value = facts.deviceName ?: unknown)
            MobilRow(stringResource(R.string.model), value = facts.model)
            MobilRow(
                stringResource(R.string.storage),
                value = if (facts.usedBytes == null || facts.totalBytes == null) {
                    unknown
                } else {
                    stringResource(R.string.used_of, size(facts.usedBytes), size(facts.totalBytes))
                },
                onClick = { open(Place.STORAGE) },
            )
        }
        MobilCard {
            MobilRow(stringResource(R.string.android_version), value = facts.android)
            MobilRow(stringResource(R.string.security_update), value = facts.patch?.let { day(it) } ?: unknown)
        }
        MobilCard {
            MobilRow(stringResource(R.string.build), subtitle = facts.build)
            MobilRow(stringResource(R.string.kernel), subtitle = facts.kernel ?: unknown)
        }
    }
}

@Composable
private fun day(date: LocalDate): String =
    date.format(DateTimeFormatter.ofLocalizedDate(FormatStyle.LONG).withLocale(LocalConfiguration.current.locales[0]))

@Composable
private fun size(bytes: Long): String = Formatter.formatShortFileSize(LocalContext.current, bytes)
