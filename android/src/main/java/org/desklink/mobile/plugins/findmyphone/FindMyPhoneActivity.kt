/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.findmyphone

import android.content.Context
import android.content.Intent
import android.os.Bundle
import android.view.KeyEvent
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import org.desklink.mobile.DeskLinkApplication
import org.desklink.mobile.helpers.DeskNames
import org.desklink.mobile.ui.compose.DeskLinkDarkTheme

/**
 * The call-style screen of "Find my phone": what is shown while the computer rings this phone. Not exported (only this app starts it).
 * It is the picture only: [FindMyPhonePlugin] makes the sound, the light and the minute limit, so a ring never depends on this screen
 * opening. It ends the ring when it is left, Stop or Found it is pressed, a volume key or Back is used, and closes the moment the ring
 * ends by itself (the computer stops, the minute is up: [RingState]). A second computer ringing meanwhile changes the name shown.
 */
class FindMyPhoneActivity : ComponentActivity() {
    private var shown by mutableStateOf<String?>(null)

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        val id = intent.getStringExtra(EXTRA_DEVICE_ID)
        // Opened with nothing ringing (a stale notification tap, a restored task): nothing to show.
        if (id == null || RingState.active.value != id) return finish()
        shown = id
        @Suppress("DEPRECATION")
        window.addFlags(WindowManager.LayoutParams.FLAG_SHOW_WHEN_LOCKED or WindowManager.LayoutParams.FLAG_TURN_SCREEN_ON or WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        setContent {
            DeskLinkDarkTheme(this) {
                val ringing by RingState.active.collectAsState()
                // The computer stopped, or the minute ran out: close with it.
                LaunchedEffect(ringing, shown) { if (ringing == null) finish() }
                BackHandler { stop() }
                RingScreen(DeskNames.of(shown), onStop = ::stop, onFound = ::stop)
            }
        }
    }

    /** Another computer rang while this screen is up (the task is singleInstance): show it. Both keep ringing until stopped. */
    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        val id = intent.getStringExtra(EXTRA_DEVICE_ID)
        if (id != null && RingState.active.value == id) shown = id
    }

    /** Ends every ring: whichever computer is ringing, the one control stops it. */
    private fun stop() {
        DeskLinkApplication.getInstance().devices.values.forEach { device ->
            device.getPlugin(FindMyPhonePlugin::class.java)?.let { it.stopPlaying(); it.stopFlashing(); it.hideNotification() }
        }
        RingState.end(shown)
        finish()
    }

    /** A stuck ring is always stoppable: a volume key ends it like Stop. */
    override fun onKeyDown(keyCode: Int, event: KeyEvent?): Boolean {
        if (keyCode == KeyEvent.KEYCODE_VOLUME_UP || keyCode == KeyEvent.KEYCODE_VOLUME_DOWN) { stop(); return true }
        return super.onKeyDown(keyCode, event)
    }

    override fun onStart() {
        super.onStart()
        RingState.screenUp = true
        // The screen is the ring now: the notification the plugin may have posted is not needed.
        shown?.let { id -> DeskLinkApplication.getInstance().getDevicePlugin(id, FindMyPhonePlugin::class.java)?.hideNotification() }
    }

    override fun onStop() {
        super.onStop()
        RingState.screenUp = false
        // Leaving the screen (power key, home, another app) ends the ring, as before.
        if (!isChangingConfigurations) stop()
    }

    companion object {
        const val EXTRA_DEVICE_ID = "deviceId"
        fun intent(context: Context, deviceId: String): Intent =
            Intent(context, FindMyPhoneActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK).putExtra(EXTRA_DEVICE_ID, deviceId)
    }
}
