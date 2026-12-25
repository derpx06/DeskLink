/*
 * SPDX-FileCopyrightText: 2014 Ahmed I. Khalil <ahmedibrahimkhali@gmail.com>
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */
package org.desklink.mobile.plugins.mousepad

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.util.Log
import android.view.Choreographer
import androidx.core.content.edit
import org.desklink.mobile.DeskLinkApplication
import org.desklink.mobile.NetworkPacket
import org.desklink.mobile.backends.relay.RelayLinkCrypto
import org.desklink.mobile.helpers.TrustedDevices
import org.desklink.mobile.helpers.security.RsaHelper
import org.desklink.mobile.helpers.security.SslHelper
import org.desklink.mobile.plugins.Plugin
import org.desklink.mobile.plugins.PluginFactory.LoadablePlugin
import org.desklink.mobile.plugins.screen.ScreenControlPlugin
import org.desklink.mobile.R
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol
import org.desklink.mobile.webrtc.ControlLink

@LoadablePlugin
class MousePadPlugin : Plugin() {
    /** Only full control's handshake comes in. Whatever fails in it leaves the input ordinary. */
    override fun onPacketReceived(np: NetworkPacket): Boolean {
        if (np.type != DeskLinkProtocol.PACKET_TYPE_CONTROL) return false
        runCatching { onControlStep(np) }
            .onFailure { Log.w("DeskLink/Control", "Full control: ${np.getString("k").take(8)} was refused", it) }
        return true
    }

    /** One step from the computer or its full-control helper (docs/FULL-CONTROL.md). */
    private fun onControlStep(np: NetworkPacket) {
        val session = coordinator() ?: return
        val link = session.controlLink()
        val screen = device.getPlugin(ScreenControlPlugin::class.java)
        when (np.getString("k")) {
            "ready" -> startFullControl()
            "h2" -> {
                if (link == null) return
                val fin = link.answer(np, rememberedHelper())
                if (fin == null) {
                    screen?.changedHelper = link.helper
                    return
                }
                link.helper?.let { rememberHelper(it) }
                device.sendPacket(fin)
            }
            "on" -> link?.turnOn(np)
            "front" -> if (link != null) screen?.windowsScreen = link.sees(np)
            "off" -> {
                session.setControlLink(null)
                screen?.changedHelper = null
                screen?.windowsScreen = false
                if (link?.isOn == true) screen?.fullControlEnded = true
            }
        }
    }

    /** The person said the computer's new helper is theirs: it is the one remembered from here, and the handshake starts again. */
    fun trustHelper(certificate: ByteArray) {
        rememberHelper(certificate)
        runCatching { startFullControl() }.onFailure { Log.w("DeskLink/Control", "Full control could not start again", it) }
    }

    private fun startFullControl() {
        val link = ControlLink(SslHelper.certificate.encoded, RsaHelper.getPrivateKey(context), SystemClock::elapsedRealtime)
        device.getPlugin(ScreenControlPlugin::class.java)?.let {
            it.changedHelper = null
            it.windowsScreen = false
        }
        if (coordinator()?.setControlLink(link) == true) device.sendPacket(link.hello())
    }

    private fun coordinator() = DeskLinkApplication.getInstance().webRtcCoordinator(device.deviceId)

    // With the pairing's own settings, so unpairing forgets it too.
    private fun rememberedHelper(): ByteArray? =
        TrustedDevices.getDeviceSettings(context, device.deviceId).getString(KEY_CONTROL_HELPER, null)?.let { RelayLinkCrypto.unb64(it) }

    private fun rememberHelper(certificate: ByteArray) =
        TrustedDevices.getDeviceSettings(context, device.deviceId).edit { putString(KEY_CONTROL_HELPER, RelayLinkCrypto.b64(certificate)) }

    override val displayName: String
        get() = context.getString(R.string.pref_plugin_mousepad)

    override fun getUiButtons(): List<PluginUiButton> {
        val mouseAndKeyboardInput = PluginUiButton(
            context.getString(R.string.open_mousepad),
            R.drawable.touchpad_plugin_action_24dp
        ) { parentActivity ->
            val intent = Intent(parentActivity, MousePadActivity::class.java)
            intent.putExtra("deviceId", device.deviceId)
            parentActivity.startActivity(intent)
        }
        return listOf(mouseAndKeyboardInput)
    }

    override val description: String
        get() = context.getString(R.string.pref_plugin_mousepad_desc_nontv)

    /** Replaced by tests; the app sends motion on the next vsync. */
    internal var frameScheduler: (Runnable) -> Unit = ::onNextFrame

    /** A drag produced one packet per touch event; motion now leaves at most
     * once per display frame, and everything else flushes it first. */
    private val motion = PointerMotionCoalescer({ frameScheduler(it) }, { device.sendPacket(it) })

    fun sendMouseDelta(dx: Float, dy: Float) = motion.addDelta(dx.toDouble(), dy.toDouble())

    fun sendMousePosition(x: Int, y: Int) = motion.moveTo(x, y)

    /**
     * Screen-mode taps must carry their absolute position with the click. The
     * packet bridge then selects the reliable input channel, so a click cannot
     * overtake a replaceable pointer-motion packet on the realtime channel.
     */
    fun sendScreenTap(x: Int, y: Int) {
        val np = NetworkPacket(PACKET_TYPE_MOUSEPAD_REQUEST)
        np["x"] = x
        np["y"] = y
        np["singleclick"] = true
        sendPacket(np)
    }

    /** Starts a phone-style drag at the exact position displayed to the user. */
    fun sendScreenHold(x: Int, y: Int) {
        val np = NetworkPacket(PACKET_TYPE_MOUSEPAD_REQUEST)
        np["x"] = x
        np["y"] = y
        np["singlehold"] = true
        sendPacket(np)
    }

    /** A double-click at the tapped position. Without the position it lands
     * wherever the pointer last was, which is not where the user tapped. */
    fun sendScreenDoubleClick(x: Int, y: Int) {
        val np = NetworkPacket(PACKET_TYPE_MOUSEPAD_REQUEST)
        np["x"] = x
        np["y"] = y
        np["doubleclick"] = true
        sendPacket(np)
    }

    fun hasMicPermission(): Boolean {
        return isPermissionGranted(Manifest.permission.RECORD_AUDIO)
    }

    fun sendLeftClick() {
        val np = NetworkPacket(PACKET_TYPE_MOUSEPAD_REQUEST)
        np["singleclick"] = true
        sendPacket(np)
    }

    fun sendDoubleClick() {
        val np = NetworkPacket(PACKET_TYPE_MOUSEPAD_REQUEST)
        np["doubleclick"] = true
        sendPacket(np)
    }

    fun sendMiddleClick() {
        val np = NetworkPacket(PACKET_TYPE_MOUSEPAD_REQUEST)
        np["middleclick"] = true
        sendPacket(np)
    }

    /** Back and Recents of a phone or tablet holder (its `backclick` / `forwardclick` are the Accessibility global actions). */
    fun sendBackClick() {
        val np = NetworkPacket(PACKET_TYPE_MOUSEPAD_REQUEST)
        np["backclick"] = true
        sendPacket(np)
    }

    fun sendForwardClick() {
        val np = NetworkPacket(PACKET_TYPE_MOUSEPAD_REQUEST)
        np["forwardclick"] = true
        sendPacket(np)
    }

    /** With [x],[y] (touch mode) the click carries its own spot: the position packets ride an unordered channel, this one is reliable. */
    fun sendRightClick(x: Int? = null, y: Int? = null) {
        val np = NetworkPacket(PACKET_TYPE_MOUSEPAD_REQUEST)
        np["rightclick"] = true
        if (x != null && y != null) { np["x"] = x; np["y"] = y }
        sendPacket(np)
    }

    fun sendSingleHold() {
        val np = NetworkPacket(PACKET_TYPE_MOUSEPAD_REQUEST)
        np["singlehold"] = true
        sendPacket(np)
    }

    fun sendSingleRelease(x: Int? = null, y: Int? = null) {
        val np = NetworkPacket(PACKET_TYPE_MOUSEPAD_REQUEST)
        np["singlerelease"] = true
        if (x != null && y != null) { np["x"] = x; np["y"] = y }
        sendPacket(np)
    }

    fun sendScroll(dx: Double, dy: Double, x: Int? = null, y: Int? = null) {
        val np = NetworkPacket(PACKET_TYPE_MOUSEPAD_REQUEST)
        np["scroll"] = true
        np["dx"] = dx
        np["dy"] = dy
        if (x != null && y != null) { np["x"] = x; np["y"] = y }
        sendPacket(np)
    }

    /** Long text goes in packets of at most [TEXT_CHUNK_CHARS] (the desk refuses a key packet over 1 KiB), never cut inside a surrogate pair. */
    fun sendText(content: String) {
        for (chunk in chunks(content)) {
            val np = NetworkPacket(PACKET_TYPE_MOUSEPAD_REQUEST)
            np["key"] = chunk
            sendPacket(np)
        }
    }

    /** Any non-motion packet: pending pointer motion goes out ahead of it. */
    fun sendPacket(np: NetworkPacket) = motion.sendAfterMotion(np)

    private fun onNextFrame(task: Runnable) {
        val post = Runnable { Choreographer.getInstance().postFrameCallback { task.run() } }
        if (Looper.myLooper() == Looper.getMainLooper()) post.run() else Handler(Looper.getMainLooper()).post(post)
    }

    override val supportedPacketTypes = arrayOf(DeskLinkProtocol.PACKET_TYPE_CONTROL)
    override val outgoingPacketTypes = arrayOf(PACKET_TYPE_MOUSEPAD_REQUEST, DeskLinkProtocol.PACKET_TYPE_CONTROL)

    companion object {
        const val PACKET_TYPE_MOUSEPAD_REQUEST: String = DeskLinkProtocol.PACKET_TYPE_MOUSEPAD_REQUEST

        private const val KEY_CONTROL_HELPER = "controlHelper"

        /** Well inside the desktop's per-packet limit even at four bytes a character. */
        const val TEXT_CHUNK_CHARS = 200

        fun chunks(text: String): List<String> {
            if (text.length <= TEXT_CHUNK_CHARS) return listOf(text)
            val out = ArrayList<String>()
            var start = 0
            while (start < text.length) {
                var end = minOf(start + TEXT_CHUNK_CHARS, text.length)
                if (end < text.length && Character.isHighSurrogate(text[end - 1])) end--
                out += text.substring(start, end)
                start = end
            }
            return out
        }
    }
}
