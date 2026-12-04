/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notifications

import android.Manifest
import android.content.Context
import android.content.pm.ApplicationInfo
import android.content.pm.LauncherApps
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.drawable.Drawable
import android.os.Build
import android.os.Bundle
import android.os.Process
import android.os.UserManager
import android.util.Log
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.appcompat.app.AppCompatActivity
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.asImageBitmap
import org.desklink.mobile.helpers.ThreadHelper
import org.desklink.mobile.ui.compose.DeskLinkTheme
import org.desklink.mobile.ui.compose.screen.legacy.AppPrivacy
import org.desklink.mobile.ui.compose.screen.legacy.FilterApp
import org.desklink.mobile.ui.compose.screen.legacy.NotificationFilterScreen

/**
 * "Choose apps": which apps' notifications go to the computer, the screen-off switch and each app's privacy options. The choices
 * are stored exactly as before (`AppDatabase` and the plugin's preference file named in the intent).
 */
class NotificationFilterActivity : AppCompatActivity() {
    private lateinit var database: AppDatabase
    private var apps by mutableStateOf<List<FilterApp>?>(null)
    private var allEnabled by mutableStateOf(false)
    private var screenOffOnly by mutableStateOf(false)

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        database = AppDatabase.getInstance(this)
        val preferences = getSharedPreferences(intent?.getStringExtra(NotificationsPlugin.PREFERENCE_KEY), Context.MODE_PRIVATE)
        screenOffOnly = preferences.getBoolean(NotificationsPlugin.PREF_NOTIFICATION_SCREEN_OFF, false)
        allEnabled = database.allEnabled
        ThreadHelper.execute {
            // A failure reads as "no apps" (with its line), never a spinner that spins for ever.
            val loaded = runCatching { loadApps() }.onFailure { Log.e(TAG, "Could not list apps", it) }.getOrDefault(emptyList())
            runOnUiThread { apps = loaded }
        }
        setContent {
            DeskLinkTheme(this) {
                NotificationFilterScreen(
                    screenOffOnly = screenOffOnly,
                    allEnabled = allEnabled,
                    apps = apps,
                    privacyOf = { pkg ->
                        AppPrivacy(
                            database.getPrivacy(pkg, AppDatabase.PrivacyOptions.BLOCK_CONTENTS),
                            database.getPrivacy(pkg, AppDatabase.PrivacyOptions.BLOCK_IMAGES),
                        )
                    },
                    onBack = ::finish,
                    onScreenOffOnly = {
                        screenOffOnly = it
                        preferences.edit().putBoolean(NotificationsPlugin.PREF_NOTIFICATION_SCREEN_OFF, it).apply()
                    },
                    onAll = { on ->
                        allEnabled = on
                        database.setAllEnabled(on)
                        apps = apps?.map { FilterApp(it.pkg, it.name, it.icon, on) }
                    },
                    onApp = { pkg, on ->
                        database.setEnabled(pkg, on)
                        apps = apps?.map { if (it.pkg == pkg) FilterApp(it.pkg, it.name, it.icon, on) else it }
                    },
                    onPrivacy = { pkg, contents, images ->
                        database.setPrivacy(pkg, AppDatabase.PrivacyOptions.BLOCK_CONTENTS, contents)
                        database.setPrivacy(pkg, AppDatabase.PrivacyOptions.BLOCK_IMAGES, images)
                    },
                )
            }
        }
    }

    /** Every app that can post notifications (the work profile's too), by name. Off the main thread. */
    private fun loadApps(): List<FilterApp> {
        val pm = packageManager
        val seen = HashSet<String>()
        val all = ArrayList<FilterApp>()
        fun add(info: ApplicationInfo) {
            if (!canPostNotifications(pm, info) || !seen.add(info.packageName)) return
            all += FilterApp(info.packageName, info.loadLabel(pm).toString(), icon(info.loadIcon(pm)), database.isEnabled(info.packageName))
        }
        pm.getInstalledApplications(0).forEach(::add)
        // Apps of the work profile.
        try {
            val me = Process.myUserHandle()
            val launcher = getSystemService(Context.LAUNCHER_APPS_SERVICE) as LauncherApps
            for (profile in (getSystemService(Context.USER_SERVICE) as UserManager).userProfiles) {
                if (profile == me) continue
                launcher.getActivityList(null, profile).forEach { add(it.applicationInfo) }
            }
        } catch (e: Exception) {
            Log.e(TAG, "Failed to get apps from work profile", e)
        }
        return all.sortedBy { it.name.lowercase() }
    }

    private fun canPostNotifications(pm: PackageManager, info: ApplicationInfo): Boolean {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU || info.targetSdkVersion < Build.VERSION_CODES.TIRAMISU) return true
        return try {
            pm.getPackageInfo(info.packageName, PackageManager.GET_PERMISSIONS).requestedPermissions?.contains(Manifest.permission.POST_NOTIFICATIONS) == true
        } catch (e: PackageManager.NameNotFoundException) {
            true
        }
    }

    private fun icon(drawable: Drawable) = run {
        val size = (48 * resources.displayMetrics.density).toInt()
        val bitmap = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888)
        drawable.setBounds(0, 0, size, size)
        drawable.draw(Canvas(bitmap))
        bitmap.asImageBitmap()
    }

    private companion object {
        const val TAG = "NotificationFilterActiv"
    }
}
