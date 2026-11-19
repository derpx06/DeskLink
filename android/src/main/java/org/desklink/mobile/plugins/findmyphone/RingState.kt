/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.findmyphone

import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow

/**
 * Which computer is ringing this phone right now (its device id), or null. Set when its ring request arrives, cleared by whatever ends
 * the ring: Stop, Found it, the minute running out, the link going. The ring screen watches it and closes the moment it is null.
 */
object RingState {
    private val current = MutableStateFlow<String?>(null)
    val active: StateFlow<String?> get() = current

    /** The ring screen is in front (set by it): the plugin posts the notification itself when it never gets there. */
    @Volatile @JvmStatic var screenUp = false

    @JvmStatic fun begin(deviceId: String) { current.value = deviceId }
    /** Ends [deviceId]'s ring only: another computer's plugin going away must not silence this one. */
    @JvmStatic fun end(deviceId: String?) { if (current.value == deviceId) current.value = null }
}

/** How a ring request is shown. Pure, so a test can pin each case. */
object RingRules {
    enum class Display { ACTIVITY, NOTIFICATION }

    /**
     * The call-style screen opens directly when the app is in front (and below Android 10, which has no limit on starting one). Otherwise
     * a heads-up alarm notification with Stop: since Android 10 a service may not open a screen over another app, locked or not, and
     * the full-screen intent that could is a Play-restricted permission this build does not declare (docs/PLAY_DATA_SAFETY.md).
     */
    fun display(sdk: Int, appInFront: Boolean): Display =
        if (sdk < android.os.Build.VERSION_CODES.Q || appInFront) Display.ACTIVITY else Display.NOTIFICATION
}
