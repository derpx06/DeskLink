/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.surfaces

import android.appwidget.AppWidgetManager
import android.os.Bundle
import org.desklink.mobile.ui.surfaces.widgets.widgetBoundsDp
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class WidgetBoundsTest {
    private val options = Bundle().apply {
        putInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH, 110); putInt(AppWidgetManager.OPTION_APPWIDGET_MAX_WIDTH, 250)
        putInt(AppWidgetManager.OPTION_APPWIDGET_MIN_HEIGHT, 110); putInt(AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT, 230)
    }

    @Test fun portraitIsNarrowAndTall() = assertEquals(110 to 230, widgetBoundsDp(options, landscape = false))

    @Test fun landscapeIsWideAndShort() = assertEquals(250 to 110, widgetBoundsDp(options, landscape = true))
}
