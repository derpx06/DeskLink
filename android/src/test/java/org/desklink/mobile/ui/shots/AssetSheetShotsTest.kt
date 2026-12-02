/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.tokens
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** Every icon by name and every illustration, light and dark: `assets-asset-sheet-{light,dark}.png`. Reviewed by eye after an asset change. */
@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w900dp-h2100dp-mdpi")
class AssetSheetShots : ShotTest() {
    override val form = "assets"

    private fun names(vararg prefixes: String) = R.drawable::class.java.fields
        .map { it.name to it.getInt(null) }
        .filter { (n, _) -> prefixes.any { n.startsWith(it) } }
        .sortedBy { it.first }

    @OptIn(ExperimentalLayoutApi::class)
    @Test fun sheet() = shoot("asset-sheet") {
        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                for (i in org.desklink.mobile.ui.compose.illustration.Illustration.values()) Column(Modifier.width(220.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                    org.desklink.mobile.ui.compose.illustration.SpotIllustration(i, Modifier.width(200.dp))
                    Text(i.name, color = tokens.textDim, fontSize = 8.sp, softWrap = false, maxLines = 1)
                }
                for ((n, id) in names("desklink_mark", "app_icon_color", "app_icon_color_round", "splash_icon", "ic_launcher_foreground", "ic_launcher_background", "ic_notification", "widget_desk_preview", "widget_actions_preview", "widget_notes_preview", "widget_status_preview", "widget_terminals_preview", "widget_transfers_preview")) Column(Modifier.width(100.dp).padding(top = 20.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                    Box(Modifier.size(72.dp)) { if (n == "ic_notification") Icon(painterResource(id), null, Modifier.size(72.dp), tint = tokens.text) else if (n.endsWith("_preview")) androidx.compose.ui.viewinterop.AndroidView({ c -> android.widget.ImageView(c).apply { setImageResource(id) } }, Modifier.size(72.dp)) else Image(painterResource(id), null, Modifier.size(72.dp)) }
                    Text(n, color = tokens.textDim, fontSize = 8.sp, softWrap = false, maxLines = 1)
                }
            }
            FlowRow(horizontalArrangement = Arrangement.spacedBy(2.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                for ((n, id) in names("sym_", "ic_", "widget_ic_", "share_plugin", "touchpad_plugin")) {
                    if (n.startsWith("ic_launcher") || n == "ic_notification") continue
                    Column(Modifier.width(96.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                        if (n.endsWith("_shortcut")) Image(painterResource(id), null, Modifier.size(28.dp)) else Icon(painterResource(id), null, Modifier.size(28.dp), tint = tokens.text)
                        Text(n.removePrefix("sym_").removePrefix("ic_"), color = tokens.textDim, fontSize = 7.sp, softWrap = false, maxLines = 1, textAlign = TextAlign.Center)
                    }
                }
            }
        }
    }
}
