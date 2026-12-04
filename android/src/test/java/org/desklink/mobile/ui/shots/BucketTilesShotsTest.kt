/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import android.net.Uri
import org.desklink.mobile.plugins.folders.BucketCommands
import org.desklink.mobile.plugins.folders.BucketEngine
import org.desklink.mobile.plugins.folders.BucketItem
import org.desklink.mobile.plugins.folders.BucketUi
import org.desklink.mobile.plugins.folders.BucketView
import org.desklink.mobile.plugins.folders.Phase
import org.junit.After
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.File

/** A Bucket screen with a PDF, a picture, a folder, an unavailable file and a file with no copy yet: no tile is ever blank. */
abstract class BucketTilesShots : ShotTest() {
    @After fun clear() = BucketEngine.setViewsForTest(emptyMap())

    private val commands = object : BucketCommands {
        override fun syncNow(deviceId: String) {}
        override fun setPaused(deviceId: String, paused: Boolean) {}
        override fun turnOff(deviceId: String) {}
        override fun resolve(deviceId: String, path: String, how: BucketEngine.Resolve) {}
    }

    @Test fun tiles() {
        val dir = File(System.getProperty("java.io.tmpdir"), "bucket-tiles").apply { mkdirs() }
        val png = File(dir, "photo.png")
        android.graphics.Bitmap.createBitmap(200, 150, android.graphics.Bitmap.Config.ARGB_8888).also { it.eraseColor(0xFF3A7BD5.toInt()) }
            .compress(android.graphics.Bitmap.CompressFormat.PNG, 100, png.outputStream())
        val pdf = File(dir, "872126140-Shamani.pdf").apply { writeBytes("%PDF-1.4\n".toByteArray()) }
        fun item(name: String, uri: Uri?, dirItem: Boolean = false) = BucketItem(name, 1_300_000, 5, null, BucketItem.State.SYNCED, uri, path = name, dir = dirItem)
        val items = listOf(
            item("872126140-Shamani.pdf", Uri.fromFile(pdf)), item("photo.png", Uri.fromFile(png)), item("Reports", null, true),
            item("gone.pdf", Uri.parse("file:///no/such/gone.pdf")), item("pending.pdf", null),
        )
        BucketEngine.setViewsForTest(mapOf("d1" to BucketView("d1", "tree", Phase.UP_TO_DATE, items, emptyList(), System.currentTimeMillis() - 180_000, 1_300_000, false, false, null, null, false)))
        shoot("bucket-tiles") { BucketUi(compose.activity, isConnected = { true }, commands = commands).Screen("d1", onBack = {}) }
    }

    /** Six or more tiles at the top level: the "Recently used" section (the three newest files) shows above "All files". */
    @Test fun recentlyUsed() {
        fun item(i: Int) = BucketItem("file-$i.pdf", 1_000_000L * i, 1_000L * i, null, BucketItem.State.SYNCED, null, path = "file-$i.pdf", dir = false)
        BucketEngine.setViewsForTest(mapOf("d1" to BucketView("d1", "tree", Phase.UP_TO_DATE, (1..7).map(::item), emptyList(), System.currentTimeMillis() - 180_000, 28_000_000, false, false, null, null, false)))
        shoot("bucket-recent") { BucketUi(compose.activity, isConnected = { true }, commands = commands).Screen("d1", onBack = {}) }
    }
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h900dp-xxhdpi")
class BucketTilesPhoneShotsTest : BucketTilesShots() { override val form = "phone" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w800dp-h1280dp-xxhdpi")
class BucketTilesTabletShotsTest : BucketTilesShots() { override val form = "tablet" }
