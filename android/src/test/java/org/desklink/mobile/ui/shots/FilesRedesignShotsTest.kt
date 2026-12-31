/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import android.net.Uri
import org.desklink.mobile.plugins.folders.Phase
import org.desklink.mobile.plugins.folders.BucketEngine
import org.desklink.mobile.plugins.folders.BucketItem
import org.desklink.mobile.plugins.folders.BucketUi
import org.desklink.mobile.plugins.folders.BucketView
import org.desklink.mobile.plugins.folders.ProgressSummary
import org.desklink.mobile.plugins.folders.Side
import org.desklink.mobile.plugins.share.SendAgain
import org.desklink.mobile.plugins.share.TransferRecord
import org.desklink.mobile.plugins.share.UnpublishedFiles
import org.desklink.mobile.ui.compose.screen.tabs.FilesTab
import org.desklink.mobile.ui.compose.screen.transfers.LiveState
import org.desklink.mobile.ui.compose.screen.transfers.LiveTransfer
import org.desklink.mobile.ui.compose.screen.transfers.TransferActions
import org.junit.After
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * The Files slice of the redesign: the Files tab (live card, Bucket row with its preview strip, chips, day groups, banners, the
 * empty state) and the Bucket screen (synced, conflict, off). Light and dark at 360 and 412 dp, font 1.0 / 1.3 / 2.0, a tablet and
 * right to left. Review only: every shot is checked for 48 dp targets, names and words cut mid-way.
 */
abstract class FilesRedesignShots : ShotTest() {
    private val desk = "manas-82xf"
    private val noop = TransferActions({}, {}, {}, {}, {}, {}, {})
    private val ui get() = BucketUi(compose.activity, isConnected = { true })

    private fun record(i: Int, name: String, sent: Boolean, minutesAgo: Long, size: Long) =
        TransferRecord("r$i", "d1", desk, name, size, sent, System.currentTimeMillis() - minutesAgo * 60_000, real(name).toString(), null)

    /** A file that exists (a missing one is drawn as "File moved or deleted"). */
    private fun real(name: String): Uri = Uri.fromFile(java.io.File(compose.activity.cacheDir, name).also { it.writeBytes(ByteArray(8)) })

    private val records by lazy { listOf(
        record(1, "Invoice-November.pdf", sent = false, minutesAgo = 4, size = 212_000),
        record(2, "IMG_20261118_1832.jpg", sent = false, minutesAgo = 95, size = 4_100_000),
        record(3, "build-0.3.0.zip", sent = true, minutesAgo = 60 * 26, size = 23_000_000),
        record(4, "notes-export.txt", sent = true, minutesAgo = 60 * 70, size = 8_000),
        record(5, "Screenshot 2026-11-17.png", sent = false, minutesAgo = 60 * 80, size = 1_300_000),
    ) }

    private fun item(name: String, size: Long, ago: Long, state: BucketItem.State = BucketItem.State.SYNCED, from: Side = Side.DESK) =
        BucketItem(name, size, System.currentTimeMillis() - ago * 60_000, from, state, real(name))

    private val items by lazy { listOf(
        item("report-final.docx", 48_000, 30), item("slides-week7.pdf", 2_300_000, 90),
        item("budget.xlsx", 52_000, 300), item("sunset.png", 1_300_000, 600), item("old-notes.txt", 2_000, 2000),
    ) }

    private fun view(phase: Phase = Phase.UP_TO_DATE, items: List<BucketItem> = this.items, summary: ProgressSummary? = null, tree: String? = "content://tree") =
        BucketView("d1", tree, phase, items, emptyList(), System.currentTimeMillis() - 60_000, items.sumOf { it.size }, false, false, null, summary)

    private fun bucket(v: BucketView?) = BucketEngine.setViewsForTest(listOfNotNull(v).associateBy { it.deviceId })

    @After fun clear() = BucketEngine.setViewsForTest(emptyMap())

    private fun tab(live: LiveTransfer? = null, files: List<TransferRecord> = records, banners: Boolean = false, savedIn: String = "", also: List<LiveTransfer> = emptyList()) = @androidx.compose.runtime.Composable {
        FilesTab(
            ui, "d1", desk, live, files, 0, noop, savedIn = savedIn, alsoLive = also.map { it to {} },
            unsaved = if (banners) listOf(UnpublishedFiles.Item("u1", "report.pdf", 1_000_000, null, null, "d1", java.io.File("report.pdf"), storageFull = true)) else emptyList(),
            sendAgain = if (banners) listOf(SendAgain.Item("s1", "d1", "holiday.mov", unreadable = false, at = 0L)) else emptyList(),
        )
    }

    @Test fun list() { bucket(view()); shoot("f2-list", tab()) }
    @Test fun empty() { bucket(null); shoot("f2-empty", tab(files = emptyList())) }
    @Test fun emptyBucketOn() { bucket(view(items = emptyList())); shoot("f2-empty-bucket", tab(files = emptyList())) }
    @Test fun several() {
        bucket(view())
        shoot("f2-several", tab(live = LiveTransfer("holiday-video.mp4", true, 0.65f, "38 MiB/s · fast, over Wi-Fi"), also = listOf(
            LiveTransfer("dataset-2026.zip", false, 0.4f, "Paused. Continues when $desk is back.", LiveState.PAUSED),
            LiveTransfer("holiday.mov", false, null, "Didn't finish. Ask $desk to send it again.", LiveState.FAILED),
        )))
    }
    @Test fun busy() {
        bucket(view(Phase.SYNCING, summary = ProgressSummary(2, 40_000_000, 120_000_000, 90, 3_000_000, false)))
        shoot("f2-busy", tab(live = LiveTransfer("holiday-video.mp4", true, 0.65f, "38 MiB/s · fast, over Wi-Fi"), banners = true, savedIn = "the Downloads folder"))
    }
    @Test fun saving() { bucket(view()); shoot("f2-saving", tab(live = LiveTransfer("holiday-photos.zip", false, null, "Saving…"))) }
    @Test fun bucketOff() { bucket(null); shoot("f2-bucket-off", tab()) }

    @Test fun bucketSynced() { bucket(view()); shoot("b2-synced") { ui.Screen("d1", onBack = {}) } }
    @Test fun bucketConflict() {
        bucket(view(items = items + item("meeting-notes.docx", 51_000, 5, BucketItem.State.CONFLICT)))
        shoot("b2-conflict") { ui.Screen("d1", onBack = {}) }
    }
    @Test fun bucketConflictDialog() = shoot("b2-conflict-dialog") { ui.ConflictCard("meeting-notes.docx", desk) }
    @Test fun bucketOffScreen() { bucket(null); shoot("b2-off") { ui.Screen("d1", onBack = {}) } }
    @Test fun bucketEmpty() { bucket(view(items = emptyList())); shoot("b2-empty") { ui.Screen("d1", onBack = {}) } }
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h1700dp-xxhdpi")
class Phone412FilesShots : FilesRedesignShots() { override val form = "p412" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h1700dp-xhdpi")
class Phone360FilesShots : FilesRedesignShots() { override val form = "p360" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h2300dp-xhdpi")
class Phone360Font13FilesShots : FilesRedesignShots() {
    override val form = "p360-f13"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(1.3f)
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h3400dp-xhdpi")
class Phone360Font20FilesShots : FilesRedesignShots() {
    override val form = "p360-f20"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(2.0f)
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h2200dp-xxhdpi")
class Phone412Font13FilesShots : FilesRedesignShots() {
    override val form = "p412-f13"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(1.3f)
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h3200dp-xxhdpi")
class Phone412Font20FilesShots : FilesRedesignShots() {
    override val form = "p412-f20"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(2.0f)
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w840dp-h1400dp-xhdpi")
class TabletFilesShots : FilesRedesignShots() { override val form = "tablet" }

/** Right to left: the chevron, the overflow menus and the strip swap sides. */
@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h1700dp-xhdpi")
class RtlFilesShots : FilesRedesignShots() {
    override val form = "rtl"
    override val rtl = true
}
