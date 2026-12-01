/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.screen.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.desklink.mobile.R
import org.desklink.mobile.plugins.desksettings.AskBook
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.MonoFamily
import org.desklink.mobile.ui.compose.SecondaryButton
import org.desklink.mobile.ui.compose.components.DeskDialog
import org.desklink.mobile.ui.compose.components.DialogAction
import org.desklink.mobile.ui.compose.components.GroupRow
import org.desklink.mobile.ui.compose.components.askWords
import org.desklink.mobile.ui.compose.tokens

/** Whether [desk] can be asked to turn [key] on right now (it reports it off). Reads the live report, so the row appears and goes with it. */
@Composable
internal fun deskAskable(desk: DeskSettings, key: String): Boolean {
    val plugin = desk.asker ?: return false
    @Suppress("UNUSED_VARIABLE") val changed = plugin.asksChanged
    @Suppress("UNUSED_VARIABLE") val peers by org.desklink.mobile.plugins.permissions.PeerPermissions.all.collectAsState()
    return plugin.askable(key)
}

/**
 * One row for a setting that is off at the computer: its title, one line saying where it stands ("Off on X", "X said not now"), and a
 * single "Ask" button. Replaces a dimmed switch row followed by a separate "Off on X / Ask on computer" row.
 */
@Composable
internal fun AskRow(desk: DeskSettings, key: String, title: String, icon: Int?, offLine: String) {
    val plugin = desk.asker ?: return
    val state = plugin.askState(key)
    val waiting = state == AskBook.State.WAITING || state == AskBook.State.BLOCKED
    GroupRow(
        title, icon = icon,
        subtitle = if (state == null) offLine else askWords(state, desk.name),
        modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
    ) {
        if (!waiting) SecondaryButton(
            stringResource(if (state == null) R.string.ask_short else R.string.ask_again),
            { plugin.askDesk(key) }, tonal = true, height = 48.dp, modifier = Modifier.padding(start = 4.dp),
        )
    }
}

/** A security code as lines of eight bytes joined by colons: no line is ever broken inside a byte, and there is no trailing colon. */
internal fun groupedCode(code: String): String = code.trim().trimEnd(':').split(':').chunked(8).joinToString("\n") { it.joinToString(":") }

/** "Encryption": both security codes whole and selectable, then the connection version. */
@Composable
internal fun EncryptionInfoDialog(mine: String, theirs: String, version: String, onClose: () -> Unit) {
    val t = tokens
    @Composable fun code(label: String, value: String) {
        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
            androidx.compose.material3.Text(label, style = DeskLinkType.rowSummary, color = t.textDim)
            androidx.compose.material3.Text(groupedCode(value), style = TextStyle(fontFamily = MonoFamily, fontSize = 14.sp, lineHeight = 20.sp), color = t.text)
        }
    }
    DeskDialog(
        onDismissRequest = onClose,
        title = stringResource(R.string.device_encryption),
        text = {
            SelectionContainer {
                Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(16.dp)) {
                    code(stringResource(R.string.my_device_fingerprint).trimEnd(':'), mine)
                    code(stringResource(R.string.remote_device_fingerprint).trimEnd(':'), theirs)
                    androidx.compose.material3.Text(stringResource(R.string.protocol_version).trimEnd(':') + " " + version, style = DeskLinkType.rowSummary, color = t.textDim)
                }
            }
        },
        confirm = DialogAction(stringResource(R.string.ok)) { onClose() },
    )
}

/** Opens [url] in the browser, not in whichever app has claimed the address (github.com opened the GitHub app). */
internal fun openInBrowser(context: android.content.Context, url: String) {
    val uri = android.net.Uri.parse(url)
    val browser = android.content.Intent.makeMainSelectorActivity(android.content.Intent.ACTION_MAIN, android.content.Intent.CATEGORY_APP_BROWSER)
        .setData(uri).addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK)
    runCatching { context.startActivity(browser) }.onFailure {
        runCatching { context.startActivity(android.content.Intent(android.content.Intent.ACTION_VIEW, uri).addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK)) }
    }
}
