package io.github.arke0nexus.mobil.home

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import androidx.activity.ComponentActivity
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertWidthIsAtLeast
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performImeAction
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.unit.dp
import io.github.arke0nexus.mobil.kit.MobilTheme
import io.github.arke0nexus.mobil.testing.savePicture
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.time.LocalDateTime

private const val PHONE = "tr-w360dp-h780dp-xhdpi"

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = PHONE)
class HomeScreenTest {
    @get:Rule
    val rule = createAndroidComposeRule<ComponentActivity>()

    private val names = listOf(
        "Ayarlar", "Çağrılar", "Dosyalar", "Galeri", "Hava", "Hesap Makinesi", "Kamera", "Kişiler", "Mağaza",
        "Mesajlar", "Müzik", "Notlar", "Radyo", "Saat", "Sağlık", "Sistem Merkezi", "Takvim", "Tarayıcı", "Telefon",
        "Video", "Yedekleme", "Ses Kaydı",
    )
    private val apps = names.mapIndexed { i, name -> App(name, "app.$i", name, icon(i, name), removable = i % 2 == 0) }
    private val opened = mutableListOf<String>()
    private val removed = mutableListOf<String>()
    private var calendar = 0
    private var clock = 0

    /** Plain made-up icons; the real ones come from the apps on the phone. */
    private fun icon(i: Int, name: String) = Bitmap.createBitmap(120, 120, Bitmap.Config.ARGB_8888).also {
        val colors = listOf(0xFF0EA5E9, 0xFF16A34A, 0xFFF59E0B, 0xFF7C3AED, 0xFFDC2626, 0xFF0D9488)
        val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = colors[i % colors.size].toInt() }
        val canvas = Canvas(it)
        canvas.drawRoundRect(4f, 4f, 116f, 116f, 32f, 32f, paint)
        paint.color = 0xFFFFFFFF.toInt()
        paint.textSize = 60f
        paint.textAlign = Paint.Align.CENTER
        canvas.drawText(name.take(1), 60f, 81f, paint)
    }.asImageBitmap()

    private fun show(
        dark: Boolean = false,
        installed: List<App>? = apps,
        alarm: LocalDateTime? = LocalDateTime.of(2026, 12, 30, 7, 30),
    ) {
        rule.setContent {
            MobilTheme(dark) {
                HomeScreen(
                    apps = installed,
                    dock = apps.filter { it.label in setOf("Telefon", "Mesajlar", "Tarayıcı", "Kamera") },
                    now = LocalDateTime.of(2026, 12, 30, 10, 9),
                    nextAlarm = alarm,
                    homePresses = 0,
                    keepBack = true,
                    onOpen = { opened += it.label },
                    onDetails = {},
                    onRemove = { removed += it.label },
                    onCalendar = { calendar++ },
                    onClock = { clock++ },
                )
            }
        }
        rule.waitForIdle()
    }

    @Test
    fun light() {
        show()
        rule.onNodeWithText("Çarşamba").assertIsDisplayed()
        rule.onNodeWithText("Ayarlar").assertIsDisplayed()
        savePicture(rule.activity, "home-light")
    }

    @Test
    fun dark() {
        show(dark = true)
        savePicture(rule.activity, "home-dark")
    }

    @Test
    @Config(qualifiers = "tr-w320dp-h568dp-xhdpi")
    fun small() {
        show()
        rule.onNodeWithText("Ayarlar").assertIsDisplayed()
        // The last icon of the dock must not be squeezed on the narrowest phones
        rule.onNodeWithContentDescription("Telefon").assertWidthIsAtLeast(56.dp)
        savePicture(rule.activity, "home-small")
    }

    @Test
    fun `a tap opens the app`() {
        show()
        rule.onNodeWithText("Galeri").performClick()
        assertEquals(listOf("Galeri"), opened)
    }

    @Test
    fun `search finds and opens the first app`() {
        show()
        val field = rule.onNodeWithContentDescription("Uygulama ara")
        field.performTextInput("sagl")
        rule.onNodeWithText("Sağlık").assertIsDisplayed()
        rule.onNodeWithText("Ayarlar").assertDoesNotExist()
        savePicture(rule.activity, "home-search")
        field.performImeAction()
        assertEquals(listOf("Sağlık"), opened)
    }

    @Test
    fun `unknown words say so`() {
        show()
        rule.onNodeWithContentDescription("Uygulama ara").performTextInput("qqq")
        rule.onNodeWithText("Bu adda uygulama yok").assertIsDisplayed()
    }

    @Test
    fun `only added apps can be removed`() {
        show()
        rule.onNodeWithText("Çağrılar").performTouchInput { longClick() }
        rule.onNodeWithText("Uygulama bilgisi").assertIsDisplayed()
        rule.onNodeWithText("Kaldır").assertDoesNotExist()
        rule.onNodeWithText("Uygulama bilgisi").performClick()
        rule.onNodeWithText("Ayarlar").performTouchInput { longClick() }
        rule.onNodeWithText("Kaldır").performClick()
        assertEquals(listOf("Ayarlar"), removed)
        assertEquals(emptyList<String>(), opened)
    }

    @Test
    fun `shows the time of the next alarm`() {
        show()
        rule.onNodeWithContentDescription("Sonraki alarm 07:30").assertIsDisplayed()
    }

    @Test
    fun `no badge when no alarm is set`() {
        show(alarm = null)
        rule.onNodeWithContentDescription("Sonraki alarm 07:30").assertDoesNotExist()
    }

    @Test
    fun `the date opens the calendar, the clock opens the alarms`() {
        show()
        rule.onNodeWithText("Çarşamba").performClick()
        rule.onNodeWithContentDescription("10:09").performClick()
        rule.onNodeWithContentDescription("Sonraki alarm 07:30").performClick()
        assertEquals(1, calendar)
        assertEquals(2, clock)
    }
}
