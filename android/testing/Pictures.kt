package io.github.arke0nexus.mobil.testing

import android.graphics.Bitmap
import android.graphics.Canvas
import androidx.activity.ComponentActivity
import java.io.File

/** Saves what the window shows, so that a person can look at every screen after a change. */
fun savePicture(activity: ComponentActivity, name: String) {
    val view = activity.window.decorView
    check(view.width > 0 && view.height > 0) { "the window has no size" }
    val picture = Bitmap.createBitmap(view.width, view.height, Bitmap.Config.ARGB_8888)
    view.draw(Canvas(picture))
    val folder = File(checkNotNull(System.getProperty("screens"))).apply { mkdirs() }
    File(folder, "$name.png").outputStream().use { check(picture.compress(Bitmap.CompressFormat.PNG, 100, it)) }
}
