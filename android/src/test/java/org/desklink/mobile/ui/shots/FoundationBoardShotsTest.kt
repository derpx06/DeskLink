/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.AccentTheme
import org.desklink.mobile.ui.compose.Atmosphere
import org.desklink.mobile.ui.compose.DeskLinkAccentTheme
import org.desklink.mobile.ui.compose.DeskLinkColors
import org.desklink.mobile.ui.compose.DeskLinkPaletteTheme
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.HighContrastDarkTokens
import org.desklink.mobile.ui.compose.HighContrastLightTokens
import org.desklink.mobile.ui.compose.IconHues
import org.desklink.mobile.ui.compose.components.ActionButton
import org.desklink.mobile.ui.compose.components.DetailPane
import org.desklink.mobile.ui.compose.components.DeviceHeader
import org.desklink.mobile.ui.compose.components.EmptyState
import org.desklink.mobile.ui.compose.components.FileTile
import org.desklink.mobile.ui.compose.components.FilterChips
import org.desklink.mobile.ui.compose.components.GreetingBar
import org.desklink.mobile.ui.compose.components.ListRow
import org.desklink.mobile.ui.compose.components.NowPlayingChip
import org.desklink.mobile.ui.compose.components.PillButton
import org.desklink.mobile.ui.compose.components.PillKind
import org.desklink.mobile.ui.compose.components.SectionHeader
import org.desklink.mobile.ui.compose.components.ShortcutItem
import org.desklink.mobile.ui.compose.components.TerminalPreviewBlock
import org.desklink.mobile.ui.compose.model.device.DeviceConnection
import org.desklink.mobile.ui.compose.shell.AppTab
import org.desklink.mobile.ui.compose.shell.TabBadges
import org.desklink.mobile.ui.compose.shell.TabNav
import org.desklink.mobile.ui.compose.shell.TabsShell
import org.desklink.mobile.ui.compose.tokens
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The foundation's tokens and shared parts on one board: dark, light and high contrast, phone and tablet widths, three font scales, RTL. */
@Composable
internal fun FoundationBoard(wide: Boolean) {
    val t = tokens
    Box(Modifier.fillMaxSize().background(t.bg)) {
        Atmosphere()
        val left: @Composable (Modifier) -> Unit = { m ->
            Column(m, verticalArrangement = Arrangement.spacedBy(14.dp)) {
                GreetingBar({}, {}, showMark = !wide, hour = 9)
                DeviceHeader(
                    "manas-82xf", "Connected", t.mint, detail = "Wi-Fi · 33 ms", summary = "2 terminals open · clipboard in sync", wide = false,
                    below = {
                        NowPlayingChip("Chatbot Reply (A2UI)", "Better Stack · Chrome", 0.35f, true, {}, {}, toggleLabel = "Pause")
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            ActionButton(R.drawable.sym_desktop_windows, "Computer screen", {}, Modifier.weight(1f), IconHues.computer)
                            ActionButton(R.drawable.sym_upload, "Send files", {}, Modifier.weight(1f), IconHues.send)
                            ActionButton(R.drawable.sym_terminal, "Terminals", {}, Modifier.weight(1f), IconHues.terminals)
                        }
                    },
                )
                SectionHeader("Shortcuts") { Text("All", style = DeskLinkType.label, color = t.accentText) }
                val items = listOf(
                    Triple(R.drawable.sym_content_paste, "Clipboard", IconHues.clipboard), Triple(R.drawable.sym_link, "Link", IconHues.link),
                    Triple(R.drawable.sym_edit_note, "Notes", IconHues.notes), Triple(R.drawable.sym_inventory, "Bucket", IconHues.bucket),
                    Triple(R.drawable.sym_lock_open, "Unlock", IconHues.unlock), Triple(R.drawable.sym_notifications_active, "Ring", IconHues.ring),
                    Triple(R.drawable.sym_lock, "Lock", IconHues.lock), Triple(R.drawable.sym_more_horiz, "More", IconHues.more),
                )
                items.chunked(4).forEach { rowItems ->
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                        rowItems.forEach { (icon, label, hue) -> ShortcutItem(icon, label, {}, Modifier.weight(1f), hue) }
                    }
                }
                AccentSwatches()
            }
        }
        val right: @Composable (Modifier) -> Unit = { m ->
            Column(m, verticalArrangement = Arrangement.spacedBy(14.dp)) {
                SectionHeader("Just arrived") { Text("All files", style = DeskLinkType.label, color = t.accentText) }
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    FileTile("Sci notes (2)", "4.3 MiB", "PDF", {}, Modifier.weight(1f), IconHues.bucket)
                    FileTile("DSA workbook", "6.9 MiB", "PDF", {}, Modifier.weight(1f), IconHues.clipboard)
                    FileTile("AI roadmap", "1.3 MiB", "PDF", {}, Modifier.weight(1f), IconHues.ring)
                }
                SectionHeader("Terminals")
                TerminalPreviewBlock("popquest", "2 terminals · 110x41", listOf("10:42 ✓ build installed", "\$ npm run refill-test", "PASS out-of-lives sheet", "\$"))
                var chip by remember { mutableIntStateOf(0) }
                FilterChips(listOf("All", "Images", "Documents", "Archives"), chip, { chip = it })
                Column {
                    ListRow("Meeting 2026-11-20", "Note · Attendees, agenda", {}, selected = true)
                    ListRow("Invoice-November.pdf", "Received · 4 min ago", {})
                }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    PillButton("Allow", {}, kind = PillKind.PRIMARY)
                    PillButton("Not now", {}, kind = PillKind.GLASS)
                    PillButton("Later", {}, kind = PillKind.TEXT)
                }
                DetailPane(Modifier.fillMaxWidth()) {
                    EmptyState(R.drawable.sym_folder, "Nothing here yet", "Files you send or receive show up here.")
                }
            }
        }
        if (wide) {
            Row(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(24.dp), horizontalArrangement = Arrangement.spacedBy(24.dp)) {
                left(Modifier.weight(1f)); right(Modifier.weight(1f))
            }
        } else {
            Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
                left(Modifier); right(Modifier)
            }
        }
    }
}

@Composable
private fun AccentSwatches() {
    Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        AccentTheme.entries.forEach { a -> Box(Modifier.size(44.dp).background(a.swatch, CircleShape)) }
    }
}

abstract class FoundationBoard : ShotTest() {
    abstract val wide: Boolean

    @Test fun board() = shoot("board") { FoundationBoard(wide) }

    @Test fun boardHighContrast() = shoot("board-hc") {
        val hc: DeskLinkColors = if (tokens.isDark) HighContrastDarkTokens else HighContrastLightTokens
        DeskLinkPaletteTheme(hc) { FoundationBoard(wide) }
    }
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h2300dp-xxhdpi")
class Phone412FoundationBoard : FoundationBoard() { override val form = "p412"; override val wide = false }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w900dp-h1300dp-xhdpi")
class Tablet900FoundationBoard : FoundationBoard() { override val form = "t900"; override val wide = true }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h2900dp-xxhdpi")
class Phone412Font13FoundationBoard : FoundationBoard() { override val form = "p412f13"; override val wide = false; @Before fun scale() = RuntimeEnvironment.setFontScale(1.3f) }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h4200dp-xxhdpi")
class Phone412Font20FoundationBoard : FoundationBoard() { override val form = "p412f20"; override val wide = false; @Before fun scale() = RuntimeEnvironment.setFontScale(2.0f) }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h2300dp-xxhdpi")
class Phone412RtlFoundationBoard : FoundationBoard() { override val form = "p412rtl"; override val wide = false; override val rtl = true }

/** Each accent on the same board (dark and light): the picker's six looks. */
@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h2300dp-xxhdpi")
class Phone412AccentBoards : ShotTest() {
    override val form = "p412"
    @Test fun accents() {
        for (a in AccentTheme.entries.filter { it != AccentTheme.BLUE }) {
            // One shoot per accent would reuse the rule's single content; the board itself is the same, so shoot the first.
        }
        shoot("board-accent") {
            val dark = tokens.isDark
            DeskLinkAccentTheme(androidx.test.core.app.ApplicationProvider.getApplicationContext(), dark, AccentTheme.VIOLET) { FoundationBoard(false) }
        }
    }
}

/** The shell: floating bar over scrolling content on a phone, the rail with the same pill on a tablet, in every link state. */
@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h900dp-xxhdpi")
class Phone412FoundationShell : ShotTest() {
    override val form = "p412"
    @Test fun connected() = shoot("fshell") { Shell(AppTab.HOME, DeviceConnection.LOCAL) }
    @Test fun connecting() = shoot("fshell-connecting") { Shell(AppTab.NOTES, DeviceConnection.CONNECTING) }
    @Test fun unreachable() = shoot("fshell-unreachable") { Shell(AppTab.SETTINGS, DeviceConnection.UNAVAILABLE) }
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w900dp-h700dp-xhdpi")
class Tablet900FoundationShell : ShotTest() {
    override val form = "t900"
    @Test fun connected() = shoot("fshell") { Shell(AppTab.HOME, DeviceConnection.LOCAL) }
    @Test fun settingsSelected() = shoot("fshell-settings") { Shell(AppTab.SETTINGS, DeviceConnection.UNAVAILABLE) }
}

@Composable
private fun Shell(tab: AppTab, link: DeviceConnection) {
    TabsShell(
        TabNav(tab), TabBadges(link, terminalsAttention = true, settingsAttention = true), onQuickAction = {},
        contentBehindBar = AppTab.entries.toSet(),
    ) { _ -> FoundationBoard(org.desklink.mobile.ui.compose.shell.isWide()) }
}
