/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.clipboard

import org.desklink.mobile.ui.compose.components.DeskToast
import android.content.Intent
import android.os.Bundle
import androidx.activity.compose.setContent
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import org.desklink.mobile.ui.compose.DeskLinkTheme
import org.desklink.mobile.ui.compose.components.ConfirmSendDialog
import org.desklink.mobile.ui.compose.components.PickComputerDialog
import org.desklink.mobile.ui.compose.components.rememberArmed
import androidx.appcompat.app.AppCompatActivity
import org.desklink.mobile.Device
import org.desklink.mobile.DeskLinkApplication
import org.desklink.mobile.R
import org.desklink.mobile.plugins.Plugin

/**
 * "Send to computer" in the text-selection menu of any app (PROCESS_TEXT). This is the release-safe way to send a phone copy without
 * a tap in DeskLink and without READ_LOGS: the selected text arrives in the intent, so no clipboard read is needed.
 *
 * It is exported (the system menu of other apps must reach it), so an app can also start it with any text. Therefore nothing is sent
 * until the person taps a computer or Send on a sheet that shows what and to whom (as the share target does); there is no way to
 * skip the sheet, because nothing tells a selection menu's start from any other app's. The text is only ever read from the intent
 * and nothing is returned to the calling app.
 */
class SendSelectedTextActivity : AppCompatActivity() {
    /** What the dialog shows now: the whole selected text and the computers that can take it. Null until it is known. */
    private class Pending(val text: String, val targets: List<Device>)
    private var pending by mutableStateOf<Pending?>(null)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val text = SendSelected.textOf(intent)
        val targets = SendSelected.targets()
        // The service was killed (ColorOS): this tap is the one place it may be started again, and the computer is given a moment to answer.
        if (SendSelected.plan(text, targets.size) == SendSelected.Plan.NO_COMPUTER && org.desklink.mobile.BackgroundService.instance == null) {
            runCatching { org.desklink.mobile.BackgroundService.ForceRefreshConnections(this) }
            DeskToast.system(this, getString(R.string.send_selected_connecting))
            val deadline = android.os.SystemClock.elapsedRealtime() + SendSelected.RECONNECT_WAIT_MS
            val handler = android.os.Handler(android.os.Looper.getMainLooper())
            handler.post(object : Runnable {
                override fun run() {
                    if (isFinishing) return
                    val now = SendSelected.targets()
                    if (now.isNotEmpty() || android.os.SystemClock.elapsedRealtime() >= deadline) show(text, now) else handler.postDelayed(this, 300)
                }
            })
            return
        }
        show(text, targets)
    }

    private fun show(text: String?, targets: List<Device>) {
        when (SendSelected.plan(text, targets.size)) {
            SendSelected.Plan.NO_TEXT -> return end(R.string.send_selected_nothing)
            SendSelected.Plan.TOO_LONG -> return end(R.string.send_selected_too_long)
            SendSelected.Plan.NO_COMPUTER -> return end(R.string.send_selected_no_computer)
            // The whole text is on the dialog (it is capped), with its length: what is shown is what is sent.
            SendSelected.Plan.ONE, SendSelected.Plan.CHOOSE -> pending = Pending(text!!, targets)
        }
        setContent {
            DeskLinkTheme(this) {
                val p = pending ?: return@DeskLinkTheme
                // The dialog ignores taps while another window covers it and for a moment after it appears (a tap placed under it by a caller).
                val armed = rememberArmed(SendSelected.TAP_DELAY_MS)
                val length = resources.getQuantityString(R.plurals.send_selected_length, p.text.length, p.text.length)
                if (p.targets.size == 1) {
                    ConfirmSendDialog(p.targets[0].name, p.text + "\n\n" + length, armed, onSend = { send(p.text, p.targets[0]) }, onCancel = ::finish)
                } else {
                    PickComputerDialog(p.text + "\n" + length, p.targets.map { it.name }, armed, onPick = { send(p.text, p.targets[it]) }, onCancel = ::finish)
                }
            }
        }
    }

    private fun send(text: String, device: Device) {
        val plugin = device.getPlugin(ClipboardPlugin::class.java) ?: return end(R.string.send_selected_no_computer)
        if (plugin.deskIgnoresClipboard()) return end(0, getString(R.string.clipboard_desk_off, device.name))
        val sent = plugin.sendSelected(text)
        org.desklink.mobile.helpers.AppLog.event("clipboard", if (sent) "selected text sent" else "selected text not sent")
        end(if (sent) 0 else R.string.send_selected_too_large, if (sent) getString(R.string.send_selected_sent, device.name) else null)
    }

    private fun end(message: Int, text: String? = null) {
        DeskToast.system(this, text ?: getString(message))
        finish()
    }

}

/** What "Send to computer" does with the selection and the computers that can take it (pure parts are tested). */
object SendSelected {
    /** How long a killed service is given to bring the computer back before "no computer" is said. */
    const val RECONNECT_WAIT_MS = 3_000L

    enum class Plan { NO_TEXT, TOO_LONG, NO_COMPUTER, ONE, CHOOSE }

    /** The longest text this action takes: all of it fits on the sheet, so everything that is sent has been shown. */
    const val MAX_CHARS = 2000

    /** The sheet ignores taps this long after it appears. */
    const val TAP_DELAY_MS = 400L



    /** The selected text of a PROCESS_TEXT intent; null for any other action or a blank selection. Read only. */
    fun textOf(intent: Intent): String? {
        if (intent.action != Intent.ACTION_PROCESS_TEXT) return null
        return runCatching { intent.getCharSequenceExtra(Intent.EXTRA_PROCESS_TEXT)?.toString() }.getOrNull()?.takeIf { it.isNotBlank() }
    }

    fun plan(text: String?, computers: Int): Plan = when {
        text == null -> Plan.NO_TEXT
        text.length > MAX_CHARS -> Plan.TOO_LONG
        computers <= 0 -> Plan.NO_COMPUTER
        computers == 1 -> Plan.ONE
        else -> Plan.CHOOSE
    }

    /** The computers that have clipboard sharing on and can take it now (paired, feature-ready). */
    fun targets(): List<Device> = runCatching {
        val key = Plugin.getPluginKey(ClipboardPlugin::class.java)
        DeskLinkApplication.getInstance().devices.values.filter { it.isPaired && it.isPluginEnabled(key) && it.hasActiveWebRtcFeatureTransport }
    }.getOrDefault(emptyList())
}
