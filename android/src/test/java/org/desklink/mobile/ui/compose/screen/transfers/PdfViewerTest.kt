/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.screen.transfers

import android.graphics.Bitmap
import android.graphics.Canvas
import android.net.Uri
import androidx.activity.ComponentActivity
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.performClick
import androidx.compose.ui.unit.dp
import org.desklink.mobile.ui.compose.DeskLinkFixedTheme
import org.desklink.mobile.ui.compose.components.bg2
import org.desklink.mobile.ui.compose.tokens
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.File
import java.io.FileOutputStream

/** Page-jump parsing and clamping, and the PDF pane / viewer shots (`-Ddesklink.shots=<dir>`, `pdf-*.png`). */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w1280dp-h800dp-xhdpi")
class PdfViewerTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()

    @Test fun parseAcceptsOnlyWholePagesInRange() {
        assertEquals(0, PageJump.parse("1", 12))
        assertEquals(11, PageJump.parse(" 12 ", 12))
        assertNull(PageJump.parse("0", 12))
        assertNull(PageJump.parse("13", 12))
        assertNull(PageJump.parse("-1", 12))
        assertNull(PageJump.parse("", 12))
        assertNull(PageJump.parse("2.5", 12))
        assertNull(PageJump.parse("99999999999999", 12))
    }

    @Test fun stepStaysInsideTheDocument() {
        assertEquals(0, PageJump.step(1, -1, 5))
        assertEquals(4, PageJump.step(5, 1, 5))
        assertEquals(2, PageJump.step(2, 1, 5))
    }

    /** A fake document: white pages with a grey bar, 12 of them. */
    private fun pdf(pages: Int): Uri {
        pdfOpenerForTest = {
            object : PdfSource {
                override val pageCount = pages
                override val firstRatio = 0.7071f
                override suspend fun page(index: Int, widthPx: Int): Bitmap {
                    val h = (widthPx / 0.7071f).toInt()
                    return Bitmap.createBitmap(widthPx, h, Bitmap.Config.ARGB_8888).also {
                        val c = Canvas(it)
                        c.drawColor(android.graphics.Color.WHITE)
                        val p = android.graphics.Paint().apply { color = android.graphics.Color.DKGRAY; textSize = widthPx / 10f }
                        c.drawText("Page ${index + 1}", widthPx / 8f, h / 6f, p)
                    }
                }
                override fun close() = Unit
            }
        }
        return Uri.parse("file:///fake.pdf")
    }

    @org.junit.After fun reset() { pdfOpenerForTest = null }

    private fun snap(name: String, dark: Boolean) {
        val view = compose.activity.window.decorView
        val bmp = Bitmap.createBitmap(view.width.coerceAtLeast(1), view.height.coerceAtLeast(1), Bitmap.Config.ARGB_8888)
        view.draw(Canvas(bmp))
        val dir = File(System.getProperty("desklink.shots") ?: (System.getProperty("user.home") + "/.cache/android-ui/shots")).also { it.mkdirs() }
        FileOutputStream(File(dir, "pdf-$name-${if (dark) "dark" else "light"}.png")).use { bmp.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    private fun show(dark: Boolean, fullscreen: Boolean) {
        val uri = pdf(12)
        compose.setContent {
            DeskLinkFixedTheme(compose.activity, dark) {
                Box(Modifier.fillMaxSize().background(tokens.bg).padding(if (fullscreen) 0.dp else 40.dp)) {
                    if (fullscreen) {
                        Box(Modifier.fillMaxSize().background(org.desklink.mobile.ui.compose.DeskLinkFixed.termBg)) {
                            PdfPagesView(uri, "doc.pdf", onFailed = {}, onMaximizeOrClose = {}, fullscreen = true)
                        }
                    } else {
                        Box(Modifier.fillMaxSize().clip(RoundedCornerShape(16.dp)).background(tokens.bg2)) {
                            PdfPagesView(uri, "doc.pdf", onFailed = {}, onMaximizeOrClose = {})
                        }
                    }
                }
            }
        }
        compose.waitForIdle()
    }

    private fun paneShots(dark: Boolean) {
        show(dark, fullscreen = false)
        snap("pane-maximize", dark)
        compose.onNodeWithContentDescription("Go to page").performClick()
        compose.waitForIdle()
        snap("pane-jump", dark)
    }

    @Test fun paneLight() = paneShots(false)
    @Test fun paneDark() = paneShots(true)

    @Test fun fullscreenShots() {
        show(true, fullscreen = true)
        compose.onNodeWithContentDescription("Go to page").performClick()
        compose.waitForIdle()
        snap("fullscreen-jump", true)
    }
}
