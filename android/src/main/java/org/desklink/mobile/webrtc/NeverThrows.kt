/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.webrtc

import android.util.Log
import org.webrtc.DataChannel

/**
 * libwebrtc aborts the whole process when a channel callback throws. A message still on its way while the connection closes meets a
 * disposed channel, whose every call throws: it is dropped here, with a line in the log.
 */
internal class NeverThrows(private val inner: DataChannel.Observer) : DataChannel.Observer {
    override fun onBufferedAmountChange(previousAmount: Long) = guarded { inner.onBufferedAmountChange(previousAmount) }
    override fun onStateChange() = guarded { inner.onStateChange() }
    override fun onMessage(buffer: DataChannel.Buffer) = guarded { inner.onMessage(buffer) }

    private inline fun guarded(call: () -> Unit) {
        try { call() } catch (e: Exception) { Log.w("DeskLink/WebRTC", "A data channel callback failed", e) }
    }
}
