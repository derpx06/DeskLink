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
    private var withControl = false
    private val timeout = Handler(Looper.getMainLooper())

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val id = intent.getStringExtra(EXTRA_DEVICE_ID)
        val device = id?.let { runCatching { DeskLinkApplication.getInstance().getDevice(it) }.getOrNull() }
        if (device == null || !device.isPaired) return finish()
        deviceId = id
        showing = id
        shown = id to android.os.SystemClock.elapsedRealtime()
        current = java.lang.ref.WeakReference(this)
        ScreenControlPlugin.cancelAsk(this, id)
        val neutral = org.desklink.mobile.webrtc.ScreenExchange.neutralPeer(device.deviceType)
        // One prompt for view and control when the viewer wanted both (ScreenExchange.holderPrompt): the answers are remembered, never re-asked.
        withControl = intent.getBooleanExtra(EXTRA_WITH_CONTROL, false)
        val title = getString(if (withControl) R.string.screen_control_prompt_title else R.string.screen_share_prompt_title, device.name)
        // Every viewer asks for control with the view; with the service off this prompt can only share, so it says so here, where the
        // person decides, instead of the viewer silently getting view only (2026-12-09).
        val viewOnlyNote = if (!withControl && !org.desklink.mobile.plugins.mousereceiver.AccessibilityGate.available(this)) {
            "\n\n" + getString(R.string.screen_share_prompt_view_only_note)
        } else {
            ""
        }
        val message = getString(if (withControl) R.string.screen_control_prompt_text else R.string.screen_share_prompt_text, device.name) + viewOnlyNote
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
                    // The combined prompt: "View only" and "Always allow" beside the primary and Not now;
                    extra = if (withControl) DialogAction(getString(R.string.screen_control_prompt_view_only)) { viewOnly() }
                    else if (neutral) DialogAction(getString(R.string.screen_share_prompt_always)) { always() } else null,
                    extra2 = if (withControl) DialogAction(getString(R.string.screen_share_prompt_always)) { always() } else null,
                    confirm = DialogAction(getString(if (withControl) R.string.screen_control_prompt_allow else R.string.screen_share_prompt_allow), enabled = armed) { allow() },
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
        startActivity(android.content.Intent(this, ScreenAskActivity::class.java).putExtra(EXTRA_DEVICE_ID, next).putExtra(EXTRA_WITH_CONTROL, intent.getBooleanExtra(EXTRA_WITH_CONTROL, false)))
    }

    private fun allow() {
        answered = true
        if (withControl) deviceId?.let { org.desklink.mobile.webrtc.ScreenExchange.Consent.markControl(it, true) }
        deviceId?.let { startActivity(ScreenControlPlugin.projectionIntent(this, it)) }
        finish()
    }

    private fun always() {
        deviceId?.let {
            org.desklink.mobile.plugins.permissions.LocalPermissions.setScreenGrant(this, it, org.desklink.mobile.plugins.permissions.Grant.ON)
            if (withControl) org.desklink.mobile.plugins.permissions.LocalPermissions.setControlGrant(this, it, org.desklink.mobile.plugins.permissions.Grant.ON)
        }
        allow()
    }

    /** Sees but is not controlled: remembered for the session (10 minutes), then on to Android's own prompt. */
    private fun viewOnly() {
        answered = true
        deviceId?.let {
            org.desklink.mobile.webrtc.ScreenExchange.Consent.markControl(it, false)
            startActivity(ScreenControlPlugin.projectionIntent(this, it))
        }
        finish()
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
        if (current?.get() === this) current = null
        super.onDestroy()
    }

    companion object {
        const val EXTRA_DEVICE_ID = "deviceId"
        const val EXTRA_WITH_CONTROL = "withControl"

        private var current: java.lang.ref.WeakReference<ScreenAskActivity>? = null

        /** The ask is moot (the share ended, the desk gave up): its pop-up goes, without telling the desk anything. */
        fun finishFor(deviceId: String) {
            current?.get()?.takeIf { it.deviceId == deviceId }?.let { a -> a.runOnUiThread { a.answered = true; a.finish() } }
        }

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
