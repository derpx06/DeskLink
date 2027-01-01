/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.screen

import android.content.Context
import android.content.SharedPreferences
import io.mockk.every
import io.mockk.mockk
import io.mockk.verify
import org.desklink.mobile.Device
import org.desklink.mobile.NetworkPacket
import org.junit.After
import org.junit.Test

/** The phone's capture serves one desk; another desk's plugin going away must not end it (MediaProjection consent is single use). */
class ScreenCaptureOwnerTest {
    private val context = mockk<Context>(relaxed = true) {
        every { getSharedPreferences(any(), any()) } returns mockk<SharedPreferences>(relaxed = true)
        every { getString(any()) } returns "Screen control"
        every { stopService(any()) } returns true
    }

    private fun plugin(id: String, on: Boolean = true) = ScreenControlPlugin().also { p ->
        p.setContext(context, mockk<Device>(relaxed = true) { every { deviceId } returns id; every { isPluginEnabled(any()) } returns on })
        p.onCreate()
    }

    @After fun clear() { PhoneScreenCaptureService.sharingDeviceId = null }

    @Test fun anotherDeskGoingAwayLeavesTheShareRunning() {
        PhoneScreenCaptureService.sharingDeviceId = "desk-a"
        val b = plugin("desk-b")
        b.onCapturePeerClosed()
        b.stopScreen()
        b.onPacketReceived(NetworkPacket(ScreenControlPlugin.PACKET_TYPE_SCREEN_STOP))
        b.onDestroy()
        verify(exactly = 0) { context.stopService(any()) }
    }

    /** Wi-Fi went: plugins are unloaded while the closing connection is still about to keep the capture (slower with the sound on). */
    @Test fun theSharingDeskOutOfReachLeavesItToTheConnection() {
        PhoneScreenCaptureService.sharingDeviceId = "desk-a"
        plugin("desk-a").onDestroy()
        verify(exactly = 0) { context.stopService(any()) }
    }

    @Test fun turningTheFeatureOffStopsIt() {
        PhoneScreenCaptureService.sharingDeviceId = "desk-a"
        plugin("desk-a", on = false).onDestroy()
        verify(exactly = 1) { context.stopService(any()) }
    }
}
