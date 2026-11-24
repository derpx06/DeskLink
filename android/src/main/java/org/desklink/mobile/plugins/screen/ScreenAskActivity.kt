/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.screen

import android.os.Bundle
import android.os.Handler
import android.os.Looper
import androidx.activity.compose.setContent
import androidx.compose.material3.Text
import androidx.compose.ui.window.DialogProperties
import org.desklink.mobile.ui.compose.DeskLinkTheme
import org.desklink.mobile.ui.compose.components.DeskDialog
import org.desklink.mobile.ui.compose.components.DialogAction
import org.desklink.mobile.ui.compose.components.rememberArmed
import androidx.appcompat.app.AppCompatActivity
import org.desklink.mobile.DeskLinkApplication
import org.desklink.mobile.R

/**
 * A desk's ask to see this screen, as a pop-up over whatever app is open: "<desk> wants to see your screen", Allow / Not now.
 * Allow goes straight on to Android's own consent prompt (which cannot be skipped; "Always allow" also sets the peer's grant to on) and the share starts when that is accepted;
 * Not now (or Back) tells the desk. Nothing is allowed without the person's tap here. Not exported.
 */
class ScreenAskActivity : AppCompatActivity() {
    private var deviceId: String? = null
    private var answered = false
    private val timeout = Handler(Looper.getMainLooper())

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val id = intent.getStringExtra(EXTRA_DEVICE_ID)
        val device = id?.let { runCatching { DeskLinkApplication.getInstance().getDevice(it) }.getOrNull() }
        if (device == null || !device.isPaired) return finish()
        deviceId = id
        showing = id
        shown = id to android.os.SystemClock.elapsedRealtime()
        ScreenControlPlugin.cancelAsk(this, id)
        val neutral = org.desklink.mobile.webrtc.ScreenExchange.neutralPeer(device.deviceType)
        val title = getString(R.string.screen_share_prompt_title, device.name)
        val message = getString(R.string.screen_share_prompt_text)
        setContent {
            DeskLinkTheme(this) {
                // Allow goes on to Android's capture prompt: dead for a moment and while another window covers the pop-up. Outside taps do not answer it.
                val armed = rememberArmed()
                DeskDialog(
                    onDismissRequest = { notNow() },
                    title = title,
                    protectTouches = true,
                    properties = DialogProperties(dismissOnClickOutside = false),
                    text = { Text(message) },
                    // One prompt, then Android's own: "Always allow" writes the per-peer grant (neutral peers read it) and goes on.
                    extra = if (neutral) DialogAction(getString(R.string.screen_share_prompt_always)) { always() } else null,
                    confirm = DialogAction(getString(R.string.screen_share_prompt_allow), enabled = armed) { allow() },
                    dismiss = DialogAction(getString(R.string.screen_share_prompt_not_now)) { notNow() },
                )
            }
        }
        // The desk stops waiting after the same time: the pop-up goes with it.
        timeout.postDelayed({ answered = true; finish() }, ScreenControlPlugin.PROMPT_TIMEOUT_MS)
    }

    /** A second desk asking while this pop-up is up: the first is told "not now" and the pop-up is for the newer ask. */
    override fun onNewIntent(intent: android.content.Intent) {
        super.onNewIntent(intent)
        val next = intent.getStringExtra(EXTRA_DEVICE_ID) ?: return
        if (next == deviceId) return
        notNow()
        startActivity(android.content.Intent(this, ScreenAskActivity::class.java).putExtra(EXTRA_DEVICE_ID, next))
    }

    private fun allow() {
        answered = true
        deviceId?.let { startActivity(ScreenControlPlugin.projectionIntent(this, it)) }
        finish()
    }

    private fun always() {
        deviceId?.let { org.desklink.mobile.plugins.permissions.LocalPermissions.setScreenGrant(this, it, org.desklink.mobile.plugins.permissions.Grant.ON) }
        allow()
    }

    private fun notNow() {
        if (answered) return
        answered = true
        deviceId?.let { ScreenControlPlugin.declined(this, it) }
        finish()
    }

    override fun onDestroy() {
        timeout.removeCallbacksAndMessages(null)
        if (showing == deviceId) showing = null
        super.onDestroy()
    }

    companion object {
        const val EXTRA_DEVICE_ID = "deviceId"

        /** The desk whose ask is on screen now, if any: the heads-up fallback is not posted over it. */
        @Volatile
        var showing: String? = null
            private set

        @Volatile
        private var shown: Pair<String, Long>? = null

        /** Whether the pop-up for [deviceId] came up at [since] or later (it may have been answered already). */
        fun shownSince(deviceId: String, since: Long): Boolean = shown?.let { it.first == deviceId && it.second >= since } == true
    }
}
