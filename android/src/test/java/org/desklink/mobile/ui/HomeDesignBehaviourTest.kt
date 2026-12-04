/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui

import androidx.activity.ComponentActivity
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import org.desklink.mobile.plugins.share.TransferRecord
import org.desklink.mobile.ui.compose.DeskLinkFixedTheme
import org.desklink.mobile.ui.compose.LocalReducedMotion
import org.desklink.mobile.ui.compose.components.greetingFor
import org.desklink.mobile.ui.compose.model.device.DeviceConnection
import org.desklink.mobile.ui.compose.screen.home.ComputerRow
import org.desklink.mobile.ui.compose.screen.home.HomeActions
import org.desklink.mobile.ui.compose.screen.home.HomeMedia
import org.desklink.mobile.ui.compose.screen.home.HomeState
import org.desklink.mobile.ui.shots.HomePage
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.File

/** The redesigned Home: what shows when (chip, notes order), the greeting by hour, and no stray literals in the files it is made of. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w412dp-h2400dp-xxhdpi")
class HomeDesignBehaviourTest {
    @get:Rule
    val compose = createAndroidComposeRule<ComponentActivity>()

    private val noop = HomeActions({}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {})
    private val computers = listOf(ComputerRow("d1", "arch-desk", DeviceConnection.LOCAL))
    private val playing = HomeMedia(
        player = "Chrome", players = listOf("Chrome"), title = "Chatbot Reply", artist = "Better Stack", playing = true, pending = false,
        canPlayPause = true, canNext = true, canPrevious = true, canSeek = true, lengthMs = 200_000, positionMs = 60_000, positionAt = 0, reportedPlaying = false,
        volume = 60, art = null, desk = "arch-desk", subtitleFallback = "On arch-desk",
    )
    private fun state(c: DeviceConnection = DeviceConnection.LOCAL, block: HomeState.() -> HomeState = { this }) =
        HomeState("d1", "arch-desk", c, computers, rttMs = 12).block()

    private fun show(reduced: Boolean = false, content: @Composable () -> Unit) {
        compose.setContent { DeskLinkFixedTheme(compose.activity, false) { CompositionLocalProvider(LocalReducedMotion provides reduced) { content() } } }
        compose.waitForIdle()
    }

    @Test fun theChipShowsWhileSomethingPlays() {
        show { HomePage(state { copy(media = playing) }, noop) }
        assertEquals(1, compose.onAllNodes(androidx.compose.ui.test.hasText("Chatbot Reply", substring = true), useUnmergedTree = true).fetchSemanticsNodes().size)
    }

    @Test fun theChipIsHiddenWhenNothingPlays() {
        show { HomePage(state(), noop) }
        compose.onAllNodesWithTextCount("Chatbot Reply", 0)
    }

    @Test fun theChipIsHiddenWhenTheComputerIsOffline() {
        show { HomePage(state(DeviceConnection.OFFLINE) { copy(media = playing) }, noop) }
        compose.onAllNodesWithTextCount("Chatbot Reply", 0)
    }

    @Test fun theChipStillShowsUnderReducedMotion() {
        show(reduced = true) { HomePage(state { copy(media = playing) }, noop) }
        assertEquals(1, compose.onAllNodes(androidx.compose.ui.test.hasText("Chatbot Reply", substring = true), useUnmergedTree = true).fetchSemanticsNodes().size)
    }

    @Test fun notesComeAboveJustArrived() {
        val record = TransferRecord("r1", "d1", "arch-desk", "invoice.pdf", 1000, false, System.currentTimeMillis(), "file:///x/invoice.pdf", null)
        show { HomePage(state { copy(recent = listOf(record)) }, noop) }
        // "Notes" is also a shortcut label; the section title is the one that is a heading.
        val headings = compose.onAllNodes(androidx.compose.ui.test.SemanticsMatcher.keyIsDefined(androidx.compose.ui.semantics.SemanticsProperties.Heading)).fetchSemanticsNodes()
        val titles = headings.map { it.config.getOrNull(androidx.compose.ui.semantics.SemanticsProperties.Text)?.joinToString { t -> t.text }.orEmpty() to it.boundsInRoot.top }
        val order = titles.map { it.first }
        assertTrue("Notes before Just arrived: $order", order.indexOf("Notes") in 0 until order.indexOf("Just arrived"))
        assertTrue(titles.first { it.first == "Notes" }.second < titles.first { it.first == "Just arrived" }.second)
    }

    @Test fun greetingFollowsTheHour() {
        assertEquals(org.desklink.mobile.R.string.greeting_night, greetingFor(3))
        assertEquals(org.desklink.mobile.R.string.greeting_morning, greetingFor(9))
        assertEquals(org.desklink.mobile.R.string.greeting_afternoon, greetingFor(13))
        assertEquals(org.desklink.mobile.R.string.greeting_evening, greetingFor(19))
    }

    /** No hard-coded type sizes or colours in the files Home is made of: sizes come from DeskLinkType, colours from the tokens. */
    @Test fun homeFilesUseTokensOnly() {
        val root = File("src/main/java/org/desklink/mobile").takeIf { it.isDirectory } ?: File("desklink-mobile/src/main/java/org/desklink/mobile")
        val files = listOf(
            "ui/compose/screen/home/HomeScreen.kt", "ui/compose/screen/home/HomeMediaUi.kt", "ui/compose/screen/home/HomeBanners.kt",
            "plugins/notes/NotesHomeCard.kt", "plugins/folders/BucketHomeCard.kt",
        )
        val bad = files.flatMap { f ->
            File(root, f).readLines().withIndex().filter { (_, l) -> Regex("""fontSize\s*=|Color\(0x|Color\.(Black|White)\b""").containsMatchIn(l) }.map { "$f:${it.index + 1}: ${it.value.trim()}" }
        }
        assertTrue("literals:\n" + bad.joinToString("\n"), bad.isEmpty())
    }

    private fun androidx.compose.ui.test.junit4.AndroidComposeTestRule<*, *>.onAllNodesWithTextCount(text: String, count: Int) {
        assertEquals("\"$text\" nodes", count, onAllNodes(androidx.compose.ui.test.hasText(text, substring = true), useUnmergedTree = true).fetchSemanticsNodes().size)
    }
}
