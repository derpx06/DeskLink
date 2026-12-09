package org.desklink.mobile.plugins.mousepad

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class DesktopViewTransformTest {
    // A 1000x500 view showing a 1920x1080 desktop: fit 1000/1920, letterboxed
    // top and bottom by (500 - 562.5)/2 < 0 → width-bound? 500/1080 < 1000/1920,
    // so height-bound: fit = 500/1080, picture 888.9 wide, bars 55.6 each side.
    private val w = 1000
    private val h = 500
    private val dw = 1920
    private val dh = 1080

    @Test
    fun anUnzoomedTouchMapsThroughTheLetterbox() {
        val centre = desktopPointFor(500f, 250f, DesktopViewTransform(), w, h, dw, dh)!!
        assertEquals(960f, centre.x, 0.5f)
        assertEquals(540f, centre.y, 0.5f)
        assertNull("the side bars are not the desktop", desktopPointFor(20f, 250f, DesktopViewTransform(), w, h, dw, dh))
        val corner = desktopPointFor(55.6f, 0f, DesktopViewTransform(), w, h, dw, dh)!!
        assertEquals(0f, corner.x, 1f)
        assertEquals(0f, corner.y, 0.01f)
    }

    @Test
    fun zoomKeepsTheFocusStillAndTouchesFollowIt() {
        val zoomed = DesktopViewTransform().zoomedBy(2f, 500f, 250f, w.toFloat(), h.toFloat())
        assertEquals(2f, zoomed.scale)
        // The focus point still shows the same desktop pixel.
        val focus = desktopPointFor(500f, 250f, zoomed, w, h, dw, dh)!!
        assertEquals(960f, focus.x, 0.5f)
        assertEquals(540f, focus.y, 0.5f)
        // 100 view pixels right of it is half as far on the desktop as unzoomed.
        val right = desktopPointFor(600f, 250f, zoomed, w, h, dw, dh)!!
        assertEquals(960f + 100f * 1080f / 500f / 2f, right.x, 0.5f)
    }

    @Test
    fun zoomAndPanAreClampedSoThePictureAlwaysCoversTheView() {
        val t = DesktopViewTransform()
        assertEquals(1f, t.zoomedBy(0.5f, 0f, 0f, 1000f, 500f).scale)
        assertEquals(DesktopViewTransform.MAX_SCALE, t.zoomedBy(100f, 0f, 0f, 1000f, 500f).scale)
        val zoomed = t.zoomedBy(2f, 0f, 0f, 1000f, 500f)
        val farLeft = zoomed.pannedBy(10_000f, 10_000f, 1000f, 500f)
        assertEquals(0f, farLeft.offsetX)
        assertEquals(0f, farLeft.offsetY)
        val farRight = zoomed.pannedBy(-10_000f, -10_000f, 1000f, 500f)
        assertEquals(-1000f, farRight.offsetX)
        assertEquals(-500f, farRight.offsetY)
        assertEquals(zoomed, zoomed.zoomedBy(Float.NaN, 0f, 0f, 1000f, 500f))
    }

    @Test
    fun fillingCoversTheWholeViewLikeYouTubesZoomToFill() {
        // A 1920x1080 desktop on a 2400x1080 landscape phone: fit leaves
        // 240 px bars each side; fill scales 1.25 and crops top and bottom.
        val fill = DesktopViewTransform.filling(2400, 1080, 1920, 1080)
        assertEquals(1.25f, fill.scale, 0.001f)
        assertEquals(-300f, fill.offsetX, 0.5f)
        assertEquals(-135f, fill.offsetY, 0.5f)
        // Every corner of the view is now desktop, not a bar.
        assertEquals(0f, desktopPointFor(0f, 540f, fill, 2400, 1080, 1920, 1080)!!.x, 0.5f)
        assertEquals(1919f, desktopPointFor(2399.9f, 540f, fill, 2400, 1080, 1920, 1080)!!.x, 0.5f)
        // The view centre is still the desktop centre.
        val centre = desktopPointFor(1200f, 540f, fill, 2400, 1080, 1920, 1080)!!
        assertEquals(960f, centre.x, 0.5f)
        assertEquals(540f, centre.y, 0.5f)
        assertEquals(DesktopViewTransform(), DesktopViewTransform.filling(1920, 1080, 1920, 1080))
    }

    @Test
    fun scrollDistanceScalesWithZoom() {
        val one = desktopPixelsPerViewPixel(DesktopViewTransform(), w, h, dw, dh)
        assertEquals(1080f / 500f, one, 0.001f)
        val two = desktopPixelsPerViewPixel(DesktopViewTransform(scale = 2f), w, h, dw, dh)
        assertEquals(one / 2f, two, 0.001f)
    }

    /**
     * Rotate: a portrait phone (1080x2400) turned a quarter on a landscape tablet view (2000x1000). A touch reaches the picture
     * through the inverse turn, then the letterbox: the view's top right is the phone's top left, its centre the phone's centre.
     */
    @Test
    fun aTouchMapsThroughTheQuarterTurnAndTheLetterbox() {
        val (w, h) = turnedSize(1, 2000, 1000)
        org.junit.Assert.assertEquals(1000 to 2000, w to h)
        fun phone(x: Float, y: Float, turns: Int): ScreenPointF? {
            val (tw, th) = turnedSize(turns, 2000, 1000)
            val (cx, cy) = outerToTurned(x, y, turns, 2000f, 1000f)
            return desktopPointFor(cx, cy, DesktopViewTransform(), tw, th, 1080, 2400)
        }
        val topLeft = phone(1999f, 51f, 1)!!
        org.junit.Assert.assertTrue("$topLeft", topLeft.x < 3f && topLeft.y < 3f)
        val centre = phone(1000f, 500f, 1)!!
        org.junit.Assert.assertEquals(540f, centre.x, 1f)
        org.junit.Assert.assertEquals(1200f, centre.y, 1f)
        // Half a turn: the view's bottom right is the phone's top left (portrait in a portrait-turned view, no turn of size).
        val upside = outerToTurned(1999f, 999f, 2, 2000f, 1000f)
        org.junit.Assert.assertEquals(1f, upside.first, 0.01f)
        org.junit.Assert.assertEquals(1f, upside.second, 0.01f)
        // Three quarters: the view's bottom left is the content's top left; a full turn is none.
        val three = outerToTurned(0f, 1000f, 3, 2000f, 1000f)
        org.junit.Assert.assertEquals(0f, three.first, 0.01f)
        org.junit.Assert.assertEquals(0f, three.second, 0.01f)
        org.junit.Assert.assertEquals(quarterTurn(0, 2000f, 1000f), quarterTurn(4, 2000f, 1000f))
        // The bar beside the turned picture is not the phone.
        org.junit.Assert.assertNull(phone(100f, 500f, 0))
    }
}
