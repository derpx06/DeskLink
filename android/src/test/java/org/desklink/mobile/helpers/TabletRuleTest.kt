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
}
