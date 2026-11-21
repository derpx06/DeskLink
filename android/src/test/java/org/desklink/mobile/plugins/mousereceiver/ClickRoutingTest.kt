/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.mousereceiver

import android.app.Application
import androidx.test.core.app.ApplicationProvider
import io.mockk.mockk
import org.desklink.mobile.Device
import org.desklink.mobile.NetworkPacket
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf

/** Pins each desk click to its phone meaning: right is a long press, double is two taps, Back/Recents only on their own packets. */
@RunWith(RobolectricTestRunner::class)
class ClickRoutingTest {
    private lateinit var service: MouseReceiverService
    private lateinit var plugin: MouseReceiverPlugin

    @Before
    fun connect() {
        service = Robolectric.buildService(MouseReceiverService::class.java).create().get()
        MouseReceiverService::class.java.getDeclaredMethod("onServiceConnected").apply { isAccessible = true }.invoke(service)
        plugin = MouseReceiverPlugin().also { it.setContext(ApplicationProvider.getApplicationContext<Application>(), mockk<Device>(relaxed = true)) }
    }

    @After
    fun clean() { MouseReceiverService.instance = null }

    private fun send(vararg flags: String, at: Boolean = true) {
        val np = NetworkPacket("desklink.mousepad.request")
        flags.forEach { np.set(it, true) }
        if (at) { np.set("x", 40); np.set("y", 50) }
        plugin.onPacketReceived(np)
    }

    private fun gestures() = shadowOf(service).gesturesDispatched.map { it.description() }

    @Test
    fun rightClickIsALongPressAtThePoint() {
        send("rightclick")
        val g = gestures().single()
        assertEquals(1, g.strokeCount)
        assertEquals(android.view.ViewConfiguration.getLongPressTimeout().toLong(), g.getStroke(0).duration)
    }

    @Test
    fun rightClickWithoutAPointUsesTheCursorNotBack() {
        send("rightclick", at = false)
        assertEquals(1, gestures().size)
    }

    @Test
    fun doubleClickIsTwoTapsSixtyMsApart() {
        send("doubleclick")
        val g = gestures().single()
        assertEquals(2, g.strokeCount)
        assertEquals(61L, g.getStroke(1).startTime)
    }
}
