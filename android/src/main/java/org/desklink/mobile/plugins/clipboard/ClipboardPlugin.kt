/*
 * SPDX-FileCopyrightText: 2014 Albert Vaca Cintora <albertvaka@gmail.com>
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
*/
package org.desklink.mobile.plugins.clipboard

import android.content.Context
import android.os.Build
import android.util.Log
import androidx.annotation.VisibleForTesting
import org.desklink.mobile.Device
import org.desklink.mobile.NetworkPacket
import org.desklink.mobile.plugins.Plugin
import org.desklink.mobile.plugins.PluginFactory.LoadablePlugin
import org.desklink.mobile.plugins.clipboard.ClipboardListener.ClipboardObserver
import org.desklink.mobile.R
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol

@LoadablePlugin
class ClipboardPlugin : Plugin() {
    private val maxClipboardBytes = 1024 * 1024

    /** Off until the person says yes on the first-run question (an existing pairing keeps what it had). */
    override val isEnabledByDefault: Boolean = false
    override val displayName: String
        get() = context.resources.getString(R.string.pref_plugin_clipboard)

    override val description: String
        get() = context.resources.getString(R.string.pref_plugin_clipboard_desc)

    override fun onPacketReceived(np: NetworkPacket): Boolean {
        val content = np.getString("content")
        if (content.toByteArray(Charsets.UTF_8).size > maxClipboardBytes) {
            return false
        }
        when (np.type) {
            (PACKET_TYPE_CLIPBOARD) -> {
                // A packet with no text (or an empty one) is not a copy: it must not blank the person's clipboard.
                if ("content" !in np || content.isEmpty()) return false
                if (olderThanOurs(np.getLong("copiedAgoMs", 0L), ClipboardListener.instance(context).ownCopyAt(), System.currentTimeMillis())) {
                    Log.i(TAG, "clipboard: the computer's copy is older than this phone's, left alone")
                    return true
                }
                ClipboardListener.instance(context).setText(content)
                return true
            }
            (PACKET_TYPE_CLIPBOARD_CONNECT) -> {
                val packetTime = np.getLong("timestamp")
                // If the packetTime is 0, it means the timestamp is unknown (so do nothing).
                if (packetTime == 0L || packetTime < maxOf(ClipboardListener.instance(context).updateTimestamp, ClipboardListener.instance(context).copiedAt)) {
                    return false
                }
                if ("content" in np && content.isNotEmpty()) { // a newer copy, never a blank
                    ClipboardListener.instance(context).setText(content)
                }
                return true
            }
            else -> throw UnsupportedOperationException("Unknown packet type: " + np.type)
        }
    }

    private val observer: ClipboardObserver = object : ClipboardObserver {
        override fun clipboardChanged(content: String, copiedAt: Long) {
            return this@ClipboardPlugin.propagateClipboard(content, copiedAt)
        }

        override fun clipboardImage(png: ByteArray, copiedAt: Long) {
            val name = device.name
            device.sendPacket(ClipboardImages.packet(png, copiedAt), object : Device.SendPacketStatusCallback() {
                override fun onSuccess() {
                    Log.i(TAG, "clipboard: image sent to $name")
                    ClipboardStatus.sent(context, device.deviceId)
                }
                override fun onFailure(e: Throwable) { Log.w(TAG, "clipboard: image not sent to $name (${e.javaClass.simpleName})") }
            })
        }
    }

    @VisibleForTesting
    fun propagateClipboard(content: String, copiedAt: Long = System.currentTimeMillis()) {
        if (!fitsWire(content)) {
            Log.w(TAG, "clipboard: ${content.length} chars is too large for one message, not sent")
            return
        }
        val np = plainPacket(content, copiedAt, floor = ClipboardListener.instance(context).lastCopiedAtSent)
        val name = device.name
        device.sendPacket(np, object : Device.SendPacketStatusCallback() {
            override fun onSuccess() {
                Log.i(TAG, "clipboard: sent to $name")
                ClipboardStatus.sent(context, device.deviceId)
            }
            override fun onFailure(e: Throwable) { Log.w(TAG, "clipboard: not sent to $name (${e.javaClass.simpleName})") }
        })
    }

    /** Text selected in another app ("Send to computer"): sent as a clipboard packet, stamped like a manual send. False when too large. */
    fun sendSelected(text: String): Boolean {
        if (text.length > SendSelected.MAX_CHARS || !fitsWire(text)) return false
        propagateClipboard(text, ClipboardListener.instance(context).nextCopyTime())
        return true
    }

    val computerName: String get() = device.name

    /** Features are flowing to this desk now: an explicit send with no link would only queue and say "sent" (CLIPBOARD-4). */
    fun linkUp(): Boolean = device.hasActiveWebRtcFeatureTransport

    /** The desk says its clipboard sharing is off: it ignores a copy, so an explicit send must say so instead of "sent". */
    fun deskIgnoresClipboard(): Boolean = ignores(device.getPlugin(org.desklink.mobile.plugins.desksettings.DeskSettingsPlugin::class.java)?.settings)

    /** "Send clipboard to <desk>" (Home, the widget): whatever is on the clipboard, text or image, sent now, to this computer only. */
    fun sendNow(): Boolean = ClipboardListener.instance(context).sync(force = true, only = observer)

    private fun sendConnectPacket() {
        if (ClipboardListener.instance(context).fromPeer) return // another computer's copy is not this phone's to pass on
        if (ClipboardListener.instance(context).currentSensitive) return // a password goes only where it was sent by hand
        val content = ClipboardListener.instance(context).currentContent?.takeIf(::fitsWire) ?: return // Send clipboard only if it had been initialized
        val np = NetworkPacket(PACKET_TYPE_CLIPBOARD_CONNECT)
        val timestamp = ClipboardListener.instance(context).updateTimestamp
        np["timestamp"] = timestamp
        np["copiedAt"] = timestamp.coerceIn(0L, System.currentTimeMillis()) // the same moment, under the name the plain packet uses
        np["content"] = content
        device.sendPacket(np)
    }


    override fun onCreate(): Boolean {
        ClipboardListener.instance(context).registerObserver(observer)
        sendConnectPacket()
        return true
    }

    /** Every feature-ready, not only when the plugin loads (contract S2). */
    override fun onFeatureReady() = sendConnectPacket()

    override fun onDestroy() {
        ClipboardListener.instance(context).removeObserver(observer)
    }

    override val supportedPacketTypes: Array<String> = arrayOf(PACKET_TYPE_CLIPBOARD, PACKET_TYPE_CLIPBOARD_CONNECT)

    override val outgoingPacketTypes: Array<String> = arrayOf(PACKET_TYPE_CLIPBOARD, PACKET_TYPE_CLIPBOARD_CONNECT)

    companion object {
        /** Clipboard text shared with the desk, as escaped JSON: one packet must cross the data channel (wire size fix). */
        const val MAX_SHARED_TEXT_BYTES = org.desklink.mobile.webrtc.WebRtcEnvelope.FEATURE_PACKET_BUDGET - 2 * 1024

        /** The plain `desklink.clipboard` packet: [content] and when it was copied (W11), never later than now. */
        fun plainPacket(content: String, copiedAt: Long, now: Long = System.currentTimeMillis(), floor: Long = 0L) =
            NetworkPacket(PACKET_TYPE_CLIPBOARD).apply {
                this["content"] = content
                // Never in the future, and never below the newest this process has sent (a clock set back must not reorder copies).
                this["copiedAt"] = copiedAt.coerceIn(0L, now).coerceAtLeast(floor)
            }

        /**
         * Names of the computers that would take a send from the tile, widget, notification button or offer, when **none** of them does
         * (each has clipboard sharing off); null when at least one takes it, or there is none. Those paths send to every computer.
         */
        @JvmStatic
        fun ignoringComputers(): String? = runCatching {
            val plugins = org.desklink.mobile.DeskLinkApplication.getInstance().devices.values.mapNotNull { it.getPlugin(ClipboardPlugin::class.java) }
            plugins.takeIf { it.isNotEmpty() && it.all(ClipboardPlugin::deskIgnoresClipboard) }?.joinToString(", ") { it.computerName }
        }.getOrNull()

        /** Why a send to every computer reaches none of them now (nothing connected, or sharing off here), in words; null when one takes it. */
        @JvmStatic
        fun noTaker(context: Context): String? {
            val paired = org.desklink.mobile.DeskLinkApplication.getInstance().devices.values.filter { it.isPaired }
            val ready = paired.filter { it.hasActiveWebRtcFeatureTransport }
            if (ready.any { it.getPlugin(ClipboardPlugin::class.java) != null }) return null
            val name = ready.ifEmpty { paired }.singleOrNull()?.name ?: context.getString(R.string.guide_your_computer)
            return context.getString(if (ready.isEmpty()) R.string.home_cant_reach else R.string.home_feature_off_for, name)
        }

        /** Copies this close together are taken as they arrive (the desk allows the same). */
        private const val CLOCK_MARGIN_MS = 10_000L

        /** A desk copy made [agoMs] before [now] is older than this phone's own of [ours]. 0 is unknown (an older desk, or "Send clipboard"): never. */
        fun olderThanOurs(agoMs: Long, ours: Long, now: Long): Boolean = agoMs > 0L && now - agoMs + CLOCK_MARGIN_MS < ours

        /** A desk that did not report its settings is given the benefit of the doubt. */
        fun ignores(settings: org.desklink.mobile.plugins.desksettings.DeskSettingsState?): Boolean = settings?.clipboard == false

        /** Too large → not shared (contract "Wire size"). */
        fun fitsWire(content: String) = org.json.JSONObject.quote(content).toByteArray().size <= MAX_SHARED_TEXT_BYTES

        /**
         * Packet containing just clipboard contents, sent when a device updates its clipboard.
         * 
         * 
         * The body should look like so:
         * {
         * "content": "password"
         * }
         */
        private const val PACKET_TYPE_CLIPBOARD = DeskLinkProtocol.PACKET_TYPE_CLIPBOARD

        /**
         * Packet containing clipboard contents and a timestamp that the contents were last updated, sent
         * on first connection
         * 
         * 
         * The timestamp is milliseconds since epoch. It can be 0, which indicates that the clipboard
         * update time is currently unknown.
         * 
         * 
         * The body should look like so:
         * {
         * "timestamp": 542904563213,
         * "content": "password"
         * }
         */
        private const val PACKET_TYPE_CLIPBOARD_CONNECT = DeskLinkProtocol.PACKET_TYPE_CLIPBOARD_CONNECT

        private const val TAG = "DeskLink/Clipboard"

        /** Below Android 10, or with "Automatic sync (advanced)": no tap needed for the phone's copies. */
        fun canSyncAutomatically(context: Context): Boolean =
            Build.VERSION.SDK_INT < Build.VERSION_CODES.Q || ClipboardListener.autoSyncActive(context)

    }
}
