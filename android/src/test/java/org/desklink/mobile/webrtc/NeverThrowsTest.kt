/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.webrtc

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.webrtc.DataChannel
import java.io.File
import java.nio.ByteBuffer

/** Two crashes on 23 Dec 2026: a message met a channel already disposed by close(), and the exception aborted the process. */
@RunWith(RobolectricTestRunner::class)
class NeverThrowsTest {
    @Test fun aCallbackOnADisposedChannelIsDroppedNotFatal() {
        var calls = 0
        fun disposed(): Nothing { calls++; throw IllegalStateException("DataChannel has been disposed.") }
        val observer = NeverThrows(object : DataChannel.Observer {
            override fun onBufferedAmountChange(previousAmount: Long) = disposed()
            override fun onStateChange() = disposed()
            override fun onMessage(buffer: DataChannel.Buffer) = disposed()
        })
        observer.onBufferedAmountChange(1)
        observer.onStateChange()
        observer.onMessage(DataChannel.Buffer(ByteBuffer.allocate(1), true))
        assertEquals(3, calls)
    }

    @Test fun everyChannelObserverIsGuardedAndReadsTheLabelOnce() {
        val source = File("src/main/java/org/desklink/mobile/webrtc/WebRtcTransport.kt").readText()
        val install = source.substringAfter("private fun installChannel(").substringBefore("override fun send(")
        assertEquals(1, Regex("""channel\.label\(\)""").findAll(install.lines().filterNot { it.trim().startsWith("//") }.joinToString("\n")).count())
        assertFalse("an unguarded observer", source.contains("registerObserver(object"))
    }
}
