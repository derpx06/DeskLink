/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import androidx.activity.ComponentActivity
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.performClick
import org.desklink.mobile.plugins.folders.BucketEngine
import org.desklink.mobile.plugins.folders.BucketUi
import org.desklink.mobile.plugins.share.SendAgain
import org.desklink.mobile.ui.compose.DeskLinkFixedTheme
import org.desklink.mobile.ui.compose.screen.tabs.FilesTab
import org.desklink.mobile.ui.compose.screen.transfers.LiveTransfer
import org.desklink.mobile.ui.compose.screen.transfers.TransferActions
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** At 2.0x text the live card and the notices fold into one line, and open on a tap (Cancel and the notice buttons are one tap further). */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w360dp-h2400dp-xhdpi")
class FilesFoldTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()
    @Before fun big() = RuntimeEnvironment.setFontScale(2.0f)
    @After fun clear() = BucketEngine.setViewsForTest(emptyMap())

    @Test fun busyFoldsToOneLineAndOpensOnATap() {
        var cancelled = 0
        BucketEngine.setViewsForTest(emptyMap())
        compose.setContent {
            DeskLinkFixedTheme(compose.activity, false) {
                FilesTab(
                    BucketUi(compose.activity, isConnected = { true }), "d1", "manas-82xf",
                    LiveTransfer("holiday.mp4", true, 0.5f, "38 MiB/s"), emptyList(), 0, TransferActions({}, {}, { cancelled++ }, {}, {}, {}, {}),
                    sendAgain = listOf(SendAgain.Item("s1", "d1", "holiday.mov", unreadable = false, at = 0L)),
                )
            }
        }
        compose.onNodeWithText("holiday.mp4").assertExists()
        compose.onNodeWithText("50% · 1 file needs you").assertExists()
        compose.onAllNodesWithContentDescription("Cancel holiday.mp4").assertCountEquals(0)
        compose.onAllNodesWithText("Send again").assertCountEquals(0)
        compose.onNodeWithText("50% · 1 file needs you").performClick()
        compose.onAllNodesWithText("Send again").assertCountEquals(1)
        compose.onNodeWithContentDescription("Cancel holiday.mp4").performClick()
        assertEquals(1, cancelled)
    }
}
