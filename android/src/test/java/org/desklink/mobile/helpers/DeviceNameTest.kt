/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.helpers

import android.app.Application
import android.os.Build
import android.provider.Settings
import androidx.test.core.app.ApplicationProvider
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/** A new install is called what Android calls this device, so a reinstall keeps its name and replaces its old record. */
@RunWith(RobolectricTestRunner::class)
class DeviceNameTest {
    private val app = ApplicationProvider.getApplicationContext<Application>()

    @Test
    fun theDefaultNameIsAndroidsOwnElseTheModelAndAChosenNameWins() {
        Settings.Global.putString(app.contentResolver, "device_name", "")
        assertEquals(Build.MODEL, DeviceHelper.getDeviceName(app))
        Settings.Global.putString(app.contentResolver, "device_name", "Xiaomi Pad 7")
        assertEquals("Xiaomi Pad 7", DeviceHelper.getDeviceName(app))
        DeviceHelper.setDeviceName(app, "Kitchen tablet")
        assertEquals("Kitchen tablet", DeviceHelper.getDeviceName(app))
    }
}
