package io.github.arke0nexus.mobil.home

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.content.pm.LauncherApps
import android.graphics.Rect
import android.net.Uri
import android.os.Process
import android.os.UserHandle
import android.provider.MediaStore
import android.provider.Telephony
import android.telecom.TelecomManager
import androidx.compose.ui.graphics.asImageBitmap
import androidx.core.graphics.drawable.toBitmap

/** What Android knows about the installed apps. */
class AppSource(private val context: Context) {
    private val launcherApps = context.getSystemService(LauncherApps::class.java)
    private val user: UserHandle = Process.myUserHandle()

    /** Slow (it draws every icon): not for the main thread. */
    fun load(iconPx: Int): List<App> = sorted(
        launcherApps.getActivityList(null, user)
            .filter { it.componentName.packageName != context.packageName }
            .map { info ->
                App(
                    id = info.componentName.flattenToString(),
                    packageName = info.componentName.packageName,
                    label = info.label.toString(),
                    icon = info.getIcon(0).toBitmap(iconPx, iconPx).asImageBitmap(),
                    removable = info.applicationInfo.flags and ApplicationInfo.FLAG_SYSTEM == 0,
                )
            },
    )

    /** The apps the user calls, writes, browses and takes pictures with, as far as they are set. */
    fun dock(apps: List<App>): List<App> {
        val packages = listOf(
            context.getSystemService(TelecomManager::class.java)?.defaultDialerPackage,
            Telephony.Sms.getDefaultSmsPackage(context),
            handler(Intent(Intent.ACTION_VIEW, Uri.parse("https://example.org"))),
            handler(Intent(MediaStore.INTENT_ACTION_STILL_IMAGE_CAMERA)),
        )
        return packages.mapNotNull { wanted -> apps.firstOrNull { it.packageName == wanted } }.distinct()
    }

    private fun handler(intent: Intent): String? =
        context.packageManager.resolveActivity(intent, 0)?.activityInfo?.packageName

    fun open(app: App) = launcherApps.startMainActivity(component(app), user, null as Rect?, null)

    fun showDetails(app: App) = launcherApps.startAppDetailsActivity(component(app), user, null as Rect?, null)

    fun watch(callback: LauncherApps.Callback) = launcherApps.registerCallback(callback)

    fun unwatch(callback: LauncherApps.Callback) = launcherApps.unregisterCallback(callback)

    private fun component(app: App): ComponentName = requireNotNull(ComponentName.unflattenFromString(app.id))
}
