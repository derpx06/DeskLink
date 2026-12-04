/*
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */
package org.desklink.mobile.ui.compose.screen.pairing

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.google.zxing.common.BitMatrix
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.Atmosphere
import org.desklink.mobile.ui.compose.DeskLinkShape
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.SecondaryButton
import org.desklink.mobile.ui.compose.components.DeskDialog
import org.desklink.mobile.ui.compose.components.DialogAction
import org.desklink.mobile.ui.compose.components.safeContentHorizontal
import org.desklink.mobile.ui.compose.screenTopPadding
import org.desklink.mobile.ui.compose.tokens

/**
 * "Show pairing code": this device is the shower (docs/ANY-TO-ANY.md 5.1). The code is drawn dark on white with a quiet border (a
 * scanner needs the contrast in either theme). A device with no camera is paired by the PIN: it picks this one in its list of nearby
 * devices and both compare the six digits, the same flow as ever.
 */
@Composable
fun ShowCodeScreen(
    code: BitMatrix?,
    deviceName: String,
    onNewCode: () -> Unit,
    onClose: () -> Unit,
    /** The scanner's proof verified: ask "Pair with <name>?". */
    asking: String? = null,
    onApprove: () -> Unit = {},
    onRefuse: () -> Unit = {},
) {
    val t = tokens
    Box(Modifier.fillMaxSize().background(t.bg).safeContentHorizontal(), contentAlignment = Alignment.TopCenter) {
        Atmosphere()
        Column(Modifier.widthIn(max = 720.dp).fillMaxSize().screenTopPadding().navigationBarsPadding()) {
            Row(Modifier.fillMaxWidth().padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                IconButton(onClick = onClose, modifier = Modifier.size(48.dp)) {
                    Icon(painterResource(R.drawable.sym_close), contentDescription = stringResource(R.string.qr_close), tint = t.text)
                }
                Text(stringResource(R.string.show_code_title), style = DeskLinkType.barTitle, modifier = Modifier.semantics { heading() })
            }
            Column(
                Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = 28.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(20.dp, Alignment.CenterVertically),
            ) {
                Text(stringResource(R.string.show_code_lead), style = DeskLinkType.lede, color = t.text, textAlign = TextAlign.Center)
                if (code != null) QrBox(code, stringResource(R.string.show_code_description, deviceName))
                Text(stringResource(R.string.show_code_pin, deviceName), style = DeskLinkType.meta, color = t.textDim, textAlign = TextAlign.Center, modifier = Modifier.widthIn(max = 320.dp))
                SecondaryButton(stringResource(R.string.show_code_new), onNewCode, Modifier.fillMaxWidth().widthIn(max = 320.dp), tonal = true)
            }
        }
    }
    if (asking != null) {
        DeskDialog(
            onDismissRequest = onRefuse,
            title = stringResource(R.string.show_code_approve_title, asking),
            text = { Text(stringResource(R.string.show_code_approve_body)) },
            confirm = DialogAction(stringResource(R.string.show_code_approve)) { onApprove() },
            dismiss = DialogAction(stringResource(R.string.cancel)) { onRefuse() },
        )
    }
}

@Composable
private fun QrBox(matrix: BitMatrix, description: String) {
    val border = 16.dp
    Box(
        Modifier.widthIn(max = 320.dp).fillMaxWidth().shadow(12.dp, DeskLinkShape.hero).background(Color.White, DeskLinkShape.hero).padding(border)
            .clearAndSetSemantics { contentDescription = description },
    ) {
        Canvas(Modifier.fillMaxWidth().aspectRatio(1f)) {
            val n = matrix.width
            val cell = size.width / n
            for (y in 0 until n) for (x in 0 until n) if (matrix[x, y]) {
                // A hair over a cell so no seam shows between modules.
                drawRect(Color.Black, Offset(x * cell, y * cell), Size(cell + 0.6f, cell + 0.6f))
            }
        }
    }
}

/** "Connect to <name>?": Decline is the default (back and a tap outside decline); a yes only lets the two pair when they meet. */
@Composable
fun ConnectOfferDialog(name: String, introducerName: String, onConnect: () -> Unit, onDecline: () -> Unit) {
    DeskDialog(
        onDismissRequest = onDecline,
        title = stringResource(R.string.introduce_title, name),
        text = { Text(stringResource(R.string.introduce_body, introducerName, name)) },
        confirm = DialogAction(stringResource(R.string.introduce_connect)) { onConnect() },
        dismiss = DialogAction(stringResource(R.string.introduce_decline)) { onDecline() },
    )
}
