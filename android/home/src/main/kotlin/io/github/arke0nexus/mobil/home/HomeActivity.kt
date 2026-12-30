package io.github.arke0nexus.mobil.home

import android.app.AlarmManager
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.LauncherApps
import android.net.Uri
import android.os.Bundle
import android.os.UserHandle
import android.provider.AlarmClock
import android.util.Log
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.ContextCompat
import androidx.lifecycle.lifecycleScope
import io.github.arke0nexus.mobil.kit.MobilTheme
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.time.Instant
import java.time.LocalDateTime
import java.time.ZoneId

class HomeActivity : ComponentActivity() {
    private lateinit var source: AppSource
    private var apps by mutableStateOf<List<App>?>(null)
    private var dock by mutableStateOf<List<App>>(emptyList())
    private var now by mutableStateOf(LocalDateTime.now())
    private var nextAlarm by mutableStateOf<LocalDateTime?>(null)

    /** Counts presses of the home key, which bring the first page back. */
    private var homePresses by mutableIntStateOf(0)
    private var isHome by mutableStateOf(false)
    private var loading: Job? = null

    private val clock = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            now = LocalDateTime.now()
            refreshAlarm()
        }
    }

    private val changes = object : LauncherApps.Callback() {
        override fun onPackageAdded(packageName: String, user: UserHandle) = reload()
        override fun onPackageRemoved(packageName: String, user: UserHandle) = reload()
        override fun onPackageChanged(packageName: String, user: UserHandle) = reload()
        override fun onPackagesAvailable(names: Array<out String>, user: UserHandle, replacing: Boolean) = reload()
        override fun onPackagesUnavailable(names: Array<out String>, user: UserHandle, replacing: Boolean) = reload()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        window.isNavigationBarContrastEnforced = false
        source = AppSource(this)
        isHome = intent.hasCategory(Intent.CATEGORY_HOME)
        source.watch(changes)
        reload()
        setContent {
            MobilTheme {
                HomeScreen(
                    apps = apps,
                    dock = dock,
                    now = now,
                    nextAlarm = nextAlarm,
                    homePresses = homePresses,
                    keepBack = isHome,
                    onOpen = { app -> attempt { source.open(app) } },
                    onDetails = { app -> attempt { source.showDetails(app) } },
                    onRemove = { app ->
                        attempt { startActivity(Intent(Intent.ACTION_DELETE, Uri.fromParts("package", app.packageName, null))) }
                    },
                    onCalendar = {
                        attempt {
                            startActivity(
                                Intent.makeMainSelectorActivity(Intent.ACTION_MAIN, Intent.CATEGORY_APP_CALENDAR)
                                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
                            )
                        }
                    },
                    onClock = {
                        attempt {
                            startActivity(Intent(AlarmClock.ACTION_SHOW_ALARMS).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
                        }
                    },
                )
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        isHome = intent.hasCategory(Intent.CATEGORY_HOME)
        homePresses++
    }

    override fun onStart() {
        super.onStart()
        now = LocalDateTime.now()
        refreshAlarm()
        val filter = IntentFilter(Intent.ACTION_TIME_TICK).apply {
            addAction(Intent.ACTION_TIME_CHANGED)
            addAction(Intent.ACTION_TIMEZONE_CHANGED)
            addAction(AlarmManager.ACTION_NEXT_ALARM_CLOCK_CHANGED)
        }
        ContextCompat.registerReceiver(this, clock, filter, ContextCompat.RECEIVER_NOT_EXPORTED)
        // The user may have chosen another browser or phone app meanwhile
        apps?.let { dock = source.dock(it) }
    }

    override fun onStop() {
        unregisterReceiver(clock)
        super.onStop()
    }

    override fun onDestroy() {
        source.unwatch(changes)
        super.onDestroy()
    }

    private fun reload() {
        loading?.cancel()
        loading = lifecycleScope.launch {
            val iconPx = resources.getDimensionPixelSize(R.dimen.icon)
            val (all, chosen) = withContext(Dispatchers.Default) {
                source.load(iconPx).let { it to source.dock(it) }
            }
            apps = all
            dock = chosen
            Log.i(TAG, "apps: ${all.size}, dock: ${chosen.size}")
        }
    }

    /** The time of the next alarm set in any clock app, or null when none is set. */
    private fun refreshAlarm() {
        val info = getSystemService(AlarmManager::class.java)?.nextAlarmClock
        nextAlarm = info?.let {
            Instant.ofEpochMilli(it.triggerTime).atZone(ZoneId.systemDefault()).toLocalDateTime()
        }
    }

    /** An app can disappear between drawing its icon and the tap on it. */
    private fun attempt(action: () -> Unit) {
        try {
            action()
        } catch (e: RuntimeException) {
            Log.w(TAG, "app did not open", e)
            Toast.makeText(this, R.string.could_not_open, Toast.LENGTH_SHORT).show()
        }
    }

    private companion object {
        const val TAG = "MobilHome"
    }
}
