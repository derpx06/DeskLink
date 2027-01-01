/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.mprisreceiver

import android.os.Looper
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import io.mockk.every
import io.mockk.mockk
import io.mockk.verify
import org.desklink.mobile.Device
import org.desklink.mobile.NetworkPacket
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Shadows.shadowOf

/** The players are plain maps owned by the main looper: work from another thread is moved onto it (a ConcurrentModificationException crashed the app). */
@RunWith(AndroidJUnit4::class)
class MprisReceiverThreadTest {
    @Test
    fun featureReadyFromAWorkerRunsOnTheMainLooper() {
        val device = mockk<Device>(relaxed = true) { every { deviceId } returns "desk" }
        val plugin = MprisReceiverPlugin()
        plugin.setContext(ApplicationProvider.getApplicationContext(), device)
        shadowOf(Looper.getMainLooper()).pause()
        Thread { plugin.onFeatureReady() }.apply { start(); join() }
        verify(exactly = 0) { device.sendPacket(any()) }
        shadowOf(Looper.getMainLooper()).idle()
        verify(atLeast = 1) { device.sendPacket(any()) }
    }

    /** The desk shows the player it heard from last when none plays: that is the one in use, Android's first. */
    @Test
    fun thePlayerInUseIsSentLast() {
        val sent = mutableListOf<NetworkPacket>()
        val device = mockk<Device>(relaxed = true) {
            every { deviceId } returns "desk"
            every { sendPacket(any()) } answers { sent += firstArg<NetworkPacket>() }
        }
        val plugin = MprisReceiverPlugin()
        plugin.setContext(ApplicationProvider.getApplicationContext(), device)
        fun set(field: String, value: Any) =
            MprisReceiverPlugin::class.java.getDeclaredField(field).apply { isAccessible = true }.set(plugin, value)
        val players = LinkedHashMap<String, MprisReceiverPlayer>()
        for (app in listOf("Spotify", "VLC", "Podcasts")) players[app] = mockk(relaxed = true) { every { name } returns app }
        set("players", players)
        set("playerCbs", HashMap<String, MprisReceiverCallback>())
        plugin.onFeatureReady()
        shadowOf(Looper.getMainLooper()).idle()
        assertEquals(listOf("Podcasts", "VLC", "Spotify"), sent.filter { it.has("player") }.map { it.getString("player") })
    }
}
