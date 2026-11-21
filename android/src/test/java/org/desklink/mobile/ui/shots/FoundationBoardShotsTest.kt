/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.background
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.DarkTokens
import org.desklink.mobile.ui.compose.DeskLinkColors
import org.desklink.mobile.ui.compose.DeskLinkPaletteTheme
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.LightTokens
import org.desklink.mobile.ui.compose.PrimaryButton
import org.desklink.mobile.ui.compose.components.ActionTile
import org.desklink.mobile.ui.compose.components.DeskCard
import org.desklink.mobile.ui.compose.components.DeskFilterChip
import org.desklink.mobile.ui.compose.components.GroupRow
import org.desklink.mobile.ui.compose.components.HeroCard
import org.desklink.mobile.ui.compose.components.SectionHeader
import org.desklink.mobile.ui.compose.tokens
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** Slice 0 accent decision: the same board on the current blue and on a warm mango accent. Not a contract: look at the pictures. */
abstract class FoundationBoard : ShotTest() {
    private fun mango(t: DeskLinkColors) = if (t.isDark) t.copy(
        accent = Color(0xFFFFB783), accentText = Color(0xFFFFB783), onAccent = Color(0xFF4F2500),
        accentContainer = Color(0xFF4A3322), onAccentContainer = Color(0xFFFFDCC2), primaryContainer = Color(0xFF6B3A12), onPrimaryContainer = Color(0xFFFFDCC2),
    ) else t.copy(
        accent = Color(0xFF9E4B00), accentText = Color(0xFF9E4B00), onAccent = Color(0xFFFFFFFF),
        accentContainer = Color(0xFFFFDCC2), onAccentContainer = Color(0xFF2F1500), primaryContainer = Color(0xFFFFDBC4), onPrimaryContainer = Color(0xFF311300),
    )

    @Composable
    private fun Board(name: String) {
        val t = tokens
        Column(Modifier.background(t.bg).padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Text(name, style = DeskLinkType.screenTitle, color = t.text)
            HeroCard {
                Text("manas-82xf", style = DeskLinkType.hero, color = t.text)
                Text("Connected - Wi-Fi - 9 ms", color = t.textDim)
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    ActionTile(R.drawable.sym_description, "Send files", {}, Modifier.weight(1f), primary = true)
                    ActionTile(R.drawable.sym_desktop_windows, "Screen", {}, Modifier.weight(1f))
                }
            }
            SectionHeader("Recently")
            DeskCard(Modifier.fillMaxWidth()) {
                GroupRow("Invoice-November.pdf", icon = R.drawable.sym_description, subtitle = "Received - 4 min ago", chevron = true)
                GroupRow("Notifications", icon = R.drawable.sym_desktop_windows, subtitle = "Showing 3 here", checked = true)
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                DeskFilterChip("All", true, {}); DeskFilterChip("Images", false, {}); DeskFilterChip("Documents", false, {})
            }
            Row(Modifier.fillMaxWidth().background(t.coralContainer).padding(12.dp)) { Text("The computer is using this phone", color = t.coralText) }
            PrimaryButton("Send files", {})
        }
    }

    @Test fun blue() = shoot("board-blue") { DeskLinkPaletteTheme(if (tokens.isDark) DarkTokens else LightTokens) { Board("Blue") } }
    @Test fun mango() = shoot("board-mango") { DeskLinkPaletteTheme(mango(if (tokens.isDark) DarkTokens else LightTokens)) { Board("Mango") } }
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h900dp-xxhdpi")
class Phone412FoundationBoard : FoundationBoard() { override val form = "p412" }
