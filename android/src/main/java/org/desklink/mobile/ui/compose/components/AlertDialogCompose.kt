/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.components

import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.ComposeView
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.unit.dp
import org.desklink.mobile.ui.compose.DeskLinkTheme

/**
 * The content of `AlertDialogFragment`: the fragment keeps its Java API (titles, message, two buttons, callbacks) and draws
 * through here, so every legacy dialog is the app's [DeskDialogCardWith] card. Taps outside the card cancel; the positive button is
 * dead for the first moments ([rememberArmed]) and while another window covers the dialog (`filterTouchesWhenObscured`).
 */
object AlertDialogCompose {
    @JvmStatic
    fun bind(
        view: ComposeView,
        title: String?,
        message: String?,
        positive: String?,
        negative: String?,
        onPositive: Runnable,
        onNegative: Runnable,
        onCancel: Runnable,
    ) {
        view.setContent {
            DeskLinkTheme(view.context) {
                val armed = rememberArmed()
                val window = LocalView.current
                SideEffect { window.filterTouchesWhenObscured = true }
                Box(
                    Modifier.fillMaxWidth().clickable(interactionSource = remember { MutableInteractionSource() }, indication = null) { onCancel.run() }.padding(24.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    Box(Modifier.pointerInput(Unit) { detectTapGestures { } }) {
                        DeskDialogCardWith(
                            title = title,
                            confirm = positive?.let { DialogAction(it, enabled = armed) { onPositive.run() } },
                            dismiss = negative?.let { DialogAction(it) { onNegative.run() } },
                            extra = null,
                            text = message?.let { { Text(it) } },
                        )
                    }
                }
            }
        }
    }
}
