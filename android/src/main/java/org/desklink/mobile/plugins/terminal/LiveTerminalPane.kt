/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.terminal

import org.desklink.mobile.ui.compose.DeskLinkType
import android.view.KeyEvent
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import org.desklink.mobile.ui.compose.tokens
import org.desklink.mobile.ui.compose.pressScale
import org.desklink.mobile.ui.compose.components.glass
import org.desklink.mobile.webrtc.terminal.TerminalClient

/**
 * The real terminal for the detail pane of a wide window: the same [TerminalScreen] and [TerminalView]
 * the full screen draws, attached to session [id], with a short row of the keys a soft keyboard lacks.
 * It leaves the session when it leaves the composition, exactly as the full screen does.
 */
@Composable
fun LiveTerminalPane(client: TerminalClient, id: String, modifier: Modifier = Modifier) {
    val context = LocalContext.current
    val t = tokens
    val grid = remember { TerminalView.rememberedGrid(context, 24, 80) }
    val screen = remember(id) {
        (client.sink(id, grid.first, grid.second) as TerminalScreen).also { s -> s.withEmulator { it.mColors.reset() } }
    }
    var viewRef by remember { mutableStateOf<TerminalView?>(null) }
    var focused by remember { mutableStateOf(false) }
    var link by remember { mutableStateOf<String?>(null) }
    val host = remember(id) {
        object : TerminalView.Host {
            override fun send(bytes: ByteArray) = client.sendInput(id, bytes)
            override fun takeModifiers() = TerminalView.Modifiers(ctrl = false, alt = false)
            override fun onGridChanged(rows: Int, cols: Int) = client.attachOrResize(id, rows, cols)
            override fun onTap() { viewRef?.showKeyboard() }
            override fun onFontSizeChanged(sizePx: Int) = Unit
            override fun onLinkTapped(url: String) { link = url }
        }
    }
    TerminalLinkDialog(link) { link = null }
    val owner = remember { Any() }
    DisposableEffect(id) {
        client.hold(id, owner)
        onDispose { client.leave(id, owner) }
    }
    // On screen here: no notification about it, as on the full screen.
    val lifecycle = androidx.lifecycle.compose.LocalLifecycleOwner.current.lifecycle
    DisposableEffect(id, lifecycle) {
        fun hide() { if (TerminalForeground.terminalId == id) TerminalForeground.terminalId = null }
        val watch = androidx.lifecycle.LifecycleEventObserver { _, event ->
            if (event == androidx.lifecycle.Lifecycle.Event.ON_RESUME) TerminalForeground.terminalId = id
            else if (event == androidx.lifecycle.Lifecycle.Event.ON_PAUSE) hide()
        }
        lifecycle.addObserver(watch) // told of ON_RESUME at once when it is resumed already
        onDispose { lifecycle.removeObserver(watch); hide() }
    }
    androidx.compose.foundation.layout.Column(modifier.fillMaxSize()) {
        AndroidView(
            modifier = Modifier.weight(1f).fillMaxWidth().clip(RoundedCornerShape(16.dp)).clipToBounds().background(org.desklink.mobile.ui.compose.DeskLinkFixed.termBg)
                // The focus ring: this terminal has the keys.
                .border(2.dp, if (focused) t.accent else androidx.compose.ui.graphics.Color.Transparent, RoundedCornerShape(16.dp)).padding(horizontal = 16.dp, vertical = 14.dp),
            factory = { ctx ->
                TerminalView(ctx, host).also { view ->
                    view.attach(screen)
                    viewRef = view
                    view.setOnFocusChangeListener { _, has -> focused = has }
                }
            },
        )
        @OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class) androidx.compose.foundation.layout.FlowRow(Modifier.fillMaxWidth().padding(top = 14.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            fun key(code: Int) = TerminalKeys.key(code, ctrl = false, alt = false, cursorApp = screen.withEmulator { it.isCursorKeysApplicationMode })?.let(host::send)
            Key("Esc") { key(KeyEvent.KEYCODE_ESCAPE) }
            Key("Tab") { key(KeyEvent.KEYCODE_TAB) }
            Key("Ctrl+C") { host.send(byteArrayOf(3)) }
            // Together, so a narrow pane never leaves one arrow alone on a second line.
            androidx.compose.foundation.layout.Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Key("↑") { key(KeyEvent.KEYCODE_DPAD_UP) }
                Key("↓") { key(KeyEvent.KEYCODE_DPAD_DOWN) }
                Key("←") { key(KeyEvent.KEYCODE_DPAD_LEFT) }
                Key("→") { key(KeyEvent.KEYCODE_DPAD_RIGHT) }
            }
        }
    }
}

/** `.keys i`: glass-2 with a hairline, 12 dp radius, 10 x 14 inside, at least 44 wide, 12/600; drawn inside a 48 dp target. */
@Composable
private fun Key(label: String, onClick: () -> Unit) {
    val t = tokens
    val shape = RoundedCornerShape(12.dp)
    Box(
        Modifier.heightIn(min = 48.dp).widthIn(min = 48.dp).pressScale().clip(shape).clickable(role = Role.Button, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Box(Modifier.widthIn(min = 44.dp).glass(shape, strong = true).padding(horizontal = 14.dp, vertical = 10.dp), contentAlignment = Alignment.Center) {
            Text(label, style = DeskLinkType.key, color = t.text, maxLines = 1)
        }
    }
}

/** Asks before a tapped link leaves for the browser: the app's own dialog, and an app that cannot open it is told. */
@Composable
internal fun TerminalLinkDialog(url: String?, onDone: () -> Unit) {
    if (url == null) return
    val context = LocalContext.current
    org.desklink.mobile.ui.compose.components.DeskDialog(
        onDismissRequest = onDone,
        title = androidx.compose.ui.res.stringResource(org.desklink.mobile.R.string.terminal_open_link_title),
        confirm = org.desklink.mobile.ui.compose.components.DialogAction(androidx.compose.ui.res.stringResource(org.desklink.mobile.R.string.terminal_open_link)) {
            onDone()
            try {
                context.startActivity(
                    android.content.Intent(android.content.Intent.ACTION_VIEW, android.net.Uri.parse(url))
                        .addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK),
                )
            } catch (_: android.content.ActivityNotFoundException) {
                org.desklink.mobile.ui.compose.components.DeskToast.show(context, org.desklink.mobile.R.string.terminal_open_link_failed, long = true)
            }
        },
        dismiss = org.desklink.mobile.ui.compose.components.DialogAction(androidx.compose.ui.res.stringResource(android.R.string.cancel), onClick = onDone),
    ) { Text(url) }
}
