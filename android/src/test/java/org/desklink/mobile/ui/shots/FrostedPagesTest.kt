/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.Text
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performScrollToIndex
import androidx.compose.ui.unit.dp
import org.desklink.mobile.ui.compose.model.device.DeviceConnection
import org.desklink.mobile.ui.compose.DeskLinkTheme
import org.desklink.mobile.ui.compose.TrackAtmosphere
import org.desklink.mobile.ui.compose.components.FrostedTop
import org.desklink.mobile.ui.compose.shell.AppTab
import org.desklink.mobile.ui.compose.shell.LocalFloatingBarInset
import org.desklink.mobile.ui.compose.shell.TabBadges
import org.desklink.mobile.ui.compose.shell.TabNav
import org.desklink.mobile.ui.compose.shell.TabsShell
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The top and the tab bar are see-through and blurred: a page runs under both, and its first and last rows still clear them. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w412dp-h800dp-xxhdpi")
class FrostedPagesTest {
    @get:Rule val compose = createComposeRule()

    @Test fun aPageRunsUnderBothBarsAndItsEndsClearThem() {
        compose.setContent {
            DeskLinkTheme(androidx.compose.ui.platform.LocalContext.current) {
                TabsShell(TabNav(AppTab.FILES), TabBadges(DeviceConnection.LOCAL), onQuickAction = {}, contentBehindBar = AppTab.entries.toSet()) { tab ->
                    if (tab == AppTab.FILES) FrostedTop(header = { Text("Header", Modifier.height(60.dp)) }) { top ->
                        val state = rememberLazyListState()
                        TrackAtmosphere(state)
                        LazyColumn(Modifier.fillMaxSize().testTag("list"), state, PaddingValues(top = top, bottom = LocalFloatingBarInset.current)) {
                            items(40) { Text("Row $it", Modifier.height(56.dp)) }
                        }
                    }
                }
            }
        }
        val screen = compose.onNode(SemanticsMatcher.keyNotDefined(SemanticsProperties.TestTag).and(androidx.compose.ui.test.isRoot())).getUnclippedBoundsInRoot()
        val list = compose.onNodeWithTag("list").getUnclippedBoundsInRoot()
        assertEquals("under the clock", 0f, list.top.value, 0.5f)
        assertEquals("under the tab bar", screen.bottom.value, list.bottom.value, 0.5f)
        val header = compose.onNodeWithText("Header").getUnclippedBoundsInRoot()
        assertTrue(compose.onNodeWithText("Row 0").getUnclippedBoundsInRoot().top >= header.bottom - 0.5.dp)
        compose.onNodeWithTag("list").performScrollToIndex(39)
        val bar = compose.onNodeWithText("Files").getUnclippedBoundsInRoot()
        assertTrue("the last row can be read", compose.onNodeWithText("Row 39").getUnclippedBoundsInRoot().bottom <= bar.top)
    }
}
