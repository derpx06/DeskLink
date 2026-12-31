/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui

import android.graphics.Bitmap
import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.assertIsNotSelected
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.longClick
import androidx.compose.ui.unit.dp
import org.desklink.mobile.plugins.capture.CaptureAction
import org.desklink.mobile.plugins.capture.CaptureActions
import org.desklink.mobile.plugins.capture.CropOverlay
import org.desklink.mobile.plugins.capture.FilterBar
import org.desklink.mobile.plugins.capture.QrResultCard
import org.desklink.mobile.plugins.capture.Quad
import org.desklink.mobile.plugins.capture.ScanFilter
import org.desklink.mobile.plugins.mousepad.ControlMode
import org.desklink.mobile.plugins.mousepad.DeskControls
import org.desklink.mobile.plugins.mousepad.DeskKeyRow
import org.desklink.mobile.plugins.mousepad.StageStrip
import org.desklink.mobile.plugins.mousepad.ViewerStatus
import org.desklink.mobile.ui.compose.DeskLinkDarkTheme
import org.desklink.mobile.ui.compose.DeskLinkFixedTheme
import org.desklink.mobile.ui.shots.A11y
import org.desklink.mobile.ui.shots.MidWord
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.File

/**
 * The activity screens' pieces (the desk screen's toolbar and notices, the status card before the picture, the capture
 * screen's crop, filters, text, QR card and bottom row) with real clicks and the words a person reads. Landscape, as the desk
 * screen is; the large-text cases switch the font scale.
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w800dp-h360dp-xxhdpi")
class ActivitiesBehaviourTest {
    @get:Rule
    val compose = createAndroidComposeRule<ComponentActivity>()

    private val src = "src/main/java/org/desklink/mobile/plugins/"

    private fun desk(
        log: MutableList<String> = mutableListOf(),
        granted: Boolean = true,
        mode: ControlMode = ControlMode.Touch,
        askAgain: Boolean = false,
        asking: Boolean = true,
        reason: String? = null,
        display: String = "mirror",
        touchHolder: Boolean = false,
    ) = compose.setContent {
        DeskLinkDarkTheme(compose.activity) {
            DeskControls(
                visible = true, deviceName = "arch-desk", rttMs = 12, live = true, controlEnabled = granted, mode = mode,
                onMode = { log += "mode:$it" }, onBack = { log += "back" }, onEnd = { log += "end" }, onLeft = { log += "left" }, onRight = { log += "right" },
                onKeyboard = { log += "keyboard" }, onMore = { log += "more" },
                reason = reason, onAllowControl = if (askAgain) ({ log += "ask-again" }) else null, asking = asking,
                onDismissNotice = { log += "dismiss" },
                display = display, onDisplay = { log += "display:$it" },
                touchHolder = touchHolder, onBackKey = { log += "key-back" }, onHome = { log += "key-home" }, onRecents = { log += "key-recents" },
                onFill = { log += "fill" }, onSound = { log += "sound" },
            )
        }
    }

    @Test fun everyToolbarButtonDoesWhatItSays() {
        val log = mutableListOf<String>()
        desk(log)
        compose.onNodeWithContentDescription("Left click").performClick()
        compose.onNodeWithContentDescription("Right click").performClick()
        compose.onNodeWithContentDescription("Keyboard").performClick()
        compose.onNodeWithContentDescription("Edge to edge").performClick()
        compose.onNodeWithContentDescription("Computer sound").performClick()
        compose.onNodeWithContentDescription("Extra options").performClick()
        compose.onNodeWithContentDescription("Close remote control").performClick()
        compose.onNodeWithText("End").performClick()
        assertEquals(listOf("left", "right", "keyboard", "fill", "sound", "more", "back", "end"), log)
    }

    @Test fun theModesAndTheDisplayAreChosenByTheirWords() {
        val log = mutableListOf<String>()
        desk(log)
        compose.onNodeWithText("Touchpad").performClick()
        compose.onNodeWithText("View").performClick()
        compose.onNodeWithText("Extend").performClick()
        compose.onNodeWithText("Mirror").performClick()
        assertEquals(listOf("mode:Trackpad", "mode:View", "display:extend", "display:mirror"), log)
    }

    @Test fun aPhoneOrTabletHolderGetsTouchWordsNotAMouse() {
        val log = mutableListOf<String>()
        desk(log, touchHolder = true)
        for (gone in listOf("Left click", "Right click")) compose.onNodeWithContentDescription(gone).assertDoesNotExist()
        for (gone in listOf("Touchpad", "Mirror", "Extend")) compose.onNodeWithText(gone).assertDoesNotExist()
        compose.onNodeWithText("Touch").assertExists()
        compose.onNodeWithContentDescription("Back on arch-desk").performClick()
        compose.onNodeWithContentDescription("Home on arch-desk").performClick()
        compose.onNodeWithContentDescription("Recents on arch-desk").performClick()
        assertEquals(listOf("key-back", "key-home", "key-recents"), log)
    }

    @Test fun aComputerHolderKeepsTheMouseWords() {
        desk()
        compose.onNodeWithContentDescription("Left click").assertExists()
        compose.onNodeWithText("Touchpad").assertExists()
        compose.onNodeWithContentDescription("Back on arch-desk").assertDoesNotExist()
    }

    @Test fun extendHasNoModeSwitchAndNoFit() {
        desk(display = "extend")
        compose.onNodeWithText("Touchpad").assertDoesNotExist()
        compose.onNodeWithContentDescription("Edge to edge").assertDoesNotExist()
        compose.onNodeWithContentDescription("Computer sound").assertExists()
    }

    @Test fun watchOnlyDisablesEverythingThatSendsAndKeepsTheRest() {
        desk(mode = ControlMode.View)
        for (d in listOf("Left click", "Right click", "Keyboard")) compose.onNodeWithContentDescription(d).assertIsNotEnabled()
        for (d in listOf("Edge to edge", "Computer sound", "Extra options", "Close remote control")) compose.onNodeWithContentDescription(d).assertIsEnabled()
    }

    @Test fun theWatchingNoticeSaysSoAndHasNoAskAgain() {
        desk(mode = ControlMode.View)
        compose.onNodeWithText("Watching only. Switch to Touch or Touchpad to control.").assertExists()
        compose.onNodeWithText("Ask again").assertDoesNotExist()
        compose.onNodeWithContentDescription("Dismiss").assertExists()
    }

    @Test fun aRefusedControlNoticeHasOneActionAndAReason() {
        val log = mutableListOf<String>()
        desk(log, granted = false, askAgain = true, reason = "Allow remote interaction on arch-desk")
        compose.onNodeWithText("View only on arch-desk").assertExists()
        compose.onNodeWithText("Allow remote interaction on arch-desk").assertExists()
        compose.onNodeWithText("Ask again").performClick()
        compose.onNodeWithContentDescription("Dismiss").performClick()
        assertEquals(listOf("ask-again", "dismiss"), log)
    }

    @Test fun aNoticeWhileAskingHasNoAction() {
        desk(granted = false, askAgain = false, asking = true)
        compose.onNodeWithText("Asking arch-desk for control…").assertExists()
        compose.onNodeWithText("Ask again").assertDoesNotExist()
    }

    @Test fun aGrantedControlHasNoNotice() {
        desk(granted = true, mode = ControlMode.Touch)
        compose.onNodeWithContentDescription("Dismiss").assertDoesNotExist()
    }

    @Test fun theNoticeIsOneLiveRegion() {
        desk(granted = false, askAgain = true, reason = "Allow remote interaction on arch-desk")
        val live = compose.onAllNodes(androidx.compose.ui.test.SemanticsMatcher.keyIsDefined(SemanticsProperties.LiveRegion)).fetchSemanticsNodes()
        assertEquals(1, live.size)
    }

    @Test fun largeTextKeepsEveryTargetAndNeverBreaksAWord() {
        RuntimeEnvironment.setFontScale(2.0f)
        desk(granted = false, askAgain = true, reason = "Allow remote interaction on arch-desk")
        compose.waitForIdle()
        assertEquals(emptyList<String>(), A11y.violations(compose))
        assertEquals(emptyList<String>(), MidWord.breaks(compose))
        // The name is whole, on its own row, and End keeps its name for a screen reader.
        compose.onNodeWithText("arch-desk", useUnmergedTree = true).assertExists()
        compose.onNodeWithContentDescription("End").assertExists()
    }

    @Test fun theKeyRowSendsItsKeysAndShowsEachModifiersState() {
        val log = mutableListOf<String>()
        val mods = org.desklink.mobile.plugins.mousepad.StickyModifiers()
        mods.ctrl = true
        mods.hold(org.desklink.mobile.plugins.mousepad.Mod.ALT)
        compose.setContent {
            DeskLinkDarkTheme(compose.activity) { DeskKeyRow(true, mods, onKey = { log += it.name }, onMod = { log += it.name }, onModHold = { log += "hold" + it.name }) }
        }
        compose.onNodeWithText("Esc").performClick()
        compose.onNodeWithText("Tab").performClick()
        compose.onNodeWithText("Ctrl").performClick()
        compose.onNodeWithText("Shift").performClick()
        compose.onNodeWithText("Shift").performTouchInput { longClick() }
        compose.onNodeWithContentDescription("Super key").performClick()
        compose.onNodeWithContentDescription("Left arrow").performClick()
        compose.onNodeWithContentDescription("Enter").performClick()
        compose.onNodeWithContentDescription("Backspace").performClick()
        compose.onNodeWithContentDescription("Page down").performScrollTo().performClick()
        assertEquals(listOf("ESCAPE", "TAB", "CTRL", "SHIFT", "holdSHIFT", "SUPER", "LEFT", "ENTER", "BACKSPACE", "PAGE_DOWN"), log)
        // Ctrl is latched once, Alt locked (shown in capitals), Shift off: the state is in the tree, not only in the colour.
        compose.onNodeWithText("Ctrl").assertIsSelected()
        compose.onNodeWithText("ALT").assertIsSelected()
        compose.onNodeWithText("Shift").assertIsNotSelected()
        // "Fn" swaps the row to F1-F12.
        compose.onNodeWithText("Fn").performClick()
        compose.onNodeWithText("F5").performClick()
        compose.onNodeWithText("Esc").assertDoesNotExist()
        assertEquals("F5", log.last())
    }

    @Test fun theKeyRowOffersPasteAndMiddleClick() {
        val log = mutableListOf<String>()
        compose.setContent {
            DeskLinkDarkTheme(compose.activity) {
                DeskKeyRow(true, org.desklink.mobile.plugins.mousepad.StickyModifiers(), {}, {}, {}, onPaste = { log += "paste" }, onMiddleClick = { log += "mid" })
            }
        }
        compose.onNodeWithText("Paste").performClick()
        compose.onNodeWithText("Mid").performClick()
        assertEquals(listOf("paste", "mid"), log)
    }

    @Test fun aDisabledKeyRowSendsNothing() {
        val log = mutableListOf<String>()
        compose.setContent { DeskLinkDarkTheme(compose.activity) { DeskKeyRow(false, org.desklink.mobile.plugins.mousepad.StickyModifiers(), { log += "k" }, { log += "m" }, { log += "h" }) } }
        compose.onNodeWithText("Esc").assertIsNotEnabled()
        compose.onNodeWithContentDescription("Super key").assertIsNotEnabled()
        assertEquals(emptyList<String>(), log)
    }

    @Config(sdk = [34], qualifiers = "w360dp-h640dp-xhdpi")
    @Test fun onANarrowScreenAtLargeTextEveryToolIsOnScreenWithoutScrolling() {
        RuntimeEnvironment.setFontScale(2.0f)
        desk()
        compose.waitForIdle()
        val width = compose.activity.resources.displayMetrics.widthPixels
        for (d in listOf("Left click", "Right click", "Keyboard", "Extra options")) {
            val b = compose.onNodeWithContentDescription(d).fetchSemanticsNode().boundsInRoot
            assertTrue("$d at ${b.left}..${b.right} of $width", b.left >= 0f && b.right <= width)
        }
    }

    @Test fun theStageStripIsALiveRegionWithItsWords() {
        compose.setContent { DeskLinkDarkTheme(compose.activity) { StageStrip("Screen approved, waiting for the first picture…") } }
        compose.onNodeWithText("Screen approved, waiting for the first picture…").assertExists()
        assertEquals(1, compose.onAllNodes(androidx.compose.ui.test.SemanticsMatcher.keyIsDefined(SemanticsProperties.LiveRegion)).fetchSemanticsNodes().size)
    }

    private fun status(extend: Boolean, waiting: Boolean, stage: String, log: MutableList<String>) = compose.setContent {
        DeskLinkDarkTheme(compose.activity) {
            ViewerStatus(extend, "arch-desk", stage, waiting, onRetry = { log += "retry" }, onClose = { log += "close" })
        }
    }

    @Test fun aMirrorThatFailedOffersTryAgainAndClose() {
        val log = mutableListOf<String>()
        status(extend = false, waiting = false, stage = "This computer is locked", log = log)
        compose.onNodeWithText("Couldn't show arch-desk's screen").assertExists()
        compose.onNodeWithText("Connecting to arch-desk…").assertDoesNotExist()
        compose.onNodeWithText("Try again").performClick()
        compose.onNodeWithText("Close").performClick()
        assertEquals(listOf("retry", "close"), log)
    }

    private fun assertWordsNotCut(extend: Boolean) {
        val long = "The computer has not answered. Approve the screen-sharing prompt on your computer, then tap Try again. If it still does not answer, check that DeskLink is running there and that both are on the same network."
        compose.setContent { DeskLinkDarkTheme(compose.activity) { ViewerStatus(extend, "arch-desk", long, waiting = false, onRetry = {}, onClose = {}) } }
        val results = mutableListOf<androidx.compose.ui.text.TextLayoutResult>()
        compose.onNodeWithText(long).fetchSemanticsNode().config[androidx.compose.ui.semantics.SemanticsActions.GetTextLayoutResult].action?.invoke(results)
        assertTrue("extend=$extend: ${results.map { it.lineCount }}", results.isNotEmpty() && results.none { it.hasVisualOverflow })
    }

    @Test fun theComputersWordsInTheMirrorStatusAreNeverCut() = assertWordsNotCut(false)
    @Test fun theComputersWordsInTheExtendStatusAreNeverCut() = assertWordsNotCut(true)

    @Test fun anExtendThatIsConnectingHasNoButtons() {
        status(extend = true, waiting = true, stage = "Requesting live screen", log = mutableListOf())
        compose.onNodeWithText("Adding a display on arch-desk…").assertExists()
        compose.onNodeWithText("Try again").assertDoesNotExist()
    }

    @Test fun anExtendThatStoppedOffersTryAgain() {
        val log = mutableListOf<String>()
        status(extend = true, waiting = false, stage = "The link to arch-desk dropped.", log = log)
        compose.onNodeWithText("Extend isn't running on arch-desk").assertExists()
        compose.onNodeWithText("Try again").performClick()
        assertEquals(listOf("retry"), log)
    }

    // ---- capture ------------------------------------------------------------------------------

    private fun bitmap(size: Int = 200) = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888).also { it.eraseColor(0xFFCCCCCC.toInt()) }

    @Test fun theFilterIsChosenByItsWords() {
        val chosen = mutableListOf<ScanFilter>()
        compose.setContent { DeskLinkFixedTheme(compose.activity, false) { FilterBar(ScanFilter.COLOUR, { chosen += it }) } }
        compose.onNodeWithText("Greyscale").performClick()
        compose.onNodeWithText("Black & white").performClick()
        compose.onNodeWithText("Colour").performClick()
        assertEquals(listOf(ScanFilter.GREY, ScanFilter.BLACK_WHITE, ScanFilter.COLOUR), chosen)
    }

    @Test fun theBottomRowSendsAndRetakesAndBlocksWhileBusyOrEmpty() {
        val log = mutableListOf<String>()
        var busy by mutableStateOf(false)
        var blank by mutableStateOf(false)
        compose.setContent {
            DeskLinkFixedTheme(compose.activity, false) {
                CaptureActions(CaptureAction("Retake") { log += "retake" }, CaptureAction("Send") { log += "send" }, enabled = !busy, primaryEnabled = !blank)
            }
        }
        compose.onNodeWithText("Retake").performClick()
        compose.onNodeWithText("Send").performClick()
        assertEquals(listOf("retake", "send"), log)
        blank = true
        compose.onNodeWithText("Send").assertIsNotEnabled()
        compose.onNodeWithText("Retake").assertIsEnabled()
        blank = false; busy = true
        compose.onNodeWithText("Send").assertIsNotEnabled()
        compose.onNodeWithText("Retake").assertIsNotEnabled()
    }

    @Config(sdk = [34], qualifiers = "w360dp-h640dp-xhdpi")
    @Test fun theBottomRowStacksAtLargeTextWithBothLabelsWhole() {
        RuntimeEnvironment.setFontScale(2.0f)
        compose.setContent {
            DeskLinkFixedTheme(compose.activity, false) {
                CaptureActions(CaptureAction("Add page") {}, CaptureAction("Send 3 pages") {}, enabled = true)
            }
        }
        compose.waitForIdle()
        val primary = compose.onNodeWithText("Send 3 pages").fetchSemanticsNode().boundsInRoot
        val secondary = compose.onNodeWithText("Add page").fetchSemanticsNode().boundsInRoot
        assertTrue("the primary is above the quiet choice", primary.bottom <= secondary.top)
        assertEquals(emptyList<String>(), A11y.violations(compose))
        assertEquals(emptyList<String>(), MidWord.breaks(compose))
    }

    @Test fun aWideScreenKeepsTheTwoButtonsSideBySideAtLargeText() {
        RuntimeEnvironment.setFontScale(2.0f)
        compose.setContent {
            DeskLinkFixedTheme(compose.activity, false) {
                CaptureActions(CaptureAction("Add page") {}, CaptureAction("Send 3 pages") {}, enabled = true)
            }
        }
        compose.waitForIdle()
        val primary = compose.onNodeWithText("Send 3 pages").fetchSemanticsNode().boundsInRoot
        val secondary = compose.onNodeWithText("Add page").fetchSemanticsNode().boundsInRoot
        assertTrue("side by side", primary.top < secondary.bottom && secondary.top < primary.bottom)
    }

    @Test fun aWifiCodeSaysTheComputerCanJoinIt() {
        compose.setContent { DeskLinkFixedTheme(compose.activity, false) { Box { QrResultCard("WIFI:S:Home;T:WPA;P:secret;;") } } }
        compose.onNodeWithText("Wi-Fi network — the computer can join it").assertExists()
        compose.onNodeWithText("QR code").assertDoesNotExist()
    }

    @Test fun anyOtherCodeIsJustACode() {
        compose.setContent { DeskLinkFixedTheme(compose.activity, false) { QrResultCard("https://example.org/a") } }
        compose.onNodeWithText("QR code").assertExists()
        compose.onNodeWithText("https://example.org/a").assertExists()
    }

    @Test fun draggingACornerMovesThatCornerOnly() {
        val d = compose.activity.resources.displayMetrics.density
        val photo = bitmap(200)
        var quad by mutableStateOf(Quad(listOf(10f to 10f, 190f to 10f, 190f to 190f, 10f to 190f)))
        compose.setContent {
            DeskLinkFixedTheme(compose.activity, false) { CropOverlay(photo, quad, { quad = it }, Modifier.size(300.dp)) }
        }
        val handle = 24 * d
        val box = 300 * d
        val scale = (box - 2 * handle) / 200f
        val ox = (box - 200 * scale) / 2
        val start = Offset(ox + 10 * scale, ox + 10 * scale)
        compose.onNodeWithContentDescription("The photo with the page's four corners. Drag a corner to where the page's corner is.")
            .performTouchInput { down(start); repeat(12) { moveBy(Offset(6f, 4f)) }; up() }
        val moved = quad.points
        assertEquals(190f to 10f, moved[1])
        assertEquals(190f to 190f, moved[2])
        assertEquals(10f to 190f, moved[3])
        // Past the touch slop, the corner follows the finger: right and down, in the photo's pixels, by less than the whole path.
        assertTrue(moved[0].toString(), moved[0].first > 10.5f && moved[0].second > 10.5f)
        assertTrue(moved[0].toString(), moved[0].first <= 10f + 72f / scale && moved[0].second <= 10f + 48f / scale)
    }

    @Test fun aDragThatStartsFarFromEveryCornerMovesNothing() {
        val d = compose.activity.resources.displayMetrics.density
        val photo = bitmap(200)
        val first = Quad(listOf(10f to 10f, 190f to 10f, 190f to 190f, 10f to 190f))
        var quad by mutableStateOf(first)
        compose.setContent {
            DeskLinkFixedTheme(compose.activity, false) { CropOverlay(photo, quad, { quad = it }, Modifier.size(300.dp)) }
        }
        val centre = 150 * d
        compose.onNodeWithContentDescription("The photo with the page's four corners. Drag a corner to where the page's corner is.")
            .performTouchInput { down(Offset(centre, centre)); moveBy(Offset(30f, 30f)); up() }
        assertEquals(first, quad)
    }

    // ---- the words and the colours ------------------------------------------------------------

    /**
     * No hand-picked colour in the activity chrome. The few fixed ones are named here with what they are for: a picture's black
     * matte (letterbox, crop backdrop), a fade mask (Black is only an alpha stencil), the pointer dot drawn over any desktop,
     * and the crop handle's white fill and edge over any photo.
     */
    @Test fun theActivityChromeHasNoHandPickedColours() {
        val allowedBlack = mapOf(
            "mousepad/DeskControls.kt" to 2, // the two DstIn fade stencils of edgeFade
            "mousepad/MousePadActivity.kt" to 4, // black letterbox x3 behind the picture, and the pointer dot's halo
            "capture/CaptureChrome.kt" to 2, // the crop backdrop and the handle's dark edge
        )
        val allowedWhite = mapOf("mousepad/MousePadActivity.kt" to 1, "capture/CaptureChrome.kt" to 1) // the pointer dot, the crop handle
        for (file in listOf("mousepad/DeskControls.kt", "mousepad/ViewerStatus.kt", "mousepad/MousePadActivity.kt", "capture/CaptureChrome.kt", "capture/CaptureActivity.kt")) {
            val text = File(src + file).readText()
            assertEquals("$file", emptyList<String>(), Regex("""Color\(0x|Color\(red|Color\.Red|Color\.Gray|Color\.Blue|Color\.Green""").findAll(text).map { it.value }.toList())
            assertEquals("$file Color.Black", allowedBlack[file] ?: 0, Regex("""Color\.Black""").findAll(text).count())
            assertEquals("$file Color.White", allowedWhite[file] ?: 0, Regex("""Color\.White""").findAll(text).count())
        }
    }

    @Test fun theKeyRowMapsToTheDesktopsSpecialKeyCodes() {
        // The desktop's `special_key_to_keysym` codes, written out: a wrong mapping types the wrong key on the computer.
        val k = org.desklink.mobile.plugins.mousepad.DeskKey.values().associateBy { it.name }
        val table = mutableMapOf(
            "TAB" to 2, "LEFT" to 4, "UP" to 5, "RIGHT" to 6, "DOWN" to 7, "ESCAPE" to 14, "SUPER" to 40,
            "ENTER" to 12, "BACKSPACE" to 1, "DELETE" to 13, "HOME" to 10, "END" to 11, "PAGE_UP" to 8, "PAGE_DOWN" to 9,
            "PRINT" to 15, "INSERT" to 17, "CAPS_LOCK" to 18,
        )
        for (n in 1..12) table["F$n"] = 20 + n
        assertEquals(k.size, table.size)
        for ((name, code) in table) assertEquals(name, code, org.desklink.mobile.plugins.mousepad.MousePadActivity.specialKeyCode(k.getValue(name)))
    }

    @Test fun theLatencyIsOneLeftToRightRunAndTheLiveBadgeShows() {
        desk()
        compose.onNodeWithText("Live").assertExists()
        val node = compose.onNode(androidx.compose.ui.test.hasText("9\u00A0ms", substring = true).or(androidx.compose.ui.test.hasText("12\u00A0ms", substring = true))).fetchSemanticsNode()
        val text = node.config[SemanticsProperties.Text].joinToString { it.text }
        assertTrue(text, text.startsWith("\u2066") && text.endsWith("\u2069"))
    }

    @Config(sdk = [34], qualifiers = "w360dp-h640dp-xhdpi")
    @Test fun onANarrowScreenTheModeSwitchHasARowOfItsOwn() {
        desk()
        compose.waitForIdle()
        val mode = compose.onNodeWithText("Touch").fetchSemanticsNode().boundsInRoot
        val left = compose.onNodeWithContentDescription("Left click").fetchSemanticsNode().boundsInRoot
        assertTrue("Left click ($left) is under the mode switch ($mode)", left.top >= mode.bottom - 1f)
    }

    // ---- crop corners for a screen reader, and the Wi-Fi password -----------------------------

    private fun cornerActionLabels(corners: Quad, log: MutableList<Quad>): List<String> {
        compose.setContent { DeskLinkDarkTheme(compose.activity) { CropOverlay(bitmap(200), corners, { log += it }, Modifier.size(300.dp)) } }
        val node = compose.onNodeWithContentDescription("The photo with the page's four corners. Drag a corner to where the page's corner is.").fetchSemanticsNode()
        return node.config[androidx.compose.ui.semantics.SemanticsActions.CustomActions].map { it.label }
    }

    @Test fun everyCornerCanBeNudgedForAScreenReader() {
        val log = mutableListOf<Quad>()
        val labels = cornerActionLabels(Quad(listOf(10f to 10f, 190f to 10f, 190f to 190f, 10f to 190f)), log)
        assertEquals(16, labels.size)
        assertTrue(labels.toString(), "Move top left corner left" in labels && "Move bottom right corner down" in labels && "Move top right corner up" in labels && "Move bottom left corner right" in labels)
        val node = compose.onNodeWithContentDescription("The photo with the page's four corners. Drag a corner to where the page's corner is.").fetchSemanticsNode()
        val action = node.config[androidx.compose.ui.semantics.SemanticsActions.CustomActions].first { it.label == "Move top left corner right" }
        compose.runOnUiThread { action.action() }
        // 2 % of 200 px: 4 px, to the right, the other corners where they were.
        assertEquals(listOf(14f to 10f, 190f to 10f, 190f to 190f, 10f to 190f), log.single().points)
    }

    @Test fun aNudgeNeverLeavesThePhoto() {
        val q = Quad(listOf(0f to 0f, 190f to 10f, 200f to 200f, 10f to 190f))
        assertEquals(0f to 0f, org.desklink.mobile.plugins.capture.nudged(q, 0, -1, -1, 200, 200).points[0])
        assertEquals(200f to 200f, org.desklink.mobile.plugins.capture.nudged(q, 2, 1, 1, 200, 200).points[2])
    }

    @Test fun aWifiPasswordIsHiddenUntilShown() {
        compose.setContent { DeskLinkDarkTheme(compose.activity) { QrResultCard("WIFI:S:Home-5G;T:WPA;P:correct-horse;;") } }
        compose.onNodeWithText("WIFI:S:Home-5G;T:WPA;P:••••••;;").assertExists()
        compose.onNodeWithText("correct-horse", substring = true).assertDoesNotExist()
        compose.onNodeWithText("Show").performClick()
        compose.onNodeWithText("WIFI:S:Home-5G;T:WPA;P:correct-horse;;").assertExists()
        compose.onNodeWithText("Hide").performClick()
        compose.onNodeWithText("correct-horse", substring = true).assertDoesNotExist()
    }

    @Test fun theMaskOnlyChangesWhatIsShown() {
        assertEquals("WIFI:S:a;T:WPA;P:••••••;;", org.desklink.mobile.plugins.capture.maskedWifi("WIFI:S:a;T:WPA;P:x;;"))
        assertEquals("https://example.org/?P:1", org.desklink.mobile.plugins.capture.maskedWifi("https://example.org/?P:1"))
        assertEquals("WIFI:S:open;T:nopass;;", org.desklink.mobile.plugins.capture.maskedWifi("WIFI:S:open;T:nopass;;"))
    }

    @Test fun theDeskScreenStaysDarkInBothThemes() {
        assertTrue(File(src + "mousepad/MousePadActivity.kt").readText().contains("DeskLinkDarkTheme(this)"))
    }

    @Test fun onlyTheDeskScreenIsSecureAmongTheseActivities() {
        for (file in listOf("capture/CaptureActivity.kt", "capture/CaptureChrome.kt", "folders/BucketActivity.kt", "share/ShareActivity.kt", "terminal/TerminalActivity.kt", "notes/NotesActivity.kt")) {
            val f = File(src + file)
            if (f.exists()) assertTrue("$file must not be FLAG_SECURE", !f.readText().contains("SecureWindows.enter") && !f.readText().contains("FLAG_SECURE"))
        }
        assertTrue(File(src + "mousepad/MousePadActivity.kt").readText().contains("SecureWindows.enter(this)"))
    }
}
