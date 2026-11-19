/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.components

import android.widget.Toast
import android.app.Activity
import android.content.Context
import android.os.Handler
import android.os.Looper
import android.view.Gravity
import android.view.ViewGroup
import android.widget.FrameLayout
import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.ComposeView
import androidx.compose.ui.unit.dp
import org.desklink.mobile.ui.compose.DeskLinkTheme

/**
 * The message for a place with no snackbar host: the same flat inverse-surface bar as [DeskSnackbar], drawn over the open
 * activity and gone after 3 s (5 s for [long]). A newer message replaces the one on screen.
 *
 * Android 11+ draws only the system's own text for a toast of an app that is not in front, so a message that has to outlive
 * its window uses [system]. Every `Toast.makeText` of the app is in this file (a source test pins that); the ones kept as system
 * toasts are listed here:
 *  - a service or plugin telling something while no DeskLink window is open (`show` is given its application context);
 *  - an activity that finishes at once after telling (the share target, the send-selected-text menu item, the invisible
 *    clipboard activity, the widget action activity): its window is gone before a bar could be read.
 */
object DeskToast {
    private const val SHORT_MS = 3_000L
    private const val LONG_MS = 5_000L
    private val main = Handler(Looper.getMainLooper())
    private var showing: Pair<ViewGroup, ComposeView>? = null
    private var hide: Runnable? = null

    /** The activity's window when [context] is one that is on screen, else null (the message then goes to [system]). */
    internal fun hostOf(context: Context): ComponentActivity? {
        var c: Context? = context
        while (c is android.content.ContextWrapper) {
            if (c is Activity) return (c as? ComponentActivity)?.takeIf { !it.isFinishing && !it.isDestroyed }
            c = c.baseContext
        }
        return null
    }

    @JvmStatic
    @JvmOverloads
    fun show(context: Context, text: CharSequence, long: Boolean = false) {
        val activity = hostOf(context)
        if (activity == null || Looper.myLooper() != Looper.getMainLooper()) return system(context, text, long)
        val root = activity.findViewById<ViewGroup>(android.R.id.content) ?: return system(context, text, long)
        clear()
        val bar = ComposeView(activity).apply {
            setContent {
                DeskLinkTheme(activity) {
                    DeskSnackbar(text.toString(), Modifier.padding(horizontal = 12.dp, vertical = 12.dp).navigationBarsPadding())
                }
            }
        }
        root.addView(bar, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.BOTTOM))
        showing = root to bar
        hide = Runnable { clear() }.also { main.postDelayed(it, if (long) LONG_MS else SHORT_MS) }
    }

    @JvmStatic
    @JvmOverloads
    fun show(context: Context, textRes: Int, long: Boolean = false) = show(context, context.getString(textRes), long)

    /** The system's own toast: for a message with no window to draw in or one that outlives it (see the list above). */
    @JvmStatic
    @JvmOverloads
    fun system(context: Context, text: CharSequence, long: Boolean = false) {
        Toast.makeText(context.applicationContext, text, if (long) Toast.LENGTH_LONG else Toast.LENGTH_SHORT).show()
    }

    @JvmStatic
    @JvmOverloads
    fun system(context: Context, textRes: Int, long: Boolean = false) = system(context, context.getString(textRes), long)

    /** Removes the bar on screen now (tests, and a newer message). */
    @JvmStatic
    fun clear() {
        hide?.let { main.removeCallbacks(it) }
        hide = null
        showing?.let { (root, bar) -> root.removeView(bar) }
        showing = null
    }

    /** The text of the bar on screen, for tests. */
    internal fun isShowing(): Boolean = showing != null
}
