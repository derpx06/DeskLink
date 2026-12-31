package org.desklink.mobile.plugins.mousepad

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.unit.dp
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class DesktopGesturesTest {
    @get:Rule val compose = createComposeRule()

    private val seen = mutableListOf<String>()
    private val sink = object : DesktopGestureSink {
        override fun tap(at: Offset) { seen += "tap" }
        override fun rightClick(at: Offset) { seen += "right" }
        override fun dragStart(at: Offset, held: Boolean) { seen += "drag" }
        override fun dragMove(to: Offset) {}
        override fun dragEnd(held: Boolean) { seen += "drop" }
        override fun scrollStart(at: Offset) {}
        override fun scroll(by: Offset) {}
        override fun zoom(factor: Float, focus: Offset) {}
        override fun pan(by: Offset) {}
        override fun longPressFeedback() {}
    }

    /** A finger lifted after a drag or a long press ends that gesture: the very next touch counts. */
    @Test
    fun the_touch_after_a_drag_or_a_right_click_is_not_eaten() {
        compose.setContent {
            Box(Modifier.size(300.dp).testTag("pad").pointerInput(Unit) { detectDesktopGestures(sink) })
        }
        val pad = compose.onNodeWithTag("pad")
        pad.performTouchInput { down(center); moveBy(Offset(80f, 0f)); up() }
        pad.performTouchInput { down(center); up() }
        pad.performTouchInput { down(center); advanceEventTime(1_000); up() }
        pad.performTouchInput { down(center); up() }
        compose.waitForIdle()
        assertEquals(listOf("drag", "drop", "tap", "right", "tap"), seen)
    }
}
