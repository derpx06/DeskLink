package org.desklink.mobile.plugins.mousepad

import android.content.Context
import android.content.SharedPreferences
import io.mockk.every
import io.mockk.mockk
import io.mockk.verify
import org.desklink.mobile.Device
import org.junit.Test

class MousePadPluginTest {
    @Test
    fun sendMousePositionSendsAbsoluteCoordinates() {
        val plugin = MousePadPlugin()
        val context = mockk<Context> {
            every { getSharedPreferences(any(), any()) } returns mockk<SharedPreferences>()
        }
        val device = mockk<Device> {
            every { deviceId } returns "device-id"
            every { sendPacket(any()) } returns Unit
        }

        plugin.setContext(context, device)
        val frames = ArrayList<Runnable>()
        plugin.frameScheduler = { frames += it }
        plugin.sendMousePosition(10, 10)
        plugin.sendMousePosition(320, 180)
        // The first move of the burst goes at once; the second waits for the frame (I9).
        verify(exactly = 1) { device.sendPacket(any()) }
        frames.forEach(Runnable::run)

        verify(exactly = 1) {
            device.sendPacket(match { packet ->
                packet.type == MousePadPlugin.PACKET_TYPE_MOUSEPAD_REQUEST &&
                    packet.getInt("x") == 320 &&
                    packet.getInt("y") == 180
            })
        }
    }

    /** The viewer's Back / Home / Recents for a phone or tablet holder: the holder's Accessibility global actions (MouseReceiverPlugin). */
    @Test
    fun theNavigationRowSendsBackHomeAndRecents() {
        val plugin = MousePadPlugin()
        val context = mockk<Context> { every { getSharedPreferences(any(), any()) } returns mockk<SharedPreferences>() }
        val sent = ArrayList<org.desklink.mobile.NetworkPacket>()
        val device = mockk<Device> {
            every { deviceId } returns "device-id"
            every { sendPacket(capture(sent)) } returns Unit
        }
        plugin.setContext(context, device)
        plugin.sendBackClick()
        plugin.sendMiddleClick()
        plugin.sendForwardClick()
        org.junit.Assert.assertEquals(listOf("backclick", "middleclick", "forwardclick"), sent.map { p ->
            listOf("backclick", "middleclick", "forwardclick").single { p.getBoolean(it, false) }
        })
        org.junit.Assert.assertTrue(sent.all { it.type == MousePadPlugin.PACKET_TYPE_MOUSEPAD_REQUEST })
    }

    @Test
    fun longTextGoesInPacketsOfAtMost200CharsNeverCuttingASurrogatePair() {
        val text = "a".repeat(199) + "\uD83D\uDE00" + "b".repeat(450)
        val parts = MousePadPlugin.chunks(text)
        org.junit.Assert.assertEquals(text, parts.joinToString(""))
        org.junit.Assert.assertTrue(parts.all { it.length <= MousePadPlugin.TEXT_CHUNK_CHARS })
        org.junit.Assert.assertTrue(parts.none { Character.isHighSurrogate(it.last()) })
        org.junit.Assert.assertEquals(listOf("hi"), MousePadPlugin.chunks("hi"))
    }

    @Test
    fun aRightClickScrollAndReleaseCanCarryTheirOwnSpot() {
        val sent = ArrayList<org.desklink.mobile.NetworkPacket>()
        val plugin = MousePadPlugin()
        val context = mockk<Context> { every { getSharedPreferences(any(), any()) } returns mockk<SharedPreferences>() }
        val device = mockk<Device> {
            every { deviceId } returns "d"
            every { sendPacket(capture(sent)) } returns Unit
        }
        plugin.setContext(context, device)
        plugin.sendRightClick(5, 6)
        plugin.sendScroll(1.0, 2.0, 7, 8)
        plugin.sendSingleRelease(9, 10)
        plugin.sendRightClick()
        org.junit.Assert.assertEquals(listOf(5 to 6, 7 to 8, 9 to 10), sent.take(3).map { it.getInt("x") to it.getInt("y") })
        org.junit.Assert.assertFalse(sent[3].has("x"))
    }
}
