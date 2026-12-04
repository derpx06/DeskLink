/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui

import org.desklink.mobile.DeviceType.*
import org.desklink.mobile.ui.compose.screen.home.HomeDerive
import org.desklink.mobile.ui.compose.screen.home.HomeDerive.DeviceGroup
import org.junit.Assert.assertEquals
import org.junit.Test

/** The switcher chip and sheet title name what is paired: Computers only when all are. */
class DeviceGroupWordsTest {
    @Test fun words() {
        assertEquals(DeviceGroup.COMPUTERS, HomeDerive.deviceGroup(listOf(DESKTOP, LAPTOP)))
        assertEquals(DeviceGroup.PHONES, HomeDerive.deviceGroup(listOf(PHONE)))
        assertEquals(DeviceGroup.TABLETS, HomeDerive.deviceGroup(listOf(TABLET, TABLET)))
        assertEquals(DeviceGroup.DEVICES, HomeDerive.deviceGroup(listOf(DESKTOP, PHONE)))
        assertEquals(DeviceGroup.DEVICES, HomeDerive.deviceGroup(listOf(PHONE, TABLET)))
        assertEquals(DeviceGroup.DEVICES, HomeDerive.deviceGroup(listOf(TV)))
        assertEquals(DeviceGroup.DEVICES, HomeDerive.deviceGroup(emptyList()))
    }
}
