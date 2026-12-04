/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import android.net.Uri
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.performClick
import org.desklink.mobile.plugins.folders.BucketCommands
import org.desklink.mobile.plugins.folders.BucketEngine
import org.desklink.mobile.plugins.folders.BucketItem
import org.desklink.mobile.plugins.folders.BucketUi
import org.desklink.mobile.plugins.folders.BucketView
import org.desklink.mobile.plugins.folders.Phase
import org.desklink.mobile.plugins.share.TransferRecord
import org.desklink.mobile.ui.compose.screen.tabs.FilesTab
import org.desklink.mobile.ui.compose.screen.transfers.TransferActions
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * Card collections keep a bounded card width and put more cards in a row as the window widens (never a few huge cards): the Bucket
 * tiles and the Files grid (wide window, preview closed). mdpi, so px == dp.
 */
abstract class CardGridWidth : ShotTest() {
    @After fun clear() = BucketEngine.setViewsForTest(emptyMap())

    private fun desc(n: SemanticsNode) = n.config.getOrNull(SemanticsProperties.ContentDescription)?.joinToString(" ").orEmpty()

    /** The merged-tree nodes whose description starts with [prefix], as (left, top, width) in dp. */
    private fun cards(prefix: String): List<Triple<Float, Float, Float>> {
        val out = mutableListOf<Triple<Float, Float, Float>>()
        fun walk(n: SemanticsNode) {
            if (desc(n).startsWith(prefix) && n.boundsInRoot.width > 0f) out += Triple(n.boundsInRoot.left, n.boundsInRoot.top, n.boundsInRoot.width)
            n.children.forEach(::walk)
        }
        compose.onAllNodes(androidx.compose.ui.test.isRoot()).fetchSemanticsNodes().forEach(::walk)
        return out
    }

    private fun perFirstRow(c: List<Triple<Float, Float, Float>>) = c.count { it.second == c.minOf { x -> x.second } }

    private val commands = object : BucketCommands {
        override fun syncNow(deviceId: String) {}
        override fun setPaused(deviceId: String, paused: Boolean) {}
        override fun turnOff(deviceId: String) {}
        override fun resolve(deviceId: String, path: String, how: BucketEngine.Resolve) {}
    }

    @Test fun bucketTiles() {
        fun item(i: Int) = BucketItem("tile-$i.pdf", 1_000_000L * i, 1_000L * i, null, BucketItem.State.SYNCED, null, path = "tile-$i.pdf", dir = false)
        BucketEngine.setViewsForTest(mapOf("d1" to BucketView("d1", "tree", Phase.UP_TO_DATE, (1..5).map(::item), emptyList(), System.currentTimeMillis() - 180_000, 15_000_000, false, false, null, null, false)))
        shoot("cards-bucket") { BucketUi(compose.activity, isConnected = { true }, commands = commands).Screen("d1", onBack = {}) }
        val c = cards("tile-")
        assertEquals(5, c.size)
        println("$form bucket: ${perFirstRow(c)} per row, widths ${c.map { it.third }.distinct()}")
        assertEquals(expectBucket, perFirstRow(c))
        assertTrue("a bucket tile is at most 200 dp wide: ${c.map { it.third }}", c.all { it.third <= 200f })
    }

    @Test fun filesGrid() {
        BucketEngine.setViewsForTest(emptyMap())
        fun rec(i: Int): TransferRecord {
            val f = java.io.File(compose.activity.cacheDir, "card-$i.txt").also { it.writeBytes(ByteArray(4)) }
            return TransferRecord("id$i", "d1", "manas-82xf", "card-$i.txt", 4, false, System.currentTimeMillis() - 60_000L * i, Uri.fromFile(f).toString(), null)
        }
        shoot("cards-files") {
            FilesTab(BucketUi(compose.activity, isConnected = { true }), "d1", "manas-82xf", null, (1..12).map(::rec), 0, TransferActions({}, {}, {}, {}, {}, {}, {}))
        }
        if (expectFiles == null) return // a phone has no grid: rows
        compose.onNodeWithContentDescription("Close preview").performClick()
        compose.waitForIdle()
        val c = cards("card-")
        assertTrue("a lazy grid shows at least two rows: ${c.size}", c.size >= 6)
        println("$form files: ${perFirstRow(c)} per row, tops ${c.map { it.second }}, widths ${c.map { it.third }.distinct()}")
        assertEquals(expectFiles, perFirstRow(c))
        assertTrue("a file card is at most 220 dp wide: ${c.map { it.third }}", c.all { it.third <= 220f })
    }

    abstract val expectBucket: Int
    abstract val expectFiles: Int?
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h800dp-mdpi")
class CardGridPhoneTest : CardGridWidth() { override val form = "cw360"; override val expectBucket = 2; override val expectFiles: Int? = null }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w840dp-h1280dp-mdpi")
class CardGridTabletPortTest : CardGridWidth() { override val form = "cw840"; override val expectBucket = 4; override val expectFiles: Int? = 3 }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w1280dp-h800dp-mdpi")
class CardGridTabletLandTest : CardGridWidth() { override val form = "cw1280"; override val expectBucket = 5; override val expectFiles: Int? = 5 }
