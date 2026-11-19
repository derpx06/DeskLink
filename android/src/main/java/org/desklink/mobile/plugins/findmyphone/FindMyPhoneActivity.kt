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
import org.desklink.mobile.DeskLinkApplication
import org.desklink.mobile.helpers.DeskNames
import org.desklink.mobile.ui.compose.DeskLinkDarkTheme

/**
 * The call-style screen of "Find my phone": the computer is ringing this phone. Not exported (only this app starts it). It rings while
 * it is in front and ends the moment it is left, Stop or Found it is pressed, a volume key, Back or the power key is used, the
 * computer stops (the link goes), or the minute is up ([RingState]).
 */
class FindMyPhoneActivity : ComponentActivity() {
    private var deviceId: String? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        val id = intent.getStringExtra(EXTRA_DEVICE_ID)
        // Opened with nothing ringing (a stale notification tap, a restored task): nothing to show.
        if (id == null || RingState.active.value != id) return finish()
        deviceId = id
        @Suppress("DEPRECATION")
        window.addFlags(
            WindowManager.LayoutParams.FLAG_DISMISS_KEYGUARD or WindowManager.LayoutParams.FLAG_SHOW_WHEN_LOCKED or
                WindowManager.LayoutParams.FLAG_TURN_SCREEN_ON or WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON,
        )
        val computer = DeskNames.of(id)
        setContent {
            DeskLinkDarkTheme(this) {
                val ringing by RingState.active.collectAsState()
                // The computer stopped, or the minute ran out: close with it.
                LaunchedEffect(ringing) { if (ringing != id) finish() }
                BackHandler { stop() }
                RingScreen(computer, onStop = ::stop, onFound = ::stop)
            }
        }
    }

    private fun plugin() = deviceId?.let { DeskLinkApplication.getInstance().getDevicePlugin(it, FindMyPhonePlugin::class.java) }

    private fun stop() {
        plugin()?.let { it.stopPlaying(); it.stopFlashing() }
        RingState.end(deviceId)
        finish()
    }

    /** A stuck ring is always stoppable: a volume key ends it like Stop. */
    override fun onKeyDown(keyCode: Int, event: KeyEvent?): Boolean {
        if (keyCode == KeyEvent.KEYCODE_VOLUME_UP || keyCode == KeyEvent.KEYCODE_VOLUME_DOWN) { stop(); return true }
        return super.onKeyDown(keyCode, event)
    }

    override fun onStart() {
        super.onStart()
        val plugin = plugin() ?: return
        plugin.startPlaying()
        plugin.startFlashing()
        plugin.hideNotification()
    }

    override fun onStop() {
        super.onStop()
        // Leaving the screen (power key, home, another app) ends the ring, as before.
        val plugin = plugin() ?: return
        plugin.stopPlaying()
        plugin.stopFlashing()
        if (!isChangingConfigurations) finish()
    }

    companion object {
        const val EXTRA_DEVICE_ID = "deviceId"
        fun intent(context: Context, deviceId: String): Intent =
            Intent(context, FindMyPhoneActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK).putExtra(EXTRA_DEVICE_ID, deviceId)
    }
}
