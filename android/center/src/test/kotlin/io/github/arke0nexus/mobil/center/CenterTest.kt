package io.github.arke0nexus.mobil.center

import androidx.activity.ComponentActivity
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import io.github.arke0nexus.mobil.kit.MobilTheme
import io.github.arke0nexus.mobil.testing.savePicture
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.time.LocalDate

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = "tr-w360dp-h780dp-xhdpi")
class CenterTest {
    @get:Rule
    val rule = createAndroidComposeRule<ComponentActivity>()

    private val today = LocalDate.of(2026, 12, 30)
    private val good = Facts(
        appVersion = "0.1",
        deviceName = "Deneme telefonu",
        model = "Örnek Model 1",
        android = "16",
        build = "ORNEK.250605.031",
        kernel = "6.6.0-ornek",
        patch = LocalDate.of(2026, 11, 1),
        usedBytes = 185_000_000_000,
        totalBytes = 256_000_000_000,
        screenLock = true,
        usbDebugging = false,
    )
    private val opened = mutableListOf<Place>()

    private fun show(facts: Facts, dark: Boolean = false, page: Page = Page.HOME) {
        rule.setContent { MobilTheme(dark) { CenterScreen(facts, today, { opened += it }, page) } }
        rule.waitForIdle()
    }

    @Test
    fun `worst worry comes first`() {
        assertEquals(emptyList<Worry>(), worries(good, today))
        assertEquals(emptyList<Worry>(), worries(good.copy(patch = null), today))
        assertEquals(
            listOf(Worry.NO_SCREEN_LOCK, Worry.OLD_PATCH, Worry.USB_DEBUGGING),
            worries(good.copy(screenLock = false, patch = LocalDate.of(2026, 1, 1), usbDebugging = true), today),
        )
    }

    @Test
    fun `names and dates of all makers`() {
        assertEquals("Marka A1", modelName("marka", "A1"))
        assertEquals("Marka A1", modelName("MARKA", "Marka A1"))
        assertEquals(LocalDate.of(2026, 11, 1), patchDate("2026-11-01"))
        assertNull(patchDate(""))
    }

    @Test
    fun `facts can be read`() {
        val facts = readFacts(RuntimeEnvironment.getApplication())
        assertEquals("0.1", facts.appVersion)
    }

    @Test
    fun protected() {
        show(good)
        rule.onNodeWithText("Telefonunuz korunuyor").assertIsDisplayed()
        savePicture(rule.activity, "center-light")
        rule.onNodeWithText("Güvenlik").performClick()
        assertEquals(listOf(Place.SECURITY), opened)
    }

    @Test
    fun `a worry leads to its page`() {
        show(good.copy(usbDebugging = true), dark = true)
        savePicture(rule.activity, "center-worry-dark")
        rule.onNodeWithText("Korumaya bakmanız gerekiyor").performClick()
        assertEquals(listOf(Place.DEVELOPER), opened)
    }

    @Test
    fun about() {
        show(good)
        rule.onNodeWithText("Telefon hakkında").performScrollTo().performClick()
        rule.onNodeWithText("Mobil İşletim Sistemi").assertIsDisplayed()
        rule.onNodeWithText("Deneme telefonu").assertExists()
        savePicture(rule.activity, "center-about-light")
        rule.onNodeWithContentDescription("Geri").performClick()
        rule.onNodeWithText("Telefonunuz korunuyor").assertIsDisplayed()
    }

    @Test
    fun aboutDark() {
        show(good, dark = true, page = Page.ABOUT)
        savePicture(rule.activity, "center-about-dark")
    }
}
