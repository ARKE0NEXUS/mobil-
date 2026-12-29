package io.github.arke0nexus.mobil.center

import android.content.ActivityNotFoundException
import android.content.Intent
import android.os.Bundle
import android.provider.Settings
import android.util.Log
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.lifecycleScope
import io.github.arke0nexus.mobil.kit.MobilTheme
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.time.LocalDate

class CenterActivity : ComponentActivity() {
    private var facts by mutableStateOf<Facts?>(null)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        window.isNavigationBarContrastEnforced = false
        setContent {
            MobilTheme { CenterScreen(facts, LocalDate.now(), ::open) }
        }
    }

    /** The user may come back from Android's settings with other values. */
    override fun onResume() {
        super.onResume()
        lifecycleScope.launch {
            facts = withContext(Dispatchers.IO) { readFacts(this@CenterActivity) }
            Log.i("MobilCenter", "facts read")
        }
    }

    private fun open(place: Place) {
        val actions = when (place) {
            Place.SECURITY -> listOf(Settings.ACTION_SECURITY_SETTINGS)
            Place.UPDATES -> listOf("android.settings.SYSTEM_UPDATE_SETTINGS", Settings.ACTION_DEVICE_INFO_SETTINGS)
            Place.DISPLAY -> listOf(Settings.ACTION_DISPLAY_SETTINGS)
            Place.HOME -> listOf(Settings.ACTION_HOME_SETTINGS, Settings.ACTION_MANAGE_DEFAULT_APPS_SETTINGS)
            Place.STORAGE -> listOf(Settings.ACTION_INTERNAL_STORAGE_SETTINGS)
            Place.DEVELOPER -> listOf(Settings.ACTION_APPLICATION_DEVELOPMENT_SETTINGS)
            Place.ALL -> emptyList()
        } + Settings.ACTION_SETTINGS
        // Not every maker has every page; the last one exists everywhere
        for (action in actions) {
            try {
                startActivity(Intent(action))
                return
            } catch (_: ActivityNotFoundException) {
                Log.i("MobilCenter", "no page for $action")
            } catch (_: SecurityException) {
                Log.i("MobilCenter", "page is closed: $action")
            }
        }
        Toast.makeText(this, R.string.could_not_open, Toast.LENGTH_SHORT).show()
    }
}
