package org.desklink.mobile.helpers

import android.content.res.Configuration
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class TabletRuleTest {
    @Test
    fun aPadThatReadsNormalButIs800DpWideIsATablet() {
        assertTrue(DeviceHelper.isTabletBySize(800f, Configuration.SCREENLAYOUT_SIZE_NORMAL))
    }

    @Test
    fun aPhoneIsNot() {
        assertFalse(DeviceHelper.isTabletBySize(424f, Configuration.SCREENLAYOUT_SIZE_NORMAL))
    }

    /** The Xiaomi Pad 7 panel (2136 x 3200 at 427 dpi) is 800 dp whatever window the process started in. */
    @Test
    fun thePanelOfAPadIsATabletInAnyWindow() {
        val panel = DeviceHelper.panelDp(2136, 3200, 427)!!
        assertTrue(DeviceHelper.isTabletBySize(maxOf(380f, panel), Configuration.SCREENLAYOUT_SIZE_NORMAL))
        assertFalse(DeviceHelper.isTabletBySize(maxOf(380f, DeviceHelper.panelDp(1080, 2400, 480)!!), Configuration.SCREENLAYOUT_SIZE_NORMAL))
    }
}
