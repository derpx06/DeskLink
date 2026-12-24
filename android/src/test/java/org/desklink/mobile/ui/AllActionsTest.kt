/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui

import org.desklink.mobile.ui.shots.scrollIntoLazyList
import androidx.activity.ComponentActivity
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.onNodeWithContentDescription
import org.desklink.mobile.plugins.share.TransferRecord
import org.desklink.mobile.ui.compose.DeskLinkFixedTheme
import org.desklink.mobile.ui.compose.model.device.DeviceConnection
import org.desklink.mobile.ui.compose.screen.home.ActionGroup
import org.desklink.mobile.ui.compose.screen.home.AllActions
import org.desklink.mobile.ui.compose.screen.home.AllActionsScreen
import org.desklink.mobile.ui.compose.screen.home.ComputerRow
import org.desklink.mobile.ui.compose.screen.home.Everything
import org.desklink.mobile.ui.compose.screen.home.HomeActions
import org.desklink.mobile.ui.compose.screen.home.HomeState
import org.desklink.mobile.ui.compose.screen.home.PaletteModel
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The list behind "All actions": nothing missing, nothing twice, and a tap does what Home's row for it did. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w412dp-h915dp-xxhdpi")
class AllActionsTest {
    @get:Rule
    val compose = createAndroidComposeRule<ComponentActivity>()

    @Test
    fun everyFeatureIsListedExactlyOnce() {
        // A literal list, so a feature dropped from Everything (and so from this screen) fails here instead of passing by agreement.
        val expected = listOf(
            "send-files", "send-link", "clipboard", "bucket", "desk-screen", "extend", "share-screen", Everything.GLIDE, "sound",
            "terminals", "notes", "lock", "unlock", "ring", "ping", Everything.MEDIA, "pair",
            Everything.NOTIFICATIONS, Everything.DESK_NOTIFICATIONS, Everything.CALLS, Everything.CONTACTS, "tiles", "guide",
        )
        assertEquals(expected.sorted(), AllActions.entries.mapNotNull { it.feature?.id }.sorted())
        assertEquals(expected.sorted(), Everything.features.map { it.id }.sorted())
    }

    @Test
    fun everyPaletteActionHasARow() {
        val extras = AllActions.entries.mapNotNull { it.extra?.action }
        assertEquals("an extra row is never listed twice", extras.distinct(), extras)
        PaletteModel.offeredActions(HomeState("d", "n", DeviceConnection.LOCAL, emptyList())).forEach { id ->
            val ownedByFeature = Everything.features.any { f -> id == f.open || id in f.palette }
            // A palette action is either one feature row's own, or a row of its own: if it is an extra, no feature opens it as well.
            assertTrue("$id is not listed", ownedByFeature || id in extras)
            if (id in extras) assertTrue("$id is listed twice", Everything.features.none { f -> id == f.open })
        }
    }

    @Test
    fun sixGroupsEachWithRows() {
        assertEquals(6, ActionGroup.entries.size)
        AllActions.grouped.forEach { (g, rows) -> assertTrue("$g is empty", rows.isNotEmpty()) }
    }

    private val calls = mutableListOf<String>()
    private fun log(name: String): () -> Unit = { calls += name }
    private val record = TransferRecord("r1", "d1", "arch-desk", "invoice.pdf", 1000, false, System.currentTimeMillis(), "file:///x/invoice.pdf", null)
    private fun actions() = HomeActions(
        onSelectComputer = {}, onPairAnother = log("pair"), onRetry = log("retry"), onEndLive = {},
        onPlayPause = {}, onNext = {}, onPrevious = {}, onSeek = {}, onVolume = {}, onSelectPlayer = {},
        onDeskScreen = log("screen"), onSendFiles = log("files"), onSendLink = { calls += "link:$it" }, onLock = log("lock"), onShareScreen = log("share"),
        onPing = log("ping"), onRing = log("ring"), onOpenFiles = {}, onUnlockDesk = log("unlock"),
        onUnavailable = {}, onBlocked = { action, _, blocker -> calls += "blocked:$action:$blocker" },
        onNotes = log("notes"), onNewNote = log("newNote"), onBucket = log("bucket"), onTerminals = log("terminals"), onNewTerminal = log("newTerminal"),
        onOpenSettings = { calls += "settings:$it" }, onGuide = log("guide"),
    )
    private fun state(c: DeviceConnection = DeviceConnection.LOCAL, block: HomeState.() -> HomeState = { this }) =
        HomeState("d1", "arch-desk", c, listOf(ComputerRow("d1", "arch-desk", c)), history = listOf(record)).block()

    private fun show(state: HomeState, back: () -> Unit = log("back")) {
        compose.setContent { DeskLinkFixedTheme(compose.activity, false) { AllActionsScreen(state, actions(), onBack = back) } }
        compose.waitForIdle()
    }

    @Test
    fun aRowRunsTheActionHomeHadForIt() {
        show(state())
        for ((text, call) in listOf("Ring computer" to "ring", "Lock computer" to "lock")) {
            calls.clear()
            row(text).performScrollTo().performClick()
            // Sends and asks stay on this screen: it does not close under its own message.
            assertEquals(listOf(call), calls)
        }
    }

    @Test
    fun aRowThatOpensAnotherScreenGoesBackFirst() {
        show(state())
        // The action itself, not a tap: the test's scroll does not know about the floating title bar over the list.
        row("Terminals").performSemanticsAction(androidx.compose.ui.semantics.SemanticsActions.OnClick)
        assertEquals(listOf("back", "terminals"), calls)
    }

    @Test
    fun aRowThatNeedsTheLinkLooksAgainAndSendsNothing() {
        // Offline the fix is "look again": the same as Home's row for it.
        show(state(DeviceConnection.OFFLINE))
        row("Ring computer").performScrollTo().performClick()
        assertEquals(listOf("retry"), calls)
    }

    @Test
    fun aRowTheComputerCannotTakeSaysWhy() {
        show(state { copy(offers = offers.copy(ring = false)) })
        row("Ring computer").performScrollTo().performClick()
        assertEquals(1, calls.size)
        assertTrue(calls.single(), calls.single().startsWith("blocked:action:ring"))
    }

    @Test
    fun typingFiltersTheSameThingsFindAnythingFinds() {
        show(state())
        compose.onNodeWithContentDescription("Search all actions").performTextInput("invoice")
        compose.waitForIdle()
        compose.onNodeWithText("invoice.pdf").assertExistsAndTap()
        assertEquals(listOf("back"), calls.take(1))
    }

    /** A feature row is one TalkBack stop named "<name>. <state>. <line>": found by its name. */
    private fun row(name: String): androidx.compose.ui.test.SemanticsNodeInteraction {
        val matcher = SemanticsMatcher("row $name") {
            it.config.getOrNull(androidx.compose.ui.semantics.SemanticsProperties.ContentDescription)?.firstOrNull()?.startsWith("$name. ") == true
        }
        // The list is lazy: rows below the fold are composed only once scrolled to.
        compose.scrollIntoLazyList(matcher)
        return compose.onNode(matcher)
    }

    private fun androidx.compose.ui.test.SemanticsNodeInteraction.assertExistsAndTap() { performScrollTo().performClick() }
}
