/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.webrtc

import io.mockk.every
import io.mockk.mockk
import org.desklink.mobile.transport.TransportError
import org.desklink.mobile.transport.TransportErrorCode
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.objenesis.ObjenesisStd
import org.webrtc.DataChannel
import java.util.concurrent.ConcurrentHashMap

/**
 * A7: a file frame sent on a channel that close() had just disposed threw IllegalStateException, which the sender does
 * not treat as a closed link, so a peer replacement ended the transfer instead of pausing it at its last verified block.
 */
class DisposedChannelTest {
    @Test
    fun `a disposed file channel reads as a closed link`() {
        val transport = ObjenesisStd().newInstance(WebRtcTransport::class.java)
        val disposed = mockk<DataChannel>()
        every { disposed.state() } throws IllegalStateException("DataChannel has been disposed.")
        every { disposed.bufferedAmount() } throws IllegalStateException("DataChannel has been disposed.")
        WebRtcTransport::class.java.getDeclaredField("channels").apply { isAccessible = true }
            .set(transport, ConcurrentHashMap(mapOf(WebRtcChannel.FILE_DATA.label to disposed)))

        val error = runCatching { transport.sendFileFrame(ByteArray(4)) }.exceptionOrNull()
        assertTrue("got $error", error is TransportError)
        assertEquals(TransportErrorCode.CLOSED, (error as TransportError).code)
        assertTrue("the transfer pauses", linkClosed(error))
        assertEquals(0L, transport.fileBufferedAmount())
    }
}
