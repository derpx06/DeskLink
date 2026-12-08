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

    @Test
    fun longTextGoesInPacketsOfAtMost200CharsNeverCuttingASurrogatePair() {
        val text = "a".repeat(199) + "\uD83D\uDE00" + "b".repeat(450)
        val parts = MousePadPlugin.chunks(text)
        org.junit.Assert.assertEquals(text, parts.joinToString(""))
        org.junit.Assert.assertTrue(parts.all { it.length <= MousePadPlugin.TEXT_CHUNK_CHARS })
        org.junit.Assert.assertTrue(parts.none { Character.isHighSurrogate(it.last()) })
        org.junit.Assert.assertEquals(listOf("hi"), MousePadPlugin.chunks("hi"))
    }
}
