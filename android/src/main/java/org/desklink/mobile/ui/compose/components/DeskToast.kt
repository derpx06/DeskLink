/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.components

import org.desklink.mobile.ui.compose.screenTopPadding
import android.widget.Toast
import android.app.Activity
import android.content.Context
import android.os.Handler
import android.os.Looper
import android.view.Gravity
import android.view.ViewGroup
import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.lifecycle.setViewTreeLifecycleOwner
import androidx.lifecycle.findViewTreeLifecycleOwner
import androidx.lifecycle.findViewTreeViewModelStoreOwner
import androidx.savedstate.findViewTreeSavedStateRegistryOwner
import androidx.lifecycle.setViewTreeViewModelStoreOwner
import androidx.savedstate.setViewTreeSavedStateRegistryOwner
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
    // A window of its own (not a view in the content): a Dialog or sheet window sits over the activity's content, so a bar in
    // the content was hidden under it. A later window is drawn over the earlier ones; it takes neither touches nor focus.
    private var showing: android.app.Dialog? = null
    private var hide: Runnable? = null

    /** True while a full-screen player is open: the bar then sits at the top, off its controls. */
    @Volatile var atTop = false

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
        // From a link's own thread: shown from the main one, where the window can be found too.
        if (Looper.myLooper() != Looper.getMainLooper()) { main.post { show(context, text, long) }; return }
        if (activity == null) return system(context, text, long)
        clear()
        val top = atTop
        val bar = ComposeView(activity).apply {
            val decor = activity.window.decorView
            setViewTreeLifecycleOwner(decor.findViewTreeLifecycleOwner())
            setViewTreeSavedStateRegistryOwner(decor.findViewTreeSavedStateRegistryOwner())
            setViewTreeViewModelStoreOwner(decor.findViewTreeViewModelStoreOwner())
            setContent {
                DeskLinkTheme(activity) {
                    DeskSnackbar(text.toString(), Modifier.padding(horizontal = 12.dp, vertical = 12.dp).let { if (top) it.screenTopPadding() else it.navigationBarsPadding().imePadding() })
                }
            }
        }
        val dialog = android.app.Dialog(activity, android.R.style.Theme_Translucent_NoTitleBar).apply {
            setContentView(bar)
            window?.apply {
                setWindowAnimations(android.R.style.Animation_Toast)
                setGravity(if (top) Gravity.TOP else Gravity.BOTTOM)
                setLayout(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT)
                clearFlags(android.view.WindowManager.LayoutParams.FLAG_DIM_BEHIND)
                addFlags(android.view.WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE or android.view.WindowManager.LayoutParams.FLAG_NOT_TOUCH_MODAL or android.view.WindowManager.LayoutParams.FLAG_LAYOUT_NO_LIMITS)
                setBackgroundDrawableResource(android.R.color.transparent)
            }
            setCancelable(false)
        }
        runCatching { dialog.show() }.onFailure { return system(context, text, long) }
        showing = dialog
        // A non-focusable window is announced late or not at all by TalkBack: say it outright.
        bar.announceForAccessibility(text)
        // The bar's window belongs to the activity: gone with it, not left to leak until the timeout.
        activity.lifecycle.addObserver(object : androidx.lifecycle.DefaultLifecycleObserver {
            override fun onDestroy(owner: androidx.lifecycle.LifecycleOwner) {
                if (showing === dialog) clear()
            }
        })
        hide = Runnable { clear() }.also { main.postDelayed(it, durationOf(activity, text, long)) }
    }

    /** 3 s (5 s long), more for a long text (about 60 ms a letter past 40), and what TalkBack or the "time to read" setting asks for. */
    internal fun durationOf(context: Context, text: CharSequence, long: Boolean): Long {
        val base = (if (long) LONG_MS else SHORT_MS) + (text.length - 40).coerceAtLeast(0) * 60L
        val ms = base.coerceAtMost(9_000L)
        if (android.os.Build.VERSION.SDK_INT < 29) return ms
        val am = context.getSystemService(android.view.accessibility.AccessibilityManager::class.java) ?: return ms
        return am.getRecommendedTimeoutMillis(ms.toInt(), android.view.accessibility.AccessibilityManager.FLAG_CONTENT_TEXT).toLong()
    }

    @JvmStatic
    @JvmOverloads
    fun show(context: Context, textRes: Int, long: Boolean = false) = show(context, context.getString(textRes), long)

    /** The system's own toast: for a message with no window to draw in or one that outlives it (see the list above). */
    @JvmStatic
    @JvmOverloads
    fun system(context: Context, text: CharSequence, long: Boolean = false) {
        // A Toast made on a thread without a looper throws.
        if (Looper.myLooper() == null) { main.post { system(context, text, long) }; return }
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
        showing?.let { runCatching { it.dismiss() } }
        showing = null
    }

    /** The text of the bar on screen, for tests. */
    internal fun isShowing(): Boolean = showing != null
}
