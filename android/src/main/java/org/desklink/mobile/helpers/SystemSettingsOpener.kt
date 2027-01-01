package org.desklink.mobile.helpers

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.Settings
import org.desklink.mobile.R

/**
 * Opens a system settings page for an Allow button. Some phones (Xiaomi, HyperOS, ColorOS) have no
 * page for an action, or block it for an app that was not installed from a store: the button used to
 * do nothing at all. Now it falls back to DeskLink's own App info page and says what to do there.
 */
object SystemSettingsOpener {
    /** A web page in the browser, never in an app that claims its host (github.com opens the GitHub app). False when there is no browser. */
    fun openInBrowser(context: Context, url: String): Boolean {
        val view = Intent(Intent.ACTION_VIEW, Uri.parse(url))
        val viaBrowser = Intent.makeMainSelectorActivity(Intent.ACTION_MAIN, Intent.CATEGORY_APP_BROWSER).setData(Uri.parse(url))
        if (tryStart(context, viaBrowser) || tryStart(context, view)) return true
        org.desklink.mobile.ui.compose.components.DeskToast.system(context, R.string.update_no_browser, long = true)
        return false
    }

    /** Starts [intent] and says whether it opened; no fallback, no toast. */
    fun tryStart(context: Context, intent: Intent): Boolean {
        val launch = if (context is android.app.Activity) intent else Intent(intent).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        return try { context.startActivity(launch); true } catch (_: android.content.ActivityNotFoundException) { false } catch (_: SecurityException) { false }
    }

    /** True when [intent] opened; false when the App info fallback did. */
    fun open(context: Context, intent: Intent): Boolean {
        val launch = if (context is android.app.Activity) intent else Intent(intent).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        if (runCatching { context.startActivity(launch) }.isSuccess) return true
        val details = Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null))
        if (context !is android.app.Activity) details.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        runCatching { context.startActivity(details) }
        org.desklink.mobile.ui.compose.components.DeskToast.system(context, R.string.settings_open_fallback_hint, long = true)
        return false
    }
}
