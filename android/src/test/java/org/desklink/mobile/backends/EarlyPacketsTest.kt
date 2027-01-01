/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.backends

import androidx.test.core.app.ApplicationProvider
import io.mockk.mockk
import java.io.File
import org.desklink.mobile.Device
import org.desklink.mobile.DeviceInfo
import org.desklink.mobile.NetworkPacket
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/** A link reads before its device listens: what comes in between (the desk's offer) is held, not lost. */
@RunWith(RobolectricTestRunner::class)
class EarlyPacketsTest {
    private val link = object : BaseLink(ApplicationProvider.getApplicationContext(), mockk<BaseLinkProvider>(relaxed = true)) {
        override fun getName() = "TestLink"
        override fun getDeviceInfo(): DeviceInfo = mockk(relaxed = true)
        override fun sendPacket(np: NetworkPacket, callback: Device.SendPacketStatusCallback, sendPayloadFromSameThread: Boolean) = true
    }
    private val got = mutableListOf<String>()
    private val receiver = BaseLink.PacketReceiver { got += it.type }

    @Test
    fun `packets before the first receiver arrive in order, before later ones`() {
        link.packetReceived(NetworkPacket("a"))
        link.packetReceived(NetworkPacket("b"))
        link.addPacketReceiver(receiver)
        link.packetReceived(NetworkPacket("c"))
        assertEquals(listOf("a", "b", "c"), got)
    }

    @Test
    fun `nothing is held once a receiver has been there`() {
        link.addPacketReceiver(receiver)
        link.removePacketReceiver(receiver)
        link.packetReceived(NetworkPacket("lost"))
        link.addPacketReceiver(receiver)
        assertEquals(emptyList<String>(), got)
    }

    @Test
    fun `what is held is bounded by count and by size`() {
        repeat(BaseLink.MAX_EARLY_PACKETS + 5) { link.packetReceived(NetworkPacket("p$it")) }
        link.addPacketReceiver(receiver)
        assertEquals(List(BaseLink.MAX_EARLY_PACKETS) { "p$it" }, got)
    }

    @Test
    fun `an oversized early packet is dropped`() {
        link.packetReceived(NetworkPacket("big").apply { this["text"] = "x".repeat(BaseLink.MAX_EARLY_BYTES) })
        link.packetReceived(NetworkPacket("small"))
        link.addPacketReceiver(receiver)
        assertEquals(listOf("small"), got)
    }

    /** Needs a whole session to run: pinned by source. */
    @Test
    fun `an early offer waits for the new coordinator, and a registered link says so to the desk`() {
        val app = File("src/main/java/org/desklink/mobile/DeskLinkApplication.kt").readText()
        val lost = app.substringAfter("if (disconnectedCurrentSession) {").substringBefore("ended?.close()")
        assertTrue(lost.contains("device?.setControlPacketHandler(null)"))
        val register = app.substringAfter("private fun registerBootstrapSessionLocked(").substringBefore("\n    }\n")
        assertTrue(register.trimEnd().endsWith("device.sendDozeState()"))
    }
}
