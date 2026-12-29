package io.github.arke0nexus.mobil.home

import androidx.compose.ui.graphics.ImageBitmap
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35])
class AppsTest {
    private fun apps(vararg names: String) = names.map { App(it, it, it, ImageBitmap(1, 1), removable = true) }

    private fun found(words: String, vararg names: String) = search(apps(*names), words).map { it.label }

    @Test
    fun `order is that of the Turkish alphabet`() {
        assertEquals(
            listOf("Ayarlar", "Çağrı", "Dosyalar", "Isı", "İşlem", "Şarkı", "Tarayıcı"),
            sorted(apps("Tarayıcı", "Şarkı", "İşlem", "Isı", "Dosyalar", "Çağrı", "Ayarlar")).map { it.label },
        )
    }

    @Test
    fun `search does not need Turkish letters`() {
        assertEquals(listOf("İşlem"), found("is", "İşlem", "Ayarlar"))
        assertEquals(listOf("Sağlık"), found("SAGL", "Sağlık", "Ayarlar"))
        assertEquals(listOf("Çağrı"), found("çağ", "Çağrı", "Ayarlar"))
    }

    @Test
    fun `names that begin with the words come first`() {
        assertEquals(listOf("Not Defteri", "Kanotum"), found("not", "Kanotum", "Not Defteri", "Ayarlar"))
        assertEquals(listOf("Play Store", "Restore"), found("store", "Restore", "Play Store"))
    }

    @Test
    fun `blank words show everything`() {
        assertEquals(2, search(apps("A", "B"), "  ").size)
    }

    @Test
    fun `there are always some rows and never too many`() {
        assertEquals(2, rowsFor(10f, 100f))
        assertEquals(4, rowsFor(430f, 100f))
        assertEquals(7, rowsFor(5000f, 100f))
    }
}
