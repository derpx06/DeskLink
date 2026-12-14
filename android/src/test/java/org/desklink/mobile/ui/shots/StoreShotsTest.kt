/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import org.desklink.mobile.plugins.folders.BucketItem
import org.desklink.mobile.plugins.folders.BucketView
import org.desklink.mobile.plugins.folders.Phase
import org.desklink.mobile.plugins.folders.Side
import org.desklink.mobile.plugins.mousepad.ControlMode
import org.desklink.mobile.plugins.mousepad.DeskControls
import org.desklink.mobile.plugins.terminal.KeyBar
import org.desklink.mobile.plugins.terminal.SessionChips
import org.desklink.mobile.plugins.terminal.Sticky
import org.desklink.mobile.plugins.terminal.TerminalHeader
import org.desklink.mobile.plugins.terminal.TerminalScreen
import org.desklink.mobile.plugins.terminal.TerminalView
import org.desklink.mobile.ui.compose.DeskLinkDarkTheme
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import org.desklink.mobile.plugins.folders.BucketEngine
import org.desklink.mobile.plugins.folders.BucketUi
import org.desklink.mobile.plugins.notes.NotesStore
import org.desklink.mobile.plugins.notes.NotesUi
import org.desklink.mobile.plugins.share.TransferRecord
import org.desklink.mobile.ui.compose.components.SessionPreview
import org.desklink.mobile.ui.compose.model.device.DeviceConnection
import org.desklink.mobile.ui.compose.screen.home.AllActionsScreen
import org.desklink.mobile.ui.compose.screen.home.ComputerRow
import org.desklink.mobile.ui.compose.screen.home.HomeActions
import org.desklink.mobile.ui.compose.screen.home.HomeMedia
import org.desklink.mobile.ui.compose.screen.home.HomeScreen
import org.desklink.mobile.ui.compose.screen.home.HomeState
import org.desklink.mobile.ui.compose.screen.home.LiveSessions
import org.desklink.mobile.ui.compose.screen.tabs.FilesTab
import org.desklink.mobile.ui.compose.screen.tabs.NotesTab
import org.desklink.mobile.ui.compose.screen.tabs.TerminalsActions
import org.desklink.mobile.ui.compose.screen.tabs.TerminalsContent
import org.desklink.mobile.ui.compose.screen.tabs.TerminalsPanel
import org.desklink.mobile.ui.compose.screen.transfers.TransferActions
import org.desklink.mobile.ui.compose.shell.AppTab
import org.desklink.mobile.ui.compose.shell.TabBadges
import org.desklink.mobile.ui.compose.shell.TabNav
import org.desklink.mobile.ui.compose.shell.TabsShell
import org.desklink.mobile.webrtc.terminal.TerminalClientState
import org.desklink.mobile.webrtc.terminal.TerminalLinkState
import org.desklink.mobile.webrtc.terminal.TerminalSessionState
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The Play Store pictures: real screens with invented data ("Studio"), at phone, 7-inch and 10-inch sizes. */
abstract class StoreShots : ShotTest() {
    private val desk = "Studio"
    private val ctx get() = compose.activity
    private val noop = HomeActions({}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {})
    private val computers = listOf(ComputerRow("d1", desk, DeviceConnection.LOCAL))
    private fun rec(i: Int, name: String, sent: Boolean, ago: Long, size: Long): TransferRecord {
        val f = java.io.File(ctx.cacheDir, name).also { it.writeBytes(ByteArray(8)) }
        return TransferRecord("r$i", "d1", desk, name, size, sent, System.currentTimeMillis() - ago * 60_000, android.net.Uri.fromFile(f).toString(), null)
    }
    private fun home() = HomeState("d1", desk, DeviceConnection.LOCAL, computers).copy(
        rttMs = 6, historyCount = 4, clipboardOn = true, canUnlock = true, live = LiveSessions(terminals = 2), terminalCount = 2, terminalNewest = "website",
        terminalLines = listOf("$ npm run build", "412 modules transformed.", "built in 2.84s", "$"),
        media = HomeMedia(
            player = "Music", players = listOf("Music"), title = "Morning Light", artist = "The Quiet Rooms", playing = true, pending = false,
            canPlayPause = true, canNext = true, canPrevious = true, canSeek = true, lengthMs = 240_000, positionMs = 61_000, positionAt = 0, reportedPlaying = false,
            volume = 60, art = null, desk = desk, subtitleFallback = "On $desk",
        ),
        recent = listOf(rec(1, "Quarterly-report.pdf", false, 4, 2_400_000), rec(2, "site-assets.zip", true, 60, 17_000_000)),
    )

    @Composable
    private fun InShell(selected: AppTab, behind: Set<AppTab> = emptySet(), content: @Composable () -> Unit) {
        TabsShell(TabNav(selected), TabBadges(DeviceConnection.LOCAL), onQuickAction = {}, contentBehindBar = behind) { tab ->
            if (tab == selected) content() else Box(Modifier.fillMaxSize())
        }
    }

    @Test fun a_home() = shootDark("1-home") { InShell(AppTab.HOME, setOf(AppTab.HOME)) { HomeScreen(home(), noop, null) } }

    @Test fun b_terminals() = shootDark("2-terminals") {
        InShell(AppTab.TERMINALS) {
            fun s(id: String, cwd: String) = TerminalSessionState(id, "", 24, 80, null, true, true, false, attachedElsewhere = false, cwd = cwd, shell = "zsh")
            val state = TerminalClientState(link = TerminalLinkState.CONNECTED, listLoaded = true, sessions = listOf(s("s1", "~/website"), s("s2", "~/api")))
            val previews = mapOf("s1" to SessionPreview("s1", "Website", ">_", true, listOf("412 modules transformed.", "built in 2.84s"), "80x24"),
                "s2" to SessionPreview("s2", "API", ">_", true, listOf("GET /health 200 in 3ms", "listening on port 8080"), "80x24"))
            TerminalsContent(desk, TerminalsPanel.LIST, state, previews, mapOf("s1" to "Website", "s2" to "API"), TerminalsActions(),
                detailLines = { listOf("$ git status --short", " M src/styles/site.css", "$ npm run build", "412 modules transformed.", "built in 2.84s", "$") })
        }
    }

    @Test fun c_files() = shootDark("3-files") {
        InShell(AppTab.FILES) {
            // The shared folder already on, so no setup prompt covers the list.
            fun item(name: String, size: Long) = BucketItem(name, size, System.currentTimeMillis() - 1_800_000, Side.DESK, BucketItem.State.SYNCED, android.net.Uri.EMPTY)
            val items = listOf(item("slides.pdf", 2_300_000), item("budget.xlsx", 52_000), item("sunset.png", 1_300_000))
            BucketEngine.setViewsForTest(mapOf("d1" to BucketView("d1", "content://tree", Phase.UP_TO_DATE, items, emptyList(), System.currentTimeMillis() - 60_000, items.sumOf { it.size }, false, false, null, null)))
            FilesTab(BucketUi(ctx, isConnected = { true }), "d1", desk, null,
                listOf(rec(1, "Quarterly-report.pdf", false, 4, 2_400_000), rec(2, "IMG_2041.jpg", false, 35, 3_800_000), rec(3, "site-assets.zip", true, 70, 17_000_000), rec(4, "Meeting-notes.txt", true, 60 * 26, 6_000)),
                0, TransferActions({}, {}, {}, {}, {}, {}, {}), savedIn = "the Downloads folder")
        }
    }

    @Test fun d_notes() {
        NotesStore.with(ctx) { s -> s.notes.clear(); s.snippets.clear(); Unit to true }
        NotesStore.newNote(ctx, "Launch checklist", "- [x] Write the copy\n- [x] Record the demo\n- [ ] Send to testers")
        NotesStore.newNote(ctx, "Ideas", "A calmer home screen. One tap to the last terminal.")
        NotesStore.newNote(ctx, "Groceries", "Milk, eggs, rice, tomatoes, coffee")?.let { id -> NotesStore.editNote(ctx, id) { it.copy(pinned = true) } }
        shootDark("4-notes") {
            InShell(AppTab.NOTES) {
                val editing = remember { mutableStateOf<String?>(null) }
                NotesTab(remember { NotesUi(ctx, editing) }, ctx, desk, clipboardOn = true, onClipboard = {}, onSendClipboard = {}, onMessage = {})
            }
        }
    }

    @Test fun e_actions() = shootDark("5-actions") { AllActionsScreen(home().copy(rttMs = 6), noop, onBack = {}) }

    @Test fun f_session() = shootDark("6-session") {
        val screen = remember {
            val g = "\u001b[32m"; val b = "\u001b[34m"; val x = "\u001b[0m"
            val p = "${g}dev@studio$x ${b}~/website$x $ "
            TerminalScreen(30, 40, reply = {}).also { it.write(listOf(
                "${p}git status --short", " M src/pages/index.astro", " M src/styles/site.css", "${p}npm run build", "",
                "> website@1.4.0 build", "> vite build", "", "vite v6.0.3 building for production...", "${g}412 modules transformed.$x",
                "dist/index.html          1.2 kB", "dist/assets/app.css     18.4 kB", "dist/assets/app.js     148.6 kB", "${g}built in 2.84s$x", p,
            ).joinToString("\r\n").toByteArray()) }
        }
        val s1 = TerminalSessionState("s1", "", 30, 40, null, true, true, false, attachedElsewhere = false, cwd = "~/website", shell = "zsh")
        val state = TerminalClientState(link = TerminalLinkState.CONNECTED, listLoaded = true, sessions = listOf(s1, s1.copy(id = "s2", cwd = "~/api")))
        Column(Modifier.fillMaxSize().background(Color(0xFF0E0F11))) {
            TerminalHeader("Website", listOf("~/website", desk, "6 ms"), null, "40×30", "Back to terminals", {}) {}
            SessionChips(state, "s1", { it.cwd ?: it.title }, {}, {})
            AndroidView(modifier = Modifier.weight(1f).fillMaxWidth().clipToBounds().padding(horizontal = 8.dp), factory = { c ->
                TerminalView(c, object : TerminalView.Host {
                    override fun send(bytes: ByteArray) = Unit
                    override fun takeModifiers() = TerminalView.Modifiers(false, false)
                    override fun onGridChanged(rows: Int, cols: Int) = Unit
                    override fun onTap() = Unit
                    override fun onFontSizeChanged(sizePx: Int) = Unit
                    override fun onLinkTapped(url: String) = Unit
                }).also { it.attach(screen) }
            })
            KeyBar(Sticky.OFF, Sticky.OFF, false, false, {}, {}, {}, {}, {}, {}, { {} }, {}, {}, {}, {}, {})
        }
    }
}

/** The computer's screen as the phone shows it, landscape, over an invented desktop. */
abstract class StoreScreenShots : ShotTest() {
    @Test fun screen() = shootDark("7-screen") {
        Box(Modifier.fillMaxSize().background(Brush.linearGradient(listOf(Color(0xFF3B4C9B), Color(0xFF1A1F3D), Color(0xFF4A2B57))))) {
            @Composable fun Lines(vararg lines: Pair<Float, Color>) = Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(9.dp)) {
                lines.forEach { (width, colour) -> Box(Modifier.fillMaxWidth(width).height(7.dp).background(colour, RoundedCornerShape(4.dp))) }
            }
            @Composable fun Pane(modifier: Modifier, bar: Color, body: Color, content: @Composable () -> Unit) =
                Column(modifier.clip(RoundedCornerShape(12.dp)).background(body)) {
                    Row(Modifier.fillMaxWidth().background(bar).padding(10.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        repeat(3) { Box(Modifier.size(8.dp).background(Color(0x66808080), CircleShape)) }
                    }
                    content()
                }
            val ink = Color(0xFFB9BECF); val blue = Color(0xFF5566D8); val green = Color(0xFF4FB58A); val rose = Color(0xFFD27A8F); val dim = Color(0xFF4A5068)
            Row(Modifier.fillMaxSize().padding(horizontal = 40.dp, vertical = 58.dp), horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                Pane(Modifier.weight(1.4f).fillMaxSize(), Color(0xFFDADCE6), Color(0xFFF1F2F8)) {
                    Lines(0.55f to blue, 0.92f to ink, 0.86f to ink, 0.9f to ink, 0.6f to ink, 0.4f to blue, 0.88f to ink, 0.8f to ink, 0.93f to ink, 0.5f to ink, 0.7f to ink, 0.82f to ink, 0.45f to ink)
                }
                Pane(Modifier.weight(1f).fillMaxSize(), Color(0xFF232736), Color(0xFF12141D)) {
                    Lines(0.4f to green, 0.75f to dim, 0.6f to dim, 0.85f to blue, 0.5f to rose, 0.7f to dim, 0.35f to green, 0.8f to dim, 0.65f to dim, 0.3f to green, 0.55f to dim)
                }
            }
            DeskLinkDarkTheme(compose.activity) {
                DeskControls(
                    visible = true, deviceName = "Studio", rttMs = 6, live = true, controlEnabled = true, mode = ControlMode.Touch,
                    onMode = {}, onBack = {}, onEnd = {}, onLeft = {}, onRight = {}, onKeyboard = {}, onMore = {},
                    reason = null, onAllowControl = null, asking = false, display = "mirror", soundOn = true, fill = true, hint = null, keys = {},
                )
            }
        }
    }
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h720dp-xxxhdpi")
class StorePhoneShots : StoreShots() { override val form = "store-phone" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w960dp-h600dp-xhdpi")
class StoreSevenShots : StoreShots() { override val form = "store-t7" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w1280dp-h800dp-xhdpi")
class StoreTenShots : StoreShots() { override val form = "store-t10" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w720dp-h360dp-xxxhdpi")
class StorePhoneScreenShots : StoreScreenShots() { override val form = "store-phone" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w960dp-h600dp-xhdpi")
class StoreSevenScreenShots : StoreScreenShots() { override val form = "store-t7" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w1280dp-h800dp-xhdpi")
class StoreTenScreenShots : StoreScreenShots() { override val form = "store-t10" }
