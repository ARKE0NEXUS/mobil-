package io.github.arke0nexus.mobil.center

import android.app.KeyguardManager
import android.app.usage.StorageStatsManager
import android.content.Context
import android.os.Build
import android.os.storage.StorageManager
import android.provider.Settings
import java.time.LocalDate
import java.time.format.DateTimeParseException
import java.time.temporal.ChronoUnit

/** What this phone says about itself. Null means that Android did not tell us. */
data class Facts(
    val appVersion: String,
    val deviceName: String?,
    val model: String,
    val android: String,
    val build: String,
    val kernel: String?,
    val patch: LocalDate?,
    val usedBytes: Long?,
    val totalBytes: Long?,
    val screenLock: Boolean,
    val usbDebugging: Boolean,
)

enum class Worry { NO_SCREEN_LOCK, OLD_PATCH, USB_DEBUGGING }

/** Security fixes come monthly or every three months; four months without one is late. */
private const val PATCH_DAYS = 120L

/** The most serious first. */
fun worries(facts: Facts, today: LocalDate): List<Worry> = buildList {
    if (!facts.screenLock) add(Worry.NO_SCREEN_LOCK)
    if (facts.patch != null && ChronoUnit.DAYS.between(facts.patch, today) > PATCH_DAYS) add(Worry.OLD_PATCH)
    if (facts.usbDebugging) add(Worry.USB_DEBUGGING)
}

fun patchDate(text: String): LocalDate? = try {
    LocalDate.parse(text)
} catch (_: DateTimeParseException) {
    null
}

/** Brand and model once, although many makers repeat the brand in the model. */
fun modelName(maker: String, model: String): String =
    if (model.startsWith(maker, ignoreCase = true)) model else "${maker.replaceFirstChar(Char::uppercase)} $model"

/** Asks the storage service, so not for the main thread. */
fun readFacts(context: Context): Facts {
    val resolver = context.contentResolver
    val storage = context.getSystemService(StorageStatsManager::class.java)
    val total = runCatching { storage.getTotalBytes(StorageManager.UUID_DEFAULT) }.getOrNull()
    val free = runCatching { storage.getFreeBytes(StorageManager.UUID_DEFAULT) }.getOrNull()
    return Facts(
        appVersion = context.packageManager.getPackageInfo(context.packageName, 0).versionName.orEmpty(),
        deviceName = Settings.Global.getString(resolver, Settings.Global.DEVICE_NAME)?.takeIf(String::isNotBlank),
        model = modelName(Build.MANUFACTURER, Build.MODEL),
        android = Build.VERSION.RELEASE,
        build = Build.DISPLAY,
        kernel = System.getProperty("os.version"),
        patch = patchDate(Build.VERSION.SECURITY_PATCH),
        usedBytes = if (total != null && free != null) total - free else null,
        totalBytes = total,
        screenLock = context.getSystemService(KeyguardManager::class.java).isDeviceSecure,
        usbDebugging = Settings.Global.getInt(resolver, Settings.Global.ADB_ENABLED, 0) != 0,
    )
}
